//! Application state, placement memory, predictor context, and interaction commands for SupremeCommander.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{
    AppHandle, ClipboardContent, ClipboardImage, Haptic, Image, ImageCache, ImpactStrength,
    TextEdit, Tx, Waker, WindowHandle, WindowPlacement,
};

use crate::apps::{AppDirsStamp, AppEntry, sample_apps, scan_macos_apps_with_stamp};
use crate::clipboard_history::{
    ClipEntry, ClipImageMeta, ClipKind, ClipboardHistory, PromotedClip, read_image_clip_png,
};
use crate::macos_observer::{
    ObservedClip, ScreenInfo, accessibility_trusted, active_screen, frontmost_non_self_pid,
    is_display_connected, pasteboard_change_count, request_accessibility_permission,
    schedule_paste_after_copy, screen_for_logical_point,
};
use crate::predictor::{AppPredictor, PredictContext, canonical_key};
use crate::prefs::{Prefs, RelativePosition};
use crate::provider::{QueryOutput, ResultKind, evaluate_query};
use crate::updater::UpdateState;

pub const PANEL_WIDTH: f32 = 660.0;
/// Natural height of the 10-app list used to dead-center the panel cleanly on screen.
pub const INITIAL_HEIGHT: f32 = 526.0;
const COPY_FEEDBACK_SECS: f64 = 1.4;
const COPY_DISMISS_SECS: f64 = 0.55;
const DRAG_SAVE_DEBOUNCE_SECS: f64 = 0.35;
/// Grace period after a display plug/unplug notification during which macOS window repositioning
/// is ignored so OS-clamped moves never overwrite the user's memorized position.
const SCREEN_CHANGE_GRACE_SECS: f64 = 1.2;

/// Deep link into macOS System Settings → Privacy & Security → Accessibility.
pub const ACCESSIBILITY_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

static APP_RESCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct RescanGuard;

impl Drop for RescanGuard {
    fn drop(&mut self) {
        APP_RESCAN_IN_FLIGHT.store(false, Ordering::Release);
    }
}

/// Checks standard macOS application directories off the UI thread and refreshes the live app list
/// only when a directory stamp changed (or always when `force` is `true`).
pub fn spawn_background_app_rescan(
    handle: AppHandle<SupremeCommanderState>,
    expected_stamp: Option<AppDirsStamp>,
    force: bool,
) {
    if APP_RESCAN_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let spawned = std::thread::Builder::new()
        .name("supremecommander-rescan".to_owned())
        .spawn(move || {
            let _guard = RescanGuard;
            if !force
                && let Some(prev) = expected_stamp
                && AppDirsStamp::capture_macos() == prev
            {
                return;
            }
            let (apps, stamp) = scan_macos_apps_with_stamp();
            handle.update(move |s, tx| {
                s.refresh_indexed_apps(apps, stamp, force, tx.scale());
                tx.instant();
            });
        });

    if spawned.is_err() {
        APP_RESCAN_IN_FLIGHT.store(false, Ordering::Release);
    }
}

/// Active view mode inside the SupremeCommander panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMode {
    Launcher,
    Clipboard,
}

/// What to do after placing a selected clipboard history entry onto the system clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipCopyBehavior {
    /// Copy to the system clipboard, keep the panel open, and show the "Copied" toast (`⌘C`, `⌘↩`).
    CopyOnly,
    /// Copy to the system clipboard, dismiss the panel, and immediately paste (`⌘V`) into the active app (`↩`, `⌘1`–`⌘0`, click).
    CopyAndPaste,
}

/// Copy confirmation feedback timer state.
#[derive(Clone, Debug, PartialEq)]
pub enum CopyToast {
    Idle,
    Showing { label: String, expires_at: f64, hide_at: Option<f64> },
}

