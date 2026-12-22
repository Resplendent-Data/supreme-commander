//! Fast macOS application indexer and fuzzy matcher.
//!
//! Scans standard macOS application directories on a background thread and ranks
//! matches using exact, prefix, acronym, word-boundary, substring, and subsequence
//! fuzzy scoring paired with SupremeCommander's adaptive app usage predictor.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::predictor::{AppPredictor, PredictContext, PredictReason, normalize_query};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppCategory {
    Application,
    Utility,
    System,
    User,
}

impl AppCategory {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Application => "Application",
            Self::Utility => "Utility",
            Self::System => "System",
            Self::User => "User App",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppEntry {
    /// Stable UI key.
    pub id: String,
    /// Canonical resolved path string used as the predictor & workspace identity key.
    pub canonical_id: String,
    /// Clean display name (without `.app`).
    pub name: String,
    /// Pre-lowercased name for zero-allocation matching.
    pub name_lower: String,
    /// Precomputed characters of `name` (used for CamelCase / word-boundary scoring).
    name_chars: Vec<char>,
    /// Precomputed lowercased characters of `name` (aligned 1:1 with `name_chars` for highlight indices).
    lower_chars: Vec<char>,
    /// Precomputed `(start, end)` alphanumeric word character spans in `name_chars`.
    words: Vec<(usize, usize)>,
    /// Precomputed word/CamelCase initials (e.g., "Activity Monitor" -> "am").
    pub acronym: String,
    /// Filesystem path to the `.app` bundle (used for open/reveal).
    pub path: PathBuf,
    /// Resolved canonical path for icon rasterization (avoids macOS symlink alias arrows).
    pub icon_path: PathBuf,
    /// Display category tag.
    pub category: AppCategory,
}

#[derive(Clone, Debug)]
pub struct PredictionInsight {
    /// Calibrated softmax likelihood percentage (1..=99) among active candidate apps.
    pub percent: u8,
    /// Normalized visual meter fill (0.08..=1.0) for the row's inline probability bar.
    pub bar_fill: f32,
    /// Crisp explanation of the primary signal (e.g. "After ChatGPT", "Just used", "Morning habit").
    pub reason: String,
    /// Whether this prediction was driven by a learned app-to-app workflow transition.
    pub is_workflow: bool,
}

/// Concise explanation attached to smart typed-search results when learned query history or
/// real-time contextual prediction influenced ranking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchInsight {
    /// Short human-readable label (e.g. "Top pick", "After Cursor", "Just used", "Frequent").
    pub label: String,
    /// True for learned query picks or Markov workflow transitions (rendered with subtle accent dot).
    pub is_smart: bool,
}

#[derive(Clone, Debug)]
pub struct AppMatch {
    pub app_index: usize,
    pub score: i32,
    pub matched_indices: Vec<usize>,
    pub prediction: Option<PredictionInsight>,
    pub search_insight: Option<SearchInsight>,
}

impl AppEntry {
    pub fn from_path(path: PathBuf, category: AppCategory) -> Option<Self> {
        let icon_path = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        Self::from_paths(path, icon_path, category)
    }

    fn from_paths(path: PathBuf, icon_path: PathBuf, category: AppCategory) -> Option<Self> {
        let file_name = path.file_name()?.to_str()?;
        let name = file_name
            .strip_suffix(".app")
            .or_else(|| file_name.strip_suffix(".APP"))
            .unwrap_or(file_name)
            .trim()
            .to_owned();
        if name.is_empty() || name.starts_with('.') {
            return None;
        }
        let name_chars: Vec<char> = name.chars().collect();
        // Keep `lower_chars` strictly 1:1 with `name_chars` so match indices always map cleanly
        // back to UTF-8 character positions in `name` (even for multi-char Unicode case folding).
        let lower_chars: Vec<char> = name_chars
            .iter()
            .map(|c| c.to_lowercase().next().unwrap_or(*c))
            .collect();
        let name_lower: String = lower_chars.iter().collect();
        let words = compute_word_spans(&name_chars);
        let acronym: String = words
            .iter()
            .filter_map(|&(start, _)| lower_chars.get(start).copied())
            .collect();
        let id = path.to_string_lossy().into_owned();
        let canonical_id = icon_path.to_string_lossy().into_owned();
        Some(Self {
            id,
            canonical_id,
            name,
            name_lower,
            name_chars,
            lower_chars,
            words,
            acronym,
            path,
            icon_path,
            category,
        })
    }
}

/// Lightweight fingerprint of macOS application directories used to detect newly installed,
/// renamed, or removed `.app` bundles without idle polling.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppDirsStamp {
    entries: Vec<(PathBuf, Option<SystemTime>, usize)>,
}

impl AppDirsStamp {
    /// Captures the current directory stamp for the standard macOS application roots.
    pub fn capture_macos() -> Self {
        let roots = macos_app_roots();
        Self::capture_for_roots(&roots)
    }

    /// Captures `(dir, mtime, child_count)` for each root and its immediate non-`.app`
    /// subdirectories (matching `scan_macos_apps` depth traversal).
    pub fn capture_for_roots(roots: &[(PathBuf, AppCategory, usize)]) -> Self {
        let mut entries = Vec::with_capacity(roots.len() * 3);
        for (root, _, depth) in roots {
            collect_dir_stamp(root, *depth, &mut entries);
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Self { entries }
    }
}

fn collect_dir_stamp(
    dir: &Path,
    depth: usize,
    out: &mut Vec<(PathBuf, Option<SystemTime>, usize)>,
) {
    let Ok(meta) = fs::metadata(dir) else {
        out.push((dir.to_path_buf(), None, 0));
        return;
    };
    let modified = meta.modified().ok();
    let Ok(read_dir) = fs::read_dir(dir) else {
        out.push((dir.to_path_buf(), modified, 0));
        return;
    };

    let mut count = 0usize;
    let mut subdirs = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') {
            continue;
        }
        count += 1;
        if depth > 1
            && !fname.ends_with(".app")
            && !fname.ends_with(".APP")
            && fs::metadata(&path).is_ok_and(|m| m.is_dir())
            && !path
                .canonicalize()
                .ok()
                .and_then(|c| c.extension().map(|e| e.eq_ignore_ascii_case("app")))
                .unwrap_or(false)
        {
            subdirs.push(path);
        }
    }
    out.push((dir.to_path_buf(), modified, count));
    for sub in subdirs {
        collect_dir_stamp(&sub, depth - 1, out);
    }
}

fn macos_app_roots() -> Vec<(PathBuf, AppCategory, usize)> {
    let mut roots: Vec<(PathBuf, AppCategory, usize)> = vec![
        (PathBuf::from("/Applications"), AppCategory::Application, 2),
        (PathBuf::from("/System/Applications"), AppCategory::System, 2),
        (PathBuf::from("/System/Library/CoreServices/Applications"), AppCategory::Utility, 1),
    ];

    if let Some(home) = std::env::var_os("HOME") {
        let user_apps = PathBuf::from(home).join("Applications");
        roots.push((user_apps, AppCategory::User, 2));
    }

    roots
}

/// Scans standard macOS application folders and captures their directory stamp in one pass so
/// subsequent summons can detect installs/uninstalls cheaply off the UI thread.
pub fn scan_macos_apps_with_stamp() -> (Vec<AppEntry>, AppDirsStamp) {
    let roots = macos_app_roots();
    // Capture the stamp before scanning so any install racing with the scan still invalidates it.
    let stamp = AppDirsStamp::capture_for_roots(&roots);
    let apps = scan_roots(&roots, true);
    (apps, stamp)
}

fn scan_roots(roots: &[(PathBuf, AppCategory, usize)], include_finder: bool) -> Vec<AppEntry> {
    let mut seen_canonical: HashSet<PathBuf> = HashSet::with_capacity(192);
    let mut seen_names: HashSet<String> = HashSet::with_capacity(192);
    let mut apps: Vec<AppEntry> = Vec::with_capacity(160);

    // Always include Finder.
    if include_finder {
        let finder = PathBuf::from("/System/Library/CoreServices/Finder.app");
        if finder.exists() {
            register_bundle(&finder, AppCategory::System, &mut seen_canonical, &mut seen_names, &mut apps);
        }
    }

    for (root, default_cat, depth) in roots {
        scan_dir(root, *default_cat, *depth, &mut seen_canonical, &mut seen_names, &mut apps);
    }

    apps.sort_by(|a, b| a.name_lower.cmp(&b.name_lower));
    apps
}

fn scan_dir(
    dir: &Path,
    default_cat: AppCategory,
    depth: usize,
    seen_canonical: &mut HashSet<PathBuf>,
    seen_names: &mut HashSet<String>,
    out: &mut Vec<AppEntry>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') {
            continue;
        }

        // Follow symlinks via `fs::metadata` so symlinked bundles like Safari.app work.
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }

        let is_bundle = fname.ends_with(".app")
            || fname.ends_with(".APP")
            || path
                .canonicalize()
                .ok()
                .and_then(|c| c.extension().map(|e| e.eq_ignore_ascii_case("app")))
                .unwrap_or(false);

        if is_bundle {
            let cat = if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Utilities")) {
                AppCategory::Utility
            } else {
                default_cat
            };
            register_bundle(&path, cat, seen_canonical, seen_names, out);
        } else if depth > 1 {
            scan_dir(&path, default_cat, depth - 1, seen_canonical, seen_names, out);
        }
    }
}

fn register_bundle(
    path: &Path,
    category: AppCategory,
    seen_canonical: &mut HashSet<PathBuf>,
    seen_names: &mut HashSet<String>,
    out: &mut Vec<AppEntry>,
) {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !seen_canonical.insert(canonical.clone()) {
        return;
    }
    let Some(app) = AppEntry::from_paths(path.to_path_buf(), canonical, category) else {
        return;
    };
    if !seen_names.insert(app.name_lower.clone()) {
        return;
    }
    out.push(app);
}

/// Curated everyday tie-breaker when no personal usage history exists yet.
fn starter_priority(name_lower: &str) -> i32 {
    match name_lower {
        "safari" | "dia" | "arc" | "google chrome" | "firefox" => 120,
        "ghostty" | "warp" | "terminal" | "iterm" => 115,
        "cursor" | "zed" | "xcode" | "visual studio code" | "antigravity" => 110,
        "finder" => 105,
        "notes" | "messages" | "slack" | "discord" => 95,
        "claude" | "chatgpt" | "opencode" => 90,
        "system settings" | "activity monitor" => 85,
        _ => 0,
    }
}

/// Softmax temperature converting raw multi-signal predictor scores into calibrated likelihoods.
const PREDICTION_SOFTMAX_TEMP: f64 = 290.0;
/// Number of top positive-signal candidates included in the softmax normalization denominator.
const SOFTMAX_POOL_SIZE: usize = 15;