pub struct SupremeCommanderState {
    pub mode: PanelMode,
    /// Freeze the current panel height while the wordmark replaces its contents.
    pub wordmark_height: Option<f32>,
    pub query: TextEdit,
    pub apps: Vec<AppEntry>,
    /// Directory stamp from the last completed macOS application scan for zero-idle auto-rescanning.
    pub apps_stamp: Option<AppDirsStamp>,
    pub indexing: bool,
    pub predictor: AppPredictor,
    /// Canonical key of the macOS app currently frontmost (for Markov transition prediction).
    pub frontmost_app: Option<String>,
    /// Canonical keys of currently running regular macOS apps.
    pub running_apps: HashSet<String>,
    pub results: QueryOutput,
    pub selected: usize,
    /// Local deduplicated clipboard history & filtered indices for Clipboard mode.
    pub clipboard_history: ClipboardHistory,
    pub clip_matches: Vec<usize>,
    pub clip_selected: usize,
    pub cmd_held: bool,
    pub hotkey_label: String,
    pub copy_toast: CopyToast,
    /// Latest update reminder from Sparkle.
    pub update_state: UpdateState,
    pub cache: Option<ImageCache>,
    pub icons: HashMap<PathBuf, Image>,
    /// Lazily decoded thumbnails/previews for `ClipKind::Image` entries, keyed by `ClipEntry::id`.
    pub clip_images: HashMap<u64, Image>,
    pub handle: Option<AppHandle<SupremeCommanderState>>,
    pub window: Option<WindowHandle>,
    /// Persisted user preferences (per-display relative window placement).
    pub prefs: Prefs,
    /// Last known display identity & usable work area in top-down logical points.
    pub last_screen: Option<ScreenInfo>,
    /// Last observed outer window position to distinguish real user drags from resizes.
    pub last_known_pos: Option<(f64, f64)>,
    /// Position we just set programmatically so `on_placement` doesn't mistake it for a user drag.
    pub expected_pos: Option<(f64, f64)>,
    /// Whether the panel has settled its initial placement on the active screen.
    pub placement_settled: bool,
    /// Suppresses saving placement updates as user drags during display plug/unplug transitions.
    pub ignore_drag_until: f64,
    /// Debounced timestamp when a dragged position should be written to disk.
    pub pending_pos_save_at: Option<f64>,
    /// Keeps the panel open when invoked via headless or `--no-auto-hide` debugging.
    pub auto_hide_on_blur: bool,
    /// Enables synthetic `⌘V` auto-paste after copying a clip (disabled in headless scenes and tests).
    pub live_paste: bool,
    /// Enables automatic background rescanning of macOS application directories on summon/activation.
    pub live_rescan: bool,
    /// Cached macOS Accessibility trust state (refreshed when entering Clipboard mode or pasting).
    pub accessibility_trusted: bool,
    /// Last observed non-self frontmost app PID, used to restore focus if SupremeCommander became active.
    pub last_frontmost_pid: Option<i32>,
    /// Counts auto-paste dispatches during unit tests without posting real OS key events.
    #[cfg(test)]
    pub paste_requests: usize,
}

impl SupremeCommanderState {
    pub fn new(hotkey_label: String, auto_hide_on_blur: bool, prefs: Prefs) -> Self {
        let mut query = TextEdit::new("");
        query.focused = true;
        Self {
            mode: PanelMode::Launcher,
            wordmark_height: None,
            query,
            apps: Vec::new(),
            apps_stamp: None,
            indexing: true,
            predictor: AppPredictor::default(),
            frontmost_app: None,
            running_apps: HashSet::new(),
            results: QueryOutput { items: Vec::new(), has_math: false },
            selected: 0,
            clipboard_history: ClipboardHistory::default(),
            clip_matches: Vec::new(),
            clip_selected: 0,
            cmd_held: false,
            hotkey_label,
            copy_toast: CopyToast::Idle,
            update_state: UpdateState::Idle,
            cache: None,
            icons: HashMap::new(),
            clip_images: HashMap::new(),
            handle: None,
            window: None,
            prefs,
            last_screen: None,
            last_known_pos: None,
            expected_pos: None,
            placement_settled: false,
            ignore_drag_until: 0.0,
            pending_pos_save_at: None,
            auto_hide_on_blur,
            live_paste: false,
            live_rescan: false,
            accessibility_trusted: true,
            last_frontmost_pid: None,
            #[cfg(test)]
            paste_requests: 0,
        }
    }

    pub fn init_icon_cache(&mut self, waker: Waker) {
        if self.cache.is_none() {
            self.cache = Some(ImageCache::new(waker));
        }
    }

    /// Loads realistic sample apps for deterministic headless scenes and tests.
    pub fn load_scene_fixture(&mut self, query_text: &str, selected: usize, load_icons: bool) {
        self.mode = PanelMode::Launcher;
        self.apps = sample_apps();
        self.indexing = false;
        let app_keys: Vec<(String, &str)> = self
            .apps
            .iter()
            .map(|a| (a.canonical_id.clone(), a.name.as_str()))
            .collect();
        let (predictor, frontmost, running) = AppPredictor::sample_fixture(&app_keys);
        self.predictor = predictor;
        self.frontmost_app = frontmost;
        self.running_apps = running;
        self.clipboard_history = ClipboardHistory::sample_fixture();
        self.query = TextEdit::new(query_text);
        self.query.focused = true;
        self.recompute_results();
        self.recompute_clips();
        if !self.results.is_empty() {
            self.selected = selected.min(self.results.len() - 1);
        }
        if load_icons {
            self.init_icon_cache(Arc::new(|| {}));
            self.ensure_visible_icons(2.0, true);
        }
    }

    /// Loads deterministic clipboard history entries in Clipboard History view for snapshots & tests.
    pub fn load_clipboard_scene_fixture(
        &mut self,
        query_text: &str,
        selected: usize,
        load_images: bool,
    ) {
        self.apps = sample_apps();
        self.indexing = false;
        self.clipboard_history = ClipboardHistory::sample_fixture();
        self.mode = PanelMode::Clipboard;
        self.query = TextEdit::new(query_text);
        self.query.focused = true;
        self.recompute_clips();
        if !self.clip_matches.is_empty() {
            self.clip_selected = selected.min(self.clip_matches.len() - 1);
        }
        if load_images {
            self.init_icon_cache(Arc::new(|| {}));
            self.ensure_visible_clip_images(2.0, true);
        }
    }