/// Searches `apps` against `query`, returning up to `limit` ranked matches.
pub fn search_apps(
    apps: &[AppEntry],
    predictor: &AppPredictor,
    ctx: &PredictContext,
    query: &str,
    limit: usize,
) -> Vec<AppMatch> {
    let q = normalize_query(query);
    let frontmost_name = ctx.frontmost_app.as_deref().and_then(|front| {
        apps.iter()
            .find(|a| a.canonical_id == front)
            .map(|a| a.name.as_str())
    });

    if q.is_empty() {
        let mut scored: Vec<(usize, i32, crate::predictor::PredictBreakdown)> = apps
            .iter()
            .enumerate()
            .map(|(idx, app)| {
                let breakdown = predictor.predict_breakdown(&app.canonical_id, ctx);
                let score = (breakdown.score * 10.0).round() as i32 + starter_priority(&app.name_lower);
                (idx, score, breakdown)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| apps[a.0].name_lower.cmp(&apps[b.0].name_lower))
        });

        // Compute calibrated softmax likelihoods across top active-signal candidates.
        let positive_pool: Vec<f64> = scored
            .iter()
            .take(SOFTMAX_POOL_SIZE)
            .filter(|(_, _, b)| b.reason.is_some() && b.score > 1.0)
            .map(|(_, _, b)| b.score)
            .collect();

        let (max_score, denom) = if let Some(&first) = positive_pool.first() {
            let sum: f64 = positive_pool
                .iter()
                .map(|&s| ((s - first) / PREDICTION_SOFTMAX_TEMP).exp())
                .sum();
            (first, sum.max(1e-6))
        } else {
            (0.0, 1.0)
        };
        let top_prob = if positive_pool.is_empty() { 0.0 } else { 1.0 / denom };

        scored.truncate(limit);
        return scored
            .into_iter()
            .map(|(app_index, score, breakdown)| {
                let prediction = breakdown.reason.filter(|_| breakdown.score > 1.0).map(|reason| {
                    let prob = ((breakdown.score - max_score) / PREDICTION_SOFTMAX_TEMP).exp() / denom;
                    let percent = (prob * 100.0).round().clamp(1.0, 99.0) as u8;
                    let bar_fill = (prob / top_prob.max(0.35)).powf(0.62).clamp(0.10, 1.0) as f32;
                    let is_workflow = matches!(reason, PredictReason::AfterFrontmost);
                    PredictionInsight {
                        percent,
                        bar_fill,
                        reason: reason.label(frontmost_name),
                        is_workflow,
                    }
                });
                AppMatch {
                    app_index,
                    score,
                    matched_indices: Vec::new(),
                    prediction,
                    search_insight: None,
                }
            })
            .collect();
    }

    let q_chars: Vec<char> = q.chars().collect();
    // Gently fade the static cold-start tie-breaker once personal usage history accumulates.
    let starter_scale = if predictor.total_observations() < 25 { 0.5 } else { 0.2 };
    let mut candidates: Vec<(AppMatch, crate::predictor::SearchBoostBreakdown)> =
        Vec::with_capacity(limit.min(32));

    for (idx, app) in apps.iter().enumerate() {
        if let Some((base_score, indices)) = score_app(app, &q, &q_chars) {
            let boost = predictor.search_boost_breakdown(&app.canonical_id, &q, ctx);
            let starter = (f64::from(starter_priority(&app.name_lower)) * starter_scale).round() as i32;
            let total_score = base_score.saturating_add(boost.total_boost).saturating_add(starter);
            candidates.push((
                AppMatch {
                    app_index: idx,
                    score: total_score,
                    matched_indices: indices,
                    prediction: None,
                    search_insight: None,
                },
                boost,
            ));
        }
    }

    candidates.sort_by(|a, b| {
        b.0.score
            .cmp(&a.0.score)
            .then_with(|| b.1.query_boost.cmp(&a.1.query_boost))
            .then_with(|| b.1.total_boost.cmp(&a.1.total_boost))
            .then_with(|| apps[a.0.app_index].name.len().cmp(&apps[b.0.app_index].name.len()))
            .then_with(|| apps[a.0.app_index].name_lower.cmp(&apps[b.0.app_index].name_lower))
    });
    candidates.truncate(limit);

    let multiple_results = candidates.len() > 1;
    candidates
        .into_iter()
        .map(|(mut m, boost)| {
            m.search_insight = if boost.is_learned_query {
                Some(SearchInsight { label: "Top pick".to_owned(), is_smart: true })
            } else if multiple_results && let Some(reason) = boost.context_reason {
                let is_smart = matches!(reason, PredictReason::AfterFrontmost);
                if boost.context_boost >= 160 || is_smart || matches!(reason, PredictReason::Running) {
                    Some(SearchInsight { label: reason.label(frontmost_name), is_smart })
                } else {
                    None
                }
            } else {
                None
            };
            m
        })
        .collect()
}