    pub fn set_indexed_apps(
        &mut self,
        apps: Vec<AppEntry>,
        stamp: AppDirsStamp,
        predictor: AppPredictor,
        scale: f32,
    ) {
        self.apps = apps;
        self.apps_stamp = Some(stamp);
        self.predictor = predictor;
        if let Some(front) = self.frontmost_app.as_deref() {
            self.predictor.seed_frontmost(front);
        }
        self.indexing = false;
        self.recompute_results();
        self.ensure_visible_icons(scale, false);
    }

    /// Replaces only the indexed application catalog without disturbing in-memory predictor or
    /// clipboard history state. Recomputes active search results in place.
    pub fn refresh_indexed_apps(
        &mut self,
        apps: Vec<AppEntry>,
        stamp: AppDirsStamp,
        clear_icons: bool,
        scale: f32,
    ) {
        self.apps = apps;
        self.apps_stamp = Some(stamp);
        self.indexing = false;
        if clear_icons {
            self.icons.clear();
        } else {
            let live_paths: HashSet<&Path> =
                self.apps.iter().map(|a| a.icon_path.as_path()).collect();
            self.icons.retain(|path, _| live_paths.contains(path.as_path()));
        }
        self.recompute_results();
        self.ensure_visible_icons(scale, false);
    }

    /// Schedules a lightweight background rescan of macOS application folders when directory stamps
    /// have changed (or unconditionally when `force` is `true`).
    pub fn maybe_rescan_apps(&self, force: bool) {
        if !self.live_rescan || self.indexing {
            return;
        }
        if let Some(handle) = self.handle.clone() {
            let expected = (!force).then(|| self.apps_stamp.clone()).flatten();
            spawn_background_app_rescan(handle, expected, force);
        }
    }

    /// Installs persisted clipboard history loaded off-thread, preserving any fresh clips captured
    /// during startup before disk load completed.
    pub fn set_clipboard_history(&mut self, mut loaded: ClipboardHistory, scale: f32) {
        let early: Vec<ClipEntry> = self.clipboard_history.entries().to_vec();
        for entry in early.into_iter().rev() {
            if entry.kind == ClipKind::Image {
                if let (Some(path), Some(hash)) = (entry.image_path, entry.image_hash) {
                    let meta = ClipImageMeta {
                        path,
                        hash,
                        width: entry.image_width,
                        height: entry.image_height,
                        byte_len: entry.image_bytes,
                    };
                    loaded.push_image_at(meta, entry.source_app, entry.copied_at, entry.inline_png, false);
                }
            } else {
                loaded.push_at(entry.text, entry.source_app, entry.copied_at, false);
            }
        }
        self.clipboard_history = loaded;
        self.recompute_clips();
        if self.mode == PanelMode::Clipboard {
            self.ensure_visible_clip_images(scale, false);
        } else {
            self.recompute_results();
        }
    }

    /// Records a newly observed macOS clipboard copy (text or image) from `MacClipboardMonitor`.
    pub fn observe_clipboard(
        &mut self,
        clip: ObservedClip,
        source_app: Option<String>,
        scale: f32,
    ) -> bool {
        let changed = match clip {
            ObservedClip::Text(text) => self.clipboard_history.push(text, source_app),
            ObservedClip::Image(meta) => self.clipboard_history.push_image(meta, source_app),
        };
        if !changed {
            return false;
        }
        self.recompute_clips();
        if self.mode == PanelMode::Clipboard {
            self.ensure_visible_clip_images(scale, false);
        } else {
            self.recompute_results();
        }
        true
    }

    /// Applies one-time Spotlight cold-start metadata once fetched off-thread.
    pub fn apply_spotlight_seed(&mut self, seeds: Vec<(String, Option<u64>, u32)>, scale: f32) {
        self.predictor.apply_spotlight_seed(seeds);
        self.recompute_results();
        self.ensure_visible_icons(scale, false);
    }

    /// Seeds currently running regular apps & frontmost app from `NSWorkspace` on startup.
    pub fn set_workspace_snapshot(&mut self, frontmost: Option<PathBuf>, running: HashSet<PathBuf>) {
        self.frontmost_app = frontmost.as_deref().map(canonical_key);
        if let Some(front) = self.frontmost_app.as_deref() {
            self.predictor.seed_frontmost(front);
        }
        self.running_apps = running.iter().map(|p| canonical_key(p)).collect();
        if self.live_paste
            && let Some(pid) = frontmost_non_self_pid()
        {
            self.last_frontmost_pid = Some(pid);
        }
        self.recompute_results();
    }

    /// Handles a passive macOS app activation notification (`NSWorkspaceDidActivateApplicationNotification`).
    pub fn observe_app_activation(&mut self, bundle_path: &Path, scale: f32) {
        let key = canonical_key(bundle_path);
        self.frontmost_app = Some(key.clone());
        self.running_apps.insert(key.clone());
        if self.live_paste
            && let Some(pid) = frontmost_non_self_pid()
        {
            self.last_frontmost_pid = Some(pid);
        }
        self.predictor.record_activation(&key);
        if !self.apps.iter().any(|a| a.canonical_id == key) {
            self.maybe_rescan_apps(false);
        }
        // Only recompute immediately if panel is hidden or query is empty so typing never shifts.
        if self.query.text.trim().is_empty() {
            self.recompute_results();
            self.ensure_visible_icons(scale, false);
        }
    }