fn score_app(app: &AppEntry, q: &str, q_chars: &[char]) -> Option<(i32, Vec<usize>)> {
    let n = app.lower_chars.len();
    let m = q_chars.len();
    if m == 0 || n == 0 {
        return None;
    }

    if app.name_lower == q {
        return Some((6_000, (0..n).collect()));
    }

    let mut best: Option<(i32, Vec<usize>)> = None;
    let consider = |best: &mut Option<(i32, Vec<usize>)>, cand: Option<(i32, Vec<usize>)>| {
        if let Some((s, idx)) = cand
            && best.as_ref().is_none_or(|(bs, _)| s > *bs)
        {
            *best = Some((s, idx));
        }
    };

    // 1. Name prefix match.
    if m <= n && &app.lower_chars[..m] == q_chars {
        let cov = m as f32 / n as f32;
        let len_penalty = (n as i32).min(48) * 3;
        let score = 4_400 + (cov * 450.0).round() as i32 - len_penalty;
        consider(&mut best, Some((score, (0..m).collect())));
    }

    // 2. Word exact match or word-boundary prefix match (starting at word 1+).
    consider(&mut best, score_word_match(app, q_chars));

    // 3. Acronym match (exact acronym like "am"/"sc"/"vsc" or prefix acronym like "vs").
    if m >= 2 && app.acronym.starts_with(q) {
        let acro_len = app.words.len().max(1);
        let len_penalty = (n as i32).min(48) * 2;
        let indices: Vec<usize> = app.words.iter().take(m).map(|&(start, _)| start).collect();
        let score = if app.acronym == q {
            4_160 - len_penalty
        } else {
            let cov = m as f32 / acro_len as f32;
            3_820 + (cov * 220.0).round() as i32 - len_penalty
        };
        consider(&mut best, Some((score, indices)));
    }

    // 4. Multi-word token queries (e.g. "vs code", "sys set", "chrome google").
    if q.contains(' ') {
        consider(&mut best, score_multi_word(app, q));
    }

    // 5. Contiguous substring match (non-word-start).
    if let Some(start_char) = find_subslice(&app.lower_chars, q_chars) {
        let len_penalty = (n as i32).min(48) * 2;
        let score = if m == 1 {
            // Single-character mid-word hits stay well below prefix/word-prefix matches so typing
            // "a" never lets "Safari" hijack apps starting with "A".
            1_900 - (start_char as i32 * 15).min(240) - len_penalty
        } else {
            let cov = m as f32 / n as f32;
            let pos_penalty = (start_char as i32 * 16).min(260);
            let end_bonus = if start_char + m == n { 180 } else { 0 };
            3_150 + (cov * 520.0).round() as i32 + end_bonus - pos_penalty - len_penalty
        };
        consider(&mut best, Some((score, (start_char..start_char + m).collect())));
    }

    // 6. Optimal DP fuzzy subsequence (e.g. "vscode" -> Visual Studio Code, "ghst" -> Ghostty).
    if m >= 2 && !q.contains(' ') {
        consider(&mut best, score_dp_fuzzy(app, q_chars));
    }

    if best.is_some() {
        return best;
    }

    // 7. Typo-tolerant fallback (only when no direct or fuzzy subsequence matched).
    if m >= 3 && !q.contains(' ') {
        return score_typo_fallback(app, q_chars);
    }

    None
}

fn score_word_match(app: &AppEntry, q_chars: &[char]) -> Option<(i32, Vec<usize>)> {
    let n = app.lower_chars.len();
    let m = q_chars.len();
    let len_penalty = (n as i32).min(48) * 2;
    let mut best: Option<(i32, Vec<usize>)> = None;

    for (word_idx, &(start, end)) in app.words.iter().enumerate() {
        if word_idx == 0 {
            continue;
        }
        if start + m > n || &app.lower_chars[start..start + m] != q_chars {
            continue;
        }
        let word_len = (end - start).max(1);
        let word_pos_penalty = (word_idx as i32) * 35;
        let score = if m == word_len {
            let cov = m as f32 / n as f32;
            4_280 + (cov * 320.0).round() as i32 - word_pos_penalty - len_penalty
        } else {
            let word_cov = (m as f32 / word_len as f32).min(1.0);
            4_060 + (word_cov * 240.0).round() as i32 - word_pos_penalty - len_penalty
        };
        if best.as_ref().is_none_or(|(bs, _)| score > *bs) {
            best = Some((score, (start..start + m).collect()));
        }
    }
    best
}

fn score_multi_word(app: &AppEntry, q: &str) -> Option<(i32, Vec<usize>)> {
    let tokens: Vec<&str> = q.split(' ').filter(|t| !t.is_empty()).collect();
    if tokens.len() < 2 {
        return None;
    }

    let mut used = vec![false; app.lower_chars.len()];
    let mut all_indices: Vec<usize> = Vec::new();
    let mut token_sum = 0i32;
    let mut first_positions: Vec<usize> = Vec::with_capacity(tokens.len());

    for token in &tokens {
        let t_chars: Vec<char> = token.chars().collect();
        let (t_score, t_indices) = score_single_token(app, token, &t_chars, &used)?;
        if let Some(&first) = t_indices.first() {
            first_positions.push(first);
        }
        for idx in t_indices {
            used[idx] = true;
            all_indices.push(idx);
        }
        token_sum += t_score;
    }

    all_indices.sort_unstable();
    all_indices.dedup();

    let in_order = first_positions.windows(2).all(|w| w[0] <= w[1]);
    let avg = token_sum / tokens.len() as i32;
    let order_penalty = if in_order { 0 } else { 180 };
    let len_penalty = (app.lower_chars.len() as i32).min(48) * 2;
    let score = (avg - order_penalty - len_penalty).clamp(2_800, 4_550);
    Some((score, all_indices))
}

/// Scores one whitespace-separated token against `app`, avoiding reusing already-claimed spans.
fn score_single_token(
    app: &AppEntry,
    token: &str,
    t_chars: &[char],
    used: &[bool],
) -> Option<(i32, Vec<usize>)> {
    let n = app.lower_chars.len();
    let m = t_chars.len();
    if m == 0 || m > n {
        return None;
    }

    let has_unused = |range: std::ops::Range<usize>| range.clone().any(|i| !used[i]);

    // 1. Word exact or word prefix (preferring unused words).
    let mut best_word: Option<(i32, Vec<usize>)> = None;
    for &(start, end) in &app.words {
        if start + m <= n
            && &app.lower_chars[start..start + m] == t_chars
            && has_unused(start..start + m)
        {
            let word_len = (end - start).max(1);
            let s = if m == word_len { 4_480 } else { 4_260 };
            if best_word.as_ref().is_none_or(|(bs, _)| s > *bs) {
                best_word = Some((s, (start..start + m).collect()));
            }
        }
    }
    if best_word.is_some() {
        return best_word;
    }

    // 2. Acronym prefix (e.g. "vs" in "vs code" -> Visual Studio Code).
    if m >= 2 && app.acronym.starts_with(token) {
        let indices: Vec<usize> = app.words.iter().take(m).map(|&(start, _)| start).collect();
        if indices.iter().any(|&i| !used[i]) {
            return Some((4_120, indices));
        }
    }

    // 3. Unused contiguous substring.
    for start in 0..=(n - m) {
        if &app.lower_chars[start..start + m] == t_chars && has_unused(start..start + m) {
            let s = if m == 1 { 3_100 } else { 3_680 };
            return Some((s, (start..start + m).collect()));
        }
    }

    // 4. DP fuzzy subsequence for multi-char token.
    if m >= 2
        && let Some((s, indices)) = score_dp_fuzzy(app, t_chars)
        && indices.iter().any(|&i| !used[i])
    {
        return Some((s, indices));
    }

    None
}

fn find_subslice(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn is_subsequence(haystack: &[char], needle: &[char]) -> bool {
    let mut qi = 0usize;
    for &ch in haystack {
        if qi < needle.len() && ch == needle[qi] {
            qi += 1;
        }
    }
    qi == needle.len()
}

fn is_word_start(chars: &[char], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let prev = chars[idx - 1];
    let curr = chars[idx];
    let next = chars.get(idx + 1).copied();
    prev.is_whitespace()
        || matches!(prev, '-' | '_' | '.' | '/')
        || (prev.is_lowercase() && curr.is_uppercase())
        || (prev.is_uppercase() && curr.is_uppercase() && next.is_some_and(char::is_lowercase))
        || (prev.is_ascii_digit() && curr.is_alphabetic())
        || (prev.is_alphabetic() && curr.is_ascii_digit())
}

fn compute_word_spans(chars: &[char]) -> Vec<(usize, usize)> {
    let n = chars.len();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < n {
        if !chars[i].is_alphanumeric() {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < n && chars[i].is_alphanumeric() && !is_word_start(chars, i) {
            i += 1;
        }
        spans.push((start, i));
    }
    spans
}

/// Optimal 2D DP subsequence alignment maximizing word-boundary & consecutive-run quality.
fn score_dp_fuzzy(app: &AppEntry, q: &[char]) -> Option<(i32, Vec<usize>)> {
    let m = q.len();
    let n = app.lower_chars.len();
    if m < 2 || m > n || n > 96 || !is_subsequence(&app.lower_chars, q) {
        return None;
    }

    let word_start: Vec<bool> = (0..n).map(|i| is_word_start(&app.name_chars, i)).collect();
    let neg_inf = i32::MIN / 4;
    let mut dp = vec![neg_inf; m * n];
    let mut back = vec![usize::MAX; m * n];

    for ni in 0..n {
        if app.lower_chars[ni] == q[0] {
            let s = if ni == 0 {
                280
            } else if word_start[ni] {
                210 - (ni as i32 * 4).min(60)
            } else {
                -(ni as i32 * 22).min(180)
            };
            dp[ni] = s;
        }
    }

    for (qi, &qc) in q.iter().enumerate().skip(1) {
        let row_off = qi * n;
        let prev_row = (qi - 1) * n;
        for ni in qi..n {
            if app.lower_chars[ni] != qc {
                continue;
            }
            let ws_bonus = if word_start[ni] { 220 } else { 0 };
            let mut best_val = neg_inf;
            let mut best_prev = usize::MAX;
            for pi in (qi - 1)..ni {
                let prev_score = dp[prev_row + pi];
                if prev_score <= neg_inf / 2 {
                    continue;
                }
                let trans = if pi + 1 == ni {
                    260 + if word_start[ni] { 60 } else { 0 }
                } else {
                    let gap = (ni - pi - 1) as i32;
                    let gap_pen = if word_start[ni] {
                        (gap * 8).min(90)
                    } else {
                        (gap * 26).min(220)
                    };
                    ws_bonus - gap_pen
                };
                let cand = prev_score + trans;
                if cand > best_val {
                    best_val = cand;
                    best_prev = pi;
                }
            }
            dp[row_off + ni] = best_val;
            back[row_off + ni] = best_prev;
        }
    }

    let last_row = (m - 1) * n;
    let mut best_end = usize::MAX;
    let mut best_raw = neg_inf;
    for ni in (m - 1)..n {
        if dp[last_row + ni] > best_raw {
            best_raw = dp[last_row + ni];
            best_end = ni;
        }
    }
    if best_end == usize::MAX || best_raw <= neg_inf / 2 {
        return None;
    }

    let mut indices = vec![0usize; m];
    let mut cur = best_end;
    for qi in (0..m).rev() {
        indices[qi] = cur;
        cur = back[qi * n + cur];
    }

    // Calibrate into [1_700 .. 3_650] based on alignment quality, compactness, and coverage.
    let mut ws_hits = 0usize;
    let mut consec_hits = 0usize;
    for (k, &idx) in indices.iter().enumerate() {
        if word_start[idx] {
            ws_hits += 1;
        }
        if k > 0 && idx == indices[k - 1] + 1 {
            consec_hits += 1;
        }
    }
    let span = (indices[m - 1] - indices[0] + 1).max(1) as f32;
    let compactness = m as f32 / span;
    let coverage = m as f32 / n as f32;
    let ws_ratio = ws_hits as f32 / m as f32;
    let consec_ratio = consec_hits as f32 / (m - 1) as f32;
    let lead_bonus = if indices[0] == 0 {
        240
    } else if word_start[indices[0]] {
        140
    } else {
        0
    };
    let len_penalty = (n as i32).min(48) * 2;

    let calibrated = 1_750
        + lead_bonus
        + (ws_ratio * 520.0).round() as i32
        + (consec_ratio * 480.0).round() as i32
        + (compactness * 380.0).round() as i32
        + (coverage * 320.0).round() as i32
        - len_penalty;

    Some((calibrated.clamp(1_650, 3_650), indices))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypoKind {
    Transposition,
    SingleEdit,
}

/// Exact O(m) zero-allocation check for Damerau-Levenshtein distance <= 1 (distinguishing
/// adjacent character transpositions from generic 1-char insertion/deletion/substitution).
fn damerau_levenshtein_at_most_1(a: &[char], b: &[char]) -> Option<TypoKind> {
    let al = a.len();
    let bl = b.len();
    if al.abs_diff(bl) > 1 {
        return None;
    }

    let common = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    if common == al && common == bl {
        return Some(TypoKind::Transposition);
    }
    if al == bl {
        if common + 1 < al
            && a[common] == b[common + 1]
            && a[common + 1] == b[common]
            && a[common + 2..] == b[common + 2..]
        {
            return Some(TypoKind::Transposition);
        }
        if a[common + 1..] == b[common + 1..] {
            return Some(TypoKind::SingleEdit);
        }
        return None;
    }
    if al == bl + 1 {
        return (a[common + 1..] == b[common..]).then_some(TypoKind::SingleEdit);
    }
    (a[common..] == b[common + 1..]).then_some(TypoKind::SingleEdit)
}

fn typo_prefix_guard(q: &[char], cand: &[char]) -> bool {
    if q.is_empty() || cand.is_empty() {
        return false;
    }
    q[0] == cand[0] || (q.len() >= 2 && cand.len() >= 2 && q[0] == cand[1] && q[1] == cand[0])
}

/// High-precision typo-tolerant fallback (adjacent transpositions for `len >= 3`, full
/// Damerau-Levenshtein distance <= 1 for `len >= 4` against app name, prefix, or words).
fn score_typo_fallback(app: &AppEntry, q: &[char]) -> Option<(i32, Vec<usize>)> {
    let m = q.len();
    let n = app.lower_chars.len();
    if m < 3 || n < 3 {
        return None;
    }
    let transposition_only = m == 3;
    let mut best: Option<(i32, Vec<usize>)> = None;

    let mut try_span = |start: usize, end: usize, is_full_name: bool, word_idx: usize| {
        let cand = &app.lower_chars[start..end];
        if cand.len() < 3 || !typo_prefix_guard(q, cand) {
            return;
        }
        let Some(kind) = damerau_levenshtein_at_most_1(q, cand) else {
            return;
        };
        if transposition_only && kind != TypoKind::Transposition {
            return;
        }
        let base = match (is_full_name, kind) {
            (true, TypoKind::Transposition) => 2_450,
            (true, TypoKind::SingleEdit) => 2_250,
            (false, TypoKind::Transposition) => 2_100,
            (false, TypoKind::SingleEdit) => 1_900,
        };
        let score = base - (word_idx as i32 * 40) - (n as i32).min(48) * 2;
        if best.as_ref().is_none_or(|(bs, _)| score > *bs) {
            best = Some((score, (start..end).collect()));
        }
    };

    // Full app name and name prefixes of length m-1..=m+1.
    try_span(0, n, true, 0);
    for len in m.saturating_sub(1)..=(m + 1) {
        if len >= 3 && len < n {
            try_span(0, len, false, 0);
        }
    }

    // Individual words and word prefixes (e.g. "chroem" -> "Google Chrome").
    for (word_idx, &(start, end)) in app.words.iter().enumerate() {
        let wlen = end - start;
        try_span(start, end, word_idx == 0 && end == n, word_idx);
        for len in m.saturating_sub(1)..=(m + 1) {
            if len >= 3 && len < wlen {
                try_span(start, start + len, false, word_idx);
            }
        }
    }

    best
}

/// Deterministic app fixture for headless snapshots and unit tests (12 apps so all 10 slots show).
pub fn sample_apps() -> Vec<AppEntry> {
    let items: [(&str, AppCategory); 12] = [
        ("/Applications/Safari.app", AppCategory::System),
        ("/Applications/Ghostty.app", AppCategory::Application),
        ("/Applications/Cursor.app", AppCategory::Application),
        ("/Applications/Zed.app", AppCategory::Application),
        ("/System/Library/CoreServices/Finder.app", AppCategory::System),
        ("/System/Applications/Notes.app", AppCategory::System),
        ("/Applications/Slack.app", AppCategory::Application),
        ("/Applications/Claude.app", AppCategory::Application),
        ("/Applications/Discord.app", AppCategory::Application),
        ("/System/Applications/System Settings.app", AppCategory::System),
        ("/System/Applications/Utilities/Activity Monitor.app", AppCategory::Utility),
        ("/Applications/Warp.app", AppCategory::Application),
    ];
    items
        .into_iter()
        .filter_map(|(p, cat)| AppEntry::from_path(PathBuf::from(p), cat))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_beats_substring_and_acronym_works() {
        let apps = sample_apps();
        let pred = AppPredictor::default();
        let ctx = PredictContext::current(None, HashSet::new());

        let saf = search_apps(&apps, &pred, &ctx, "saf", 10);
        assert_eq!(apps[saf[0].app_index].name, "Safari");

        let am = search_apps(&apps, &pred, &ctx, "am", 10);
        assert_eq!(apps[am[0].app_index].name, "Activity Monitor");

        let ss = search_apps(&apps, &pred, &ctx, "ss", 10);
        assert_eq!(apps[ss[0].app_index].name, "System Settings");

        let ghost = search_apps(&apps, &pred, &ctx, "ghst", 10);
        assert_eq!(apps[ghost[0].app_index].name, "Ghostty");
    }

    #[test]
    fn empty_query_returns_top_ten_apps() {
        let apps = sample_apps();
        let pred = AppPredictor::default();
        let ctx = PredictContext::current(None, HashSet::new());
        let top = search_apps(&apps, &pred, &ctx, "", 10);
        assert_eq!(top.len(), 10);
    }

    #[test]
    fn empty_query_attaches_prediction_percentages_and_reasons() {
        let apps = sample_apps();
        let keys: Vec<(String, &str)> = apps
            .iter()
            .map(|a| (a.canonical_id.clone(), a.name.as_str()))
            .collect();
        let (pred, frontmost, running) = AppPredictor::sample_fixture(&keys);
        let ctx = PredictContext::current(frontmost, running);

        let top = search_apps(&apps, &pred, &ctx, "", 10);
        assert_eq!(top.len(), 10);
        let first_pred = top[0].prediction.as_ref().expect("top app should have prediction insight");
        assert!(first_pred.percent >= 10 && first_pred.percent <= 99);
        assert!(!first_pred.reason.is_empty());
        assert!(
            top.iter()
                .filter_map(|m| m.prediction.as_ref())
                .any(|p| p.is_workflow && p.reason.starts_with("After "))
        );

        // Typed queries should not attach empty-query prediction telemetry.
        let searched = search_apps(&apps, &pred, &ctx, "gho", 10);
        assert!(searched[0].prediction.is_none());
    }

    fn custom_apps(names: &[&str]) -> Vec<AppEntry> {
        names
            .iter()
            .filter_map(|name| {
                AppEntry::from_path(
                    PathBuf::from(format!("/Applications/{name}.app")),
                    AppCategory::Application,
                )
            })
            .collect()
    }

    #[test]
    fn contextual_usage_lets_chrome_beat_chess_and_iterm_beat_terminal() {
        let apps = custom_apps(&["Chess", "Google Chrome", "Terminal", "iTerm", "Safari"]);
        let mut pred = AppPredictor::default();
        let t0 = 1_760_000_000u64;

        let chrome = apps.iter().find(|a| a.name == "Google Chrome").unwrap();
        let iterm = apps.iter().find(|a| a.name == "iTerm").unwrap();
        for i in 0..8 {
            pred.record_event_at(&chrome.canonical_id, t0 + i * 300, 1.5, false);
            pred.record_event_at(&iterm.canonical_id, t0 + i * 300 + 40, 1.5, false);
        }

        let ctx = PredictContext {
            now_secs: t0 + 2500,
            local_hour: 11,
            is_weekend: false,
            frontmost_app: None,
            running_apps: HashSet::from([chrome.canonical_id.clone(), iterm.canonical_id.clone()]),
        };

        let ch = search_apps(&apps, &pred, &ctx, "ch", 10);
        assert_eq!(apps[ch[0].app_index].name, "Google Chrome");

        let term = search_apps(&apps, &pred, &ctx, "term", 10);
        assert_eq!(apps[term[0].app_index].name, "iTerm");
    }

    #[test]
    fn learns_query_overrides_and_generalizes_to_shorter_prefixes_over_time() {
        let apps = custom_apps(&[
            "Chess",
            "ChatGPT",
            "Google Chrome",
            "CodeRunner",
            "Visual Studio Code",
            "Xcode",
            "Screenshot",
            "SupremeCommander",
        ]);
        let mut pred = AppPredictor::default();
        let t0 = 1_760_000_000u64;
        let ctx = PredictContext {
            now_secs: t0 + 10,
            local_hour: 10,
            is_weekend: false,
            frontmost_app: None,
            running_apps: HashSet::new(),
        };

        // Cold start: prefix match "Chess" beats word-prefix "Google Chrome" on "ch".
        let before = search_apps(&apps, &pred, &ctx, "ch", 10);
        assert_eq!(apps[before[0].app_index].name, "Chess");

        // User arrows down and launches Google Chrome for "ch" once -> immediately promoted to #1!
        let chrome_id = apps.iter().find(|a| a.name == "Google Chrome").unwrap().canonical_id.clone();
        pred.record_search_launch_at(&chrome_id, "ch", 1, t0 + 20);
        let ctx2 = PredictContext { now_secs: t0 + 60, ..ctx.clone() };
        let after = search_apps(&apps, &pred, &ctx2, "ch", 10);
        assert_eq!(apps[after[0].app_index].name, "Google Chrome");
        assert_eq!(after[0].search_insight.as_ref().map(|i| i.label.as_str()), Some("Top pick"));

        // Prefix generalization: repeatedly launching Visual Studio Code via "code" teaches shorter "co" too!
        let vsc_id = apps.iter().find(|a| a.name == "Visual Studio Code").unwrap().canonical_id.clone();
        pred.record_search_launch_at(&vsc_id, "code", 1, t0 + 100);
        pred.record_search_launch_at(&vsc_id, "code", 0, t0 + 200);
        let ctx3 = PredictContext { now_secs: t0 + 250, ..ctx.clone() };
        let co = search_apps(&apps, &pred, &ctx3, "co", 10);
        assert_eq!(apps[co[0].app_index].name, "Visual Studio Code");

        // Exact acronym "sc" learns SupremeCommander over Screenshot on override.
        let sc_id = apps.iter().find(|a| a.name == "SupremeCommander").unwrap().canonical_id.clone();
        pred.record_search_launch_at(&sc_id, "sc", 1, t0 + 300);
        let ctx4 = PredictContext { now_secs: t0 + 320, ..ctx };
        let sc = search_apps(&apps, &pred, &ctx4, "sc", 10);
        assert_eq!(apps[sc[0].app_index].name, "SupremeCommander");
    }

    #[test]
    fn single_letter_query_keeps_prefix_apps_above_midword_matches() {
        let apps = custom_apps(&["Activity Monitor", "Safari", "Slack"]);
        let mut pred = AppPredictor::default();
        let t0 = 1_760_000_000u64;

        // Heavily use Safari & Slack (both contain 'a' mid-word), never use Activity Monitor.
        let safari_id = apps.iter().find(|a| a.name == "Safari").unwrap().canonical_id.clone();
        let slack_id = apps.iter().find(|a| a.name == "Slack").unwrap().canonical_id.clone();
        for i in 0..20 {
            pred.record_event_at(&safari_id, t0 + i * 60, 2.0, true);
            pred.record_event_at(&slack_id, t0 + i * 60 + 20, 2.0, true);
        }

        let ctx = PredictContext {
            now_secs: t0 + 1300,
            local_hour: 14,
            is_weekend: false,
            frontmost_app: None,
            running_apps: HashSet::from([safari_id, slack_id]),
        };

        let a_results = search_apps(&apps, &pred, &ctx, "a", 10);
        assert_eq!(apps[a_results[0].app_index].name, "Activity Monitor");
    }

    #[test]
    fn optimal_dp_alignment_multiword_camel_digits_and_typo_tolerance_work() {
        let apps = custom_apps(&[
            "Visual Studio Code",
            "Google Chrome",
            "1Password",
            "Safari",
            "Ghostty",
            "Cursor",
            "Slack",
            "Zed",
            "System Settings",
        ]);
        let pred = AppPredictor::default();
        let ctx = PredictContext::current(None, HashSet::new());

        // Optimal DP aligns "vscode" to word starts V(0), S(7), C(14), o(15), d(16), e(17).
        let vsc = search_apps(&apps, &pred, &ctx, "vscode", 10);
        assert_eq!(apps[vsc[0].app_index].name, "Visual Studio Code");
        assert_eq!(vsc[0].matched_indices, vec![0, 7, 14, 15, 16, 17]);

        // Multi-word queries (in-order and out-of-order).
        let vs_code = search_apps(&apps, &pred, &ctx, "vs code", 10);
        assert_eq!(apps[vs_code[0].app_index].name, "Visual Studio Code");
        let reordered = search_apps(&apps, &pred, &ctx, "chrome google", 10);
        assert_eq!(apps[reordered[0].app_index].name, "Google Chrome");
        let sys_set = search_apps(&apps, &pred, &ctx, "sys set", 10);
        assert_eq!(apps[sys_set[0].app_index].name, "System Settings");

        // Digit-to-letter word boundary in "1Password".
        let pass = search_apps(&apps, &pred, &ctx, "pass", 10);
        assert_eq!(apps[pass[0].app_index].name, "1Password");
        assert_eq!(pass[0].matched_indices, vec![1, 2, 3, 4]);

        // Typo tolerance: adjacent transpositions & 1-char edits.
        for (typo, expected) in [
            ("sfaari", "Safari"),
            ("chroem", "Google Chrome"),
            ("cusror", "Cursor"),
            ("slakc", "Slack"),
            ("gohstty", "Ghostty"),
            ("zde", "Zed"),
            ("saffari", "Safari"),
        ] {
            let res = search_apps(&apps, &pred, &ctx, typo, 10);
            assert!(
                !res.is_empty() && apps[res[0].app_index].name == expected,
                "typo {typo:?} should find {expected}, got {:?}",
                res.iter().map(|m| &apps[m.app_index].name).collect::<Vec<_>>()
            );
        }

        // Nonsense strings still return empty (no false-positive typo matches).
        assert!(search_apps(&apps, &pred, &ctx, "xyzzy", 10).is_empty());
        assert!(search_apps(&apps, &pred, &ctx, "helldive", 10).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn scans_real_macos_applications() {
        let (apps, _) = scan_macos_apps_with_stamp();
        assert!(apps.len() >= 10, "expected real macOS apps, got {}", apps.len());
        assert!(apps.iter().any(|a| a.name == "Finder"), "Finder should be indexed");
        assert!(apps.iter().any(|a| a.name == "Safari"), "Safari should be indexed");
    }

    #[test]
    fn app_dirs_stamp_detects_installs_removals_subdirs_and_new_roots() {
        let unique = format!(
            "sc-app-stamp-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let base = std::env::temp_dir().join(unique);
        let root_a = base.join("Applications");
        let root_b = base.join("UserApps");
        let sub = root_a.join("Utilities");
        fs::create_dir_all(&sub).expect("create test dirs");

        let roots = vec![
            (root_a.clone(), AppCategory::Application, 2),
            (root_b.clone(), AppCategory::User, 2),
        ];

        let s0 = AppDirsStamp::capture_for_roots(&roots);
        assert_eq!(s0, AppDirsStamp::capture_for_roots(&roots), "stable stamp when unchanged");

        // Installing a new .app in root_a changes the stamp and appears in scan_roots.
        let app1 = root_a.join("Helldive.app");
        fs::create_dir(&app1).expect("create Helldive.app");
        let s1 = AppDirsStamp::capture_for_roots(&roots);
        assert_ne!(s0, s1);
        let apps = scan_roots(&roots, false);
        assert!(apps.iter().any(|a| a.name == "Helldive"));

        // Installing a new .app inside a depth-1 subdirectory also invalidates the stamp.
        let util_app = sub.join("Probe.app");
        fs::create_dir(&util_app).expect("create Probe.app");
        let s2 = AppDirsStamp::capture_for_roots(&roots);
        assert_ne!(s1, s2);
        let apps2 = scan_roots(&roots, false);
        assert!(apps2.iter().any(|a| a.name == "Probe"));

        // Creating a previously missing root (e.g. ~/Applications) invalidates the stamp.
        fs::create_dir_all(root_b.join("Custom.app")).expect("create UserApps/Custom.app");
        let s3 = AppDirsStamp::capture_for_roots(&roots);
        assert_ne!(s2, s3);
        let apps3 = scan_roots(&roots, false);
        assert!(apps3.iter().any(|a| a.name == "Custom"));

        // Removing an app invalidates the stamp again.
        fs::remove_dir(&app1).expect("remove Helldive.app");
        let s4 = AppDirsStamp::capture_for_roots(&roots);
        assert_ne!(s3, s4);

        let _ = fs::remove_dir_all(&base);
    }
}