    pub fn predict_context(&self) -> PredictContext {
        PredictContext::current(self.frontmost_app.clone(), self.running_apps.clone())
    }

    pub fn recompute_results(&mut self) {
        let ctx = self.predict_context();
        self.results = evaluate_query(
            &self.apps,
            &self.predictor,
            &ctx,
            &self.query.text,
            self.clipboard_history.len(),
        );
        if self.results.is_empty() || self.selected >= self.results.len() {
            self.selected = 0;
        }
    }

    pub fn recompute_clips(&mut self) {
        let filter = if self.mode == PanelMode::Clipboard { self.query.text.as_str() } else { "" };
        self.clip_matches = self.clipboard_history.search(filter);
        if self.clip_matches.is_empty() {
            self.clip_selected = 0;
        } else if self.clip_selected >= self.clip_matches.len() {
            self.clip_selected = self.clip_matches.len() - 1;
        }
    }

    pub fn selected_clip(&self) -> Option<&ClipEntry> {
        let idx = *self.clip_matches.get(self.clip_selected)?;
        self.clipboard_history.entries().get(idx)
    }

    pub fn enter_clipboard_mode(&mut self, initial_filter: &str, tx: &mut Tx) {
        self.wordmark_height = None;
        self.mode = PanelMode::Clipboard;
        self.query = TextEdit::new(initial_filter);
        self.query.focused = true;
        self.copy_toast = CopyToast::Idle;
        self.clip_selected = 0;
        if self.live_paste {
            self.accessibility_trusted = accessibility_trusted();
            if let Some(pid) = frontmost_non_self_pid() {
                self.last_frontmost_pid = Some(pid);
            }
        }
        self.recompute_clips();
        self.ensure_visible_clip_images(tx.scale(), false);
        tx.haptic(Haptic::Selection);
        tx.focus("search-input", false);
    }

    pub fn exit_clipboard_mode(&mut self, tx: &mut Tx) {
        self.wordmark_height = None;
        self.mode = PanelMode::Launcher;
        self.query.clear();
        self.query.focused = true;
        self.copy_toast = CopyToast::Idle;
        self.selected = 0;
        self.recompute_results();
        self.ensure_visible_icons(tx.scale(), false);
        tx.haptic(Haptic::Selection);
        tx.focus("search-input", false);
    }

    pub fn toggle_clipboard_mode(&mut self, tx: &mut Tx) {
        match self.mode {
            PanelMode::Launcher => self.enter_clipboard_mode("", tx),
            PanelMode::Clipboard => self.exit_clipboard_mode(tx),
        }
    }

    /// Lazily requests macOS Finder icons only for currently visible app matches.
    pub fn ensure_visible_icons(&mut self, scale: f32, wait: bool) {
        let Some(cache) = self.cache.as_ref() else {
            return;
        };
        let scale = if scale.is_finite() && scale >= 1.0 { scale } else { 2.0 };
        let mut requested = Vec::new();
        for item in &self.results.items {
            if let ResultKind::App(m) = item
                && let Some(app) = self.apps.get(m.app_index)
                && !self.icons.contains_key(&app.icon_path)
            {
                let img = cache.app_icon_scaled(&app.icon_path, 26.0, scale);
                if wait {
                    requested.push(img.clone());
                }
                self.icons.insert(app.icon_path.clone(), img);
            }
        }
        if wait {
            for img in requested {
                let _ = img.wait();
            }
        }
    }

    /// Lazily decodes visible `ClipKind::Image` thumbnails/previews off the UI thread.
    pub fn ensure_visible_clip_images(&mut self, scale: f32, wait: bool) {
        let live_ids: HashSet<u64> = self
            .clipboard_history
            .entries()
            .iter()
            .filter(|e| e.kind == ClipKind::Image)
            .map(|e| e.id)
            .collect();
        self.clip_images.retain(|id, _| live_ids.contains(id));

        let Some(cache) = self.cache.as_ref() else {
            return;
        };
        let scale = if scale.is_finite() && scale >= 1.0 { scale } else { 2.0 };
        let entries = self.clipboard_history.entries();
        let mut target_indices: Vec<usize> = self.clip_matches.iter().take(24).copied().collect();
        if let Some(&sel_idx) = self.clip_matches.get(self.clip_selected)
            && !target_indices.contains(&sel_idx)
        {
            target_indices.push(sel_idx);
        }

        let mut requested = Vec::new();
        for entry_idx in target_indices {
            let Some(entry) = entries.get(entry_idx) else {
                continue;
            };
            if entry.kind != ClipKind::Image || self.clip_images.contains_key(&entry.id) {
                continue;
            }
            let img = if let Some(bytes) = entry.inline_png.as_ref() {
                cache.load_scaled(Arc::clone(bytes), 340.0, scale)
            } else if let Some(path) = entry.image_path.as_ref() {
                cache.file_scaled(path, 340.0, scale)
            } else {
                continue;
            };
            if wait {
                requested.push(img.clone());
            }
            self.clip_images.insert(entry.id, img);
        }
        if wait {
            for img in requested {
                let _ = img.wait();
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize, tx: &mut Tx) {
        if self.mode == PanelMode::Clipboard {
            self.move_clip_selection(delta, tx);
            return;
        }
        let n = self.results.len();
        if n == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(n as isize) as usize;
        tx.haptic(Haptic::Selection);
        if let Some(key) = self.row_key_at(self.selected) {
            tx.scroll_into_view(key);
        }
    }

    pub fn move_clip_selection(&mut self, delta: isize, tx: &mut Tx) {
        let n = self.clip_matches.len();
        if n == 0 {
            return;
        }
        self.clip_selected = (self.clip_selected as isize + delta).rem_euclid(n as isize) as usize;
        self.ensure_visible_clip_images(tx.scale(), false);
        tx.haptic(Haptic::Selection);
        if let Some(entry) = self.selected_clip() {
            tx.scroll_into_view(format!("clip-row-{}", entry.id));
        }
    }

    pub fn row_key_at(&self, index: usize) -> Option<String> {
        match self.results.items.get(index)? {
            ResultKind::Math(_) => Some("math-hero".to_owned()),
            ResultKind::ClipboardCommand { .. } => Some("clipboard-command-row".to_owned()),
            ResultKind::App(m) => self.apps.get(m.app_index).map(|a| format!("app-row-{}", a.id)),
        }
    }

    pub fn clear_query(&mut self, tx: &mut Tx) {
        self.query.clear();
        self.copy_toast = CopyToast::Idle;
        match self.mode {
            PanelMode::Launcher => {
                self.selected = 0;
                self.recompute_results();
                self.ensure_visible_icons(tx.scale(), false);
            }
            PanelMode::Clipboard => {
                self.clip_selected = 0;
                self.recompute_clips();
                self.ensure_visible_clip_images(tx.scale(), false);
            }
        }
        tx.focus("search-input", false);
    }

    pub fn on_query_changed(&mut self, tx: &mut Tx) {
        self.copy_toast = CopyToast::Idle;
        match self.mode {
            PanelMode::Launcher => {
                self.selected = 0;
                self.recompute_results();
                self.ensure_visible_icons(tx.scale(), false);
            }
            PanelMode::Clipboard => {
                self.clip_selected = 0;
                self.recompute_clips();
                self.ensure_visible_clip_images(tx.scale(), false);
            }
        }
    }

    /// Executes the primary action for the item at `index` in the active mode.
    pub fn activate_index(&mut self, index: usize, reveal_only: bool, tx: &mut Tx) {
        if self.mode == PanelMode::Clipboard {
            self.recopy_clip_at(index, ClipCopyBehavior::CopyAndPaste, tx);
            return;
        }
        let Some(item) = self.results.items.get(index).cloned() else {
            return;
        };
        match item {
            ResultKind::Math(math) => {
                self.copy_math_result(&math.raw, true, tx);
            }
            ResultKind::ClipboardCommand { initial_filter, .. } => {
                self.enter_clipboard_mode(&initial_filter, tx);
            }
            ResultKind::App(m) => {
                let Some(app) = self.apps.get(m.app_index).cloned() else {
                    return;
                };
                let raw_query = self.query.text.trim().to_owned();
                if raw_query.is_empty() {
                    self.predictor.record_explicit_launch(&app.canonical_id);
                } else {
                    let app_rank = self
                        .results
                        .items
                        .iter()
                        .take(index)
                        .filter(|item| matches!(item, ResultKind::App(_)))
                        .count();
                    self.predictor.record_search_launch(&app.canonical_id, &raw_query, app_rank);
                }
                tx.haptic(Haptic::Impact(ImpactStrength::Light));
                if reveal_only {
                    let _ = tx.reveal_path(&app.path);
                } else {
                    let _ = tx.open_path(&app.path);
                }
                self.dismiss(tx);
            }
        }
    }

    /// Places the clipboard entry (text or image) at `match_idx` onto the system clipboard,
    /// promotes it to #1, and either dismisses & pastes immediately (`CopyAndPaste`) or keeps the
    /// panel open with a confirmation toast (`CopyOnly`).
    pub fn recopy_clip_at(&mut self, match_idx: usize, behavior: ClipCopyBehavior, tx: &mut Tx) {
        let Some(&entry_idx) = self.clip_matches.get(match_idx) else {
            return;
        };
        let Some(id) = self.clipboard_history.entries().get(entry_idx).map(|e| e.id) else {
            return;
        };
        let Some(payload) = self.clipboard_history.promote_by_id(id) else {
            return;
        };
        let before_change_count =
            if behavior == ClipCopyBehavior::CopyAndPaste && self.live_paste {
                pasteboard_change_count()
            } else {
                None
            };
        let target_pid = if behavior == ClipCopyBehavior::CopyAndPaste && self.live_paste {
            frontmost_non_self_pid().or(self.last_frontmost_pid)
        } else {
            None
        };
        match payload {
            PromotedClip::Text(text) => {
                tx.copy(text);
            }
            PromotedClip::Image { path, inline_png } => {
                let Some(png_bytes) = read_image_clip_png(path.as_deref(), inline_png.as_ref()) else {
                    return;
                };
                let Some(clip_img) = ClipboardImage::from_png(png_bytes) else {
                    return;
                };
                tx.copy_rich(ClipboardContent::new("").with_image(clip_img));
            }
        }
        tx.haptic(Haptic::Impact(ImpactStrength::Light));
        if behavior == ClipCopyBehavior::CopyAndPaste {
            self.dismiss(tx);
            #[cfg(test)]
            {
                self.paste_requests += 1;
            }
            if self.live_paste {
                let handle = self.handle.clone();
                let scheduled = schedule_paste_after_copy(before_change_count, target_pid, move || {
                    handle.as_ref().is_some_and(AppHandle::is_visible)
                });
                self.accessibility_trusted = scheduled;
            }
            return;
        }
        self.recompute_clips();
        self.clip_selected = 0;
        let now = tx.clock();
        let expires_at = now + COPY_FEEDBACK_SECS;
        self.copy_toast = CopyToast::Showing {
            label: "Copied".to_owned(),
            expires_at,
            hide_at: None,
        };
        tx.wake_at(expires_at);
    }

    /// Prompts for macOS Accessibility permission and opens Privacy & Security → Accessibility.
    pub fn open_accessibility_settings(&mut self, tx: &mut Tx) {
        if self.live_paste {
            let trusted = request_accessibility_permission(true);
            self.accessibility_trusted = trusted;
            if trusted {
                return;
            }
        }
        let _ = tx.open_url(ACCESSIBILITY_SETTINGS_URL);
        self.dismiss(tx);
    }

    /// Deletes the currently selected entry from clipboard history.
    pub fn delete_selected_clip(&mut self, tx: &mut Tx) {
        let Some(id) = self.selected_clip().map(|e| e.id) else {
            return;
        };
        if self.clipboard_history.remove_by_id(id) {
            self.clip_images.remove(&id);
            self.recompute_clips();
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
    }

    /// Clears all saved clipboard history entries.
    pub fn clear_all_clips(&mut self, tx: &mut Tx) {
        if self.clipboard_history.is_empty() {
            return;
        }
        self.clipboard_history.clear();
        self.clip_images.clear();
        self.clip_selected = 0;
        self.recompute_clips();
        tx.haptic(Haptic::Impact(ImpactStrength::Light));
    }

    /// Copies the currently selected item's useful text without closing.
    pub fn copy_selected(&mut self, tx: &mut Tx) {
        if self.mode == PanelMode::Clipboard {
            self.recopy_clip_at(self.clip_selected, ClipCopyBehavior::CopyOnly, tx);
            return;
        }
        let Some(item) = self.results.items.get(self.selected).cloned() else {
            return;
        };
        match item {
            ResultKind::Math(math) => {
                self.copy_math_result(&math.raw, false, tx);
            }
            ResultKind::ClipboardCommand { .. } => {
                self.enter_clipboard_mode("", tx);
            }
            ResultKind::App(m) => {
                if let Some(app) = self.apps.get(m.app_index) {
                    let path_str = app.path.to_string_lossy().into_owned();
                    tx.copy(path_str);
                    tx.haptic(Haptic::Impact(ImpactStrength::Light));
                    let now = tx.clock();
                    self.copy_toast = CopyToast::Showing {
                        label: "Path copied".to_owned(),
                        expires_at: now + COPY_FEEDBACK_SECS,
                        hide_at: None,
                    };
                    tx.wake_at(now + COPY_FEEDBACK_SECS);
                }
            }
        }
    }

    pub fn copy_math_result(&mut self, raw: &str, dismiss_after: bool, tx: &mut Tx) {
        tx.copy(raw.to_owned());
        self.clipboard_history.push(raw.to_owned(), Some("SupremeCommander".to_owned()));
        self.recompute_clips();
        tx.haptic(Haptic::Impact(ImpactStrength::Light));
        let now = tx.clock();
        let hide_at = dismiss_after.then_some(now + COPY_DISMISS_SECS);
        let expires_at = now + COPY_FEEDBACK_SECS;
        self.copy_toast = CopyToast::Showing {
            label: "Copied".to_owned(),
            expires_at,
            hide_at,
        };
        tx.wake_at(hide_at.unwrap_or(expires_at));
    }

    pub fn return_to_search(&mut self, tx: &mut Tx) {
        self.wordmark_height = None;
        self.query.focused = true;
        tx.focus("search-input", false);
        tx.animated();
    }

    pub fn dismiss(&mut self, tx: &mut Tx) {
        self.wordmark_height = None;
        self.mode = PanelMode::Launcher;
        self.cmd_held = false;
        self.copy_toast = CopyToast::Idle;
        self.query.clear();
        self.selected = 0;
        self.clip_selected = 0;
        self.recompute_results();
        self.recompute_clips();
        tx.close_window();
    }

    /// Resolves the live active screen under the cursor (falling back to cached screen in tests).
    fn resolve_active_screen(&self) -> Option<ScreenInfo> {
        active_screen().or_else(|| self.last_screen.clone())
    }

    /// Resolves the display owning `pos`, preferring live macOS screen lookup and falling back to
    /// `placement.logical_work_area()` in headless tests.
    fn resolve_screen_for_placement(
        pos: (f64, f64),
        content_h: f32,
        placement: &WindowPlacement,
    ) -> Option<ScreenInfo> {
        let center = (
            pos.0 + f64::from(PANEL_WIDTH) * 0.5,
            pos.1 + f64::from(content_h.max(INITIAL_HEIGHT)) * 0.5,
        );
        if let Some(live) = screen_for_logical_point(center) {
            return Some(live);
        }
        let wa = placement.logical_work_area()?;
        let ((wx, wy), (ww, wh)) = wa;
        Some(ScreenInfo {
            key: format!(
                "wa-{}x{}@{},{}",
                ww.round() as i32,
                wh.round() as i32,
                wx.round() as i32,
                wy.round() as i32
            ),
            work_area: wa,
        })
    }

    /// Computes the clamped logical top-left position for `screen` based on per-screen memory
    /// (falling back to the user's shared relative spot or dead center).
    pub fn target_position_for_screen(&self, screen: &ScreenInfo, panel_height: f32) -> (f64, f64) {
        let rel = self.prefs.position_for_display(Some(&screen.key));
        rel.to_logical_in_work_area(screen.work_area, (PANEL_WIDTH, panel_height))
    }

    /// Re-centers the panel dead center on the active screen and forgets any custom drag offset
    /// for this display (and the shared relative fallback).
    pub fn reset_position_to_center(&mut self) {
        let key = self.resolve_active_screen().map(|s| s.key);
        self.prefs.reset_display_position(key.as_deref());
        self.pending_pos_save_at = None;
        self.prefs.save_async();
        self.apply_target_position(INITIAL_HEIGHT);
    }

    /// Called when macOS posts `NSApplicationDidChangeScreenParametersNotification` (display
    /// plugged, unplugged, or rearranged). Suppresses OS-initiated window moves from being saved
    /// as fake user drags and snaps the panel cleanly onto the active display.
    pub fn handle_screen_change(&mut self, tx: &mut Tx) {
        self.ignore_drag_until = tx.clock() + SCREEN_CHANGE_GRACE_SECS;
        self.pending_pos_save_at = None;
        self.last_screen = None;
        self.apply_target_position(INITIAL_HEIGHT);
    }

    fn apply_target_position(&mut self, panel_height: f32) {
        let Some(win) = self.window.as_ref() else {
            return;
        };
        if let Some(screen) = self.resolve_active_screen() {
            let pos = self.target_position_for_screen(&screen, panel_height);
            self.last_screen = Some(screen);
            self.expected_pos = Some(pos);
            self.last_known_pos = Some(pos);
            win.set_logical_position(pos);
        } else {
            self.expected_pos = None;
            win.center();
        }
    }

    /// Called by `App::on_placement` whenever the window moves or changes display/size.
    /// Returns `false` so dragging causes zero unnecessary UI redraws.
    pub fn handle_placement(&mut self, placement: WindowPlacement, tx: &mut Tx) -> bool {
        let pos = placement.logical_position();
        let (_, content_h) = placement.logical_content_size();
        let screen = Self::resolve_screen_for_placement(pos, content_h, &placement);

        // First settled placement: place at the active screen's memorized/default spot (or center).
        if !self.placement_settled {
            self.placement_settled = true;
            if let Some(scr) = screen {
                let target = self.target_position_for_screen(&scr, INITIAL_HEIGHT);
                let moved = (pos.0 - target.0).abs() > 2.0 || (pos.1 - target.1).abs() > 2.0;
                self.last_screen = Some(scr);
                self.last_known_pos = Some(target);
                if moved && let Some(win) = self.window.as_ref() {
                    self.expected_pos = Some(target);
                    win.set_logical_position(target);
                } else {
                    self.expected_pos = None;
                }
                return false;
            }
            self.last_known_pos = Some(pos);
            return false;
        }

        // Ignore programmatic moves we just requested ourselves.
        if let Some(exp) = self.expected_pos
            && (pos.0 - exp.0).abs() <= 6.0
            && (pos.1 - exp.1).abs() <= 6.0
        {
            self.expected_pos = None;
            self.last_known_pos = Some(pos);
            if let Some(scr) = screen {
                self.last_screen = Some(scr);
            }
            return false;
        }

        // Ignore OS window shuffles right after a display plug/unplug event.
        if tx.clock() < self.ignore_drag_until {
            self.last_known_pos = Some(pos);
            if let Some(scr) = screen {
                self.last_screen = Some(scr);
            }
            return false;
        }

        // If `on_placement` fires before `NSApplicationDidChangeScreenParametersNotification`
        // when a monitor is unplugged, detect that the previous display disappeared and re-anchor
        // cleanly instead of saving macOS's clamped corner coordinate as a user drag.
        if let (Some(prev), Some(curr)) = (&self.last_screen, &screen)
            && prev.key != curr.key
            && !is_display_connected(&prev.key)
        {
            self.ignore_drag_until = tx.clock() + SCREEN_CHANGE_GRACE_SECS;
            let target = self.target_position_for_screen(curr, INITIAL_HEIGHT);
            self.last_screen = Some(curr.clone());
            self.last_known_pos = Some(target);
            self.expected_pos = Some(target);
            if let Some(win) = self.window.as_ref() {
                win.set_logical_position(target);
            }
            return false;
        }

        // Ignore pure content-height animations where `(x, y)` stayed put, and OS moves while hidden.
        let visible = self.handle.as_ref().is_none_or(AppHandle::is_visible);
        let moved_enough = self
            .last_known_pos
            .is_none_or(|prev| (pos.0 - prev.0).abs() > 2.0 || (pos.1 - prev.1).abs() > 2.0);
        self.last_known_pos = Some(pos);

        if visible
            && moved_enough
            && let Some(scr) = screen
        {
            self.expected_pos = None;
            let rel = RelativePosition::from_logical_in_work_area(
                pos,
                scr.work_area,
                (PANEL_WIDTH, INITIAL_HEIGHT),
            );
            self.prefs.set_display_position(Some(&scr.key), rel);
            self.last_screen = Some(scr);
            let due = tx.clock() + DRAG_SAVE_DEBOUNCE_SECS;
            self.pending_pos_save_at = Some(due);
            tx.wake_at(due);
        } else if let Some(scr) = screen {
            self.last_screen = Some(scr);
        }
        false
    }

    /// Shows SupremeCommander at the memorized drag position (or dead center of screen if never dragged).
    pub fn summon(&mut self, tx: &mut Tx) {
        self.wordmark_height = None;
        self.mode = PanelMode::Launcher;
        self.cmd_held = false;
        self.copy_toast = CopyToast::Idle;
        if self.live_paste
            && let Some(pid) = frontmost_non_self_pid()
        {
            self.last_frontmost_pid = Some(pid);
        }
        let len = self.query.text.len();
        self.query.set_selection(0, len);
        self.query.focused = true;
        self.recompute_results();
        self.ensure_visible_icons(tx.scale(), false);
        self.maybe_rescan_apps(false);
        tx.focus("search-input", false);
        self.apply_target_position(INITIAL_HEIGHT);
        if let Some(handle) = self.handle.as_ref() {
            handle.show();
        }
    }

    /// Shows SupremeCommander opened directly into Clipboard History mode.
    pub fn summon_clipboard(&mut self, tx: &mut Tx) {
        self.cmd_held = false;
        if self.live_paste
            && let Some(pid) = frontmost_non_self_pid()
        {
            self.last_frontmost_pid = Some(pid);
        }
        self.enter_clipboard_mode("", tx);
        self.apply_target_position(INITIAL_HEIGHT);
        if let Some(handle) = self.handle.as_ref() {
            handle.show();
        }
    }

    pub fn toggle(&mut self, tx: &mut Tx) {
        let visible = self.handle.as_ref().is_some_and(AppHandle::is_visible);
        if visible {
            self.dismiss(tx);
        } else {
            self.summon(tx);
        }
    }

    /// Advances toast, auto-dismiss, and debounced position-save timers without burning idle frames.
    pub fn poll_timers(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut next_wake: Option<f64> = None;

        if let Some(save_at) = self.pending_pos_save_at {
            if now >= save_at {
                self.pending_pos_save_at = None;
                self.prefs.save_async();
            } else {
                next_wake = Some(save_at);
            }
        }

        let mut visible_changed = false;
        if let CopyToast::Showing { expires_at, hide_at, .. } = &self.copy_toast {
            if let Some(hide_time) = *hide_at
                && now >= hide_time
            {
                self.dismiss(tx);
                visible_changed = true;
            } else if now >= *expires_at {
                self.copy_toast = CopyToast::Idle;
                visible_changed = true;
            } else {
                let due = hide_at.map_or(*expires_at, |h| h.min(*expires_at));
                next_wake = Some(next_wake.map_or(due, |w| w.min(due)));
            }
        }

        if let Some(due) = next_wake {
            tx.wake_after(Duration::from_secs_f64((due - now).max(0.01)));
        }
        visible_changed
    }

    pub fn is_copied_showing(&self) -> bool {
        matches!(self.copy_toast, CopyToast::Showing { .. })
    }

    pub fn toast_label(&self) -> Option<&str> {
        match &self.copy_toast {
            CopyToast::Showing { label, .. } => Some(label.as_str()),
            CopyToast::Idle => None,
        }
    }

    /// Let Sparkle bring its window forward or restart with a staged update.
    pub fn trigger_update_action(&mut self, tx: &mut Tx) {
        self.dismiss(tx);
        #[cfg(sparkle)]
        crate::updater::check();
        #[cfg(not(sparkle))]
        let _ = tx.open_url("https://github.com/Resplendent-Data/supreme-commander/releases/latest");
    }
}
