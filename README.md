# SupremeCommander

A super fast, ultra-clean macOS Spotlight alternative built natively in Rust with [Rune](https://github.com/anomalyco/rune).

## Install (macOS 14+)

### [Download SupremeCommander for Mac](https://github.com/Resplendent-Data/supreme-commander/releases/latest/download/SupremeCommander.dmg)

One download for Apple silicon and Intel. Open the disk image, drag **SupremeCommander** to **Applications**, then launch it from there. Press **⌘ Space** to search (**⌃ Space** if Spotlight already uses that shortcut).

If macOS Gatekeeper warns on an ad-hoc signed release, run `xattr -cr /Applications/SupremeCommander.app` (or pass `--no-quarantine` to `brew install --cask`).

### Homebrew

```sh
brew tap resplendent-data/supreme-commander https://github.com/Resplendent-Data/supreme-commander.git
brew install --cask resplendent-data/supreme-commander/supremecommander
```

### Launch at Login & Automatic Updates

Once running from `/Applications/SupremeCommander.app`:
- Click the **SC** icon in your macOS menu bar and check **Launch at Login** (uses native macOS `SMAppService`).
- [Sparkle](https://sparkle-project.org/) checks for updates on launch and every six hours. It verifies the signed update feed and disk image, then prepares the update for the next quit. Choose **Restart to Update** in the menu bar or launcher footer to install immediately.
- Choose **Check for Updates…** in the menu bar to check manually. If an update requires your attention, Sparkle will show the details.

## Features

- **Native GPU Liquid Glass UI**: Floating macOS `NSPanel` (`WindowOptions::launcher_panel`) with continuous squircle corners, `NSGlassEffectView` Liquid Glass (macOS 26+) / popover vibrancy, automatic Dark & Light mode, spring-animated content height (`fit_content_height`), centered default placement, and memorized drag position (`prefs.json`).
- **Adaptive App Prediction & Instant Search**: Background-indexed `/Applications`, `/System/Applications`, Utilities, CoreServices (Finder), and `~/Applications` with real macOS Finder icons (`NSWorkspace`). Shows your **top 10 predicted apps** (`⌘1`–`⌘9`, `⌘0` for #10) with calibrated softmax likelihood percentages, inline probability bars, and signal explanations (`After <App>`, `Just used`, `Morning habit`, `Frequent`, `Open now`) powered by a local multi-signal predictor learning from passive macOS app switches (`NSWorkspaceDidActivateApplicationNotification`), Markov app-to-app transitions (`P(next | current)`), circadian time-of-day/weekday habits, exponential recency decay, and one-time Spotlight cold-start seeding (`kMDItemLastUsedDate` / `kMDItemUseCount`).
- **On-the-Fly Calculator**: Zero-dependency recursive descent math engine evaluating on every keystroke — arithmetic, implicit multiplication (`2(3+4)`, `3pi`), percentages (`20% of 1450`, `150 + 20%`), currency (`$49.99 * 3 + 8.5%`), magnitude suffixes (`1.5k * 12`), radix literals (`0xff`, `0b1010`), factorials (`5!`), and trig/log/utility functions (`sqrt`, `sin`, `sind`, `log10`, `min`, `max`, `avg`, etc.).
- **Clipboard History**: Lightweight local `NSPasteboard` history for **text and images** (up to 100 deduplicated entries, storing copied PNG/TIFF images locally and automatically skipping concealed/transient password-manager copies) with a split-pane inspector, live image thumbnails & full fitted image previews, hex color swatches, source-app metadata, instant filtering, and one-key instant copy-and-paste (`⌘⇧V`, the search-bar clipboard icon, or typing `cb` / `clip`). Instant auto-paste uses macOS Accessibility permission (prompted on first paste).
- **Menu Bar & Global Hotkey**: Runs as a zero-Dock-clutter macOS accessory app (`NSStatusItem`) with **`⌘ Space`** (`cmd+space`) as the default global hotkey (falls back to `⌃ Space` if Spotlight or another launcher currently holds `⌘ Space`; override anytime with `--hotkey` or `SUPREMECOMMANDER_HOTKEY`).
- **Automatic Updates**: Signed Sparkle 2 updates delivered through GitHub Releases.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `⌘ Space` (configurable) | Toggle SupremeCommander from anywhere |
| `⌘ ⇧ V` (in-app) | Toggle Clipboard History view (or type `cb` / `clip`) |
| `↑` / `↓`, `⌃P` / `⌃N`, `Tab` | Navigate results or clips |
| `↩` | Launch app, copy math result, or copy clip to clipboard & paste immediately |
| `⌘ ↩` | Reveal app in Finder (or copy clip without pasting/closing) |
| `⌘ C` | Copy math answer, app path, or selected clip without pasting/closing |
| `⌘ 1`–`⌘ 9`, `⌘ 0` | Quick-launch result 1–10 or copy & paste clip 1–10 immediately |
| `⌘ ⌫` / `⌘ ⇧ ⌫` | Delete selected clip / clear clipboard history (in Clipboard view) |
| `⌃ ⌘ C` | Reset memorized drag position back to screen center |
| `⌘ K` | Clear search query |
| `Esc` | Return to apps (in Clipboard view) or dismiss panel |
| `⌘ Q` | Quit SupremeCommander |

## Building from Source

```sh
cargo run --release
```

To use a custom hotkey (for example after disabling Apple Spotlight's `⌘ Space` in **System Settings → Keyboard → Keyboard Shortcuts → Spotlight**):

```sh
cargo run --release -- --hotkey cmd+space
# or
SUPREMECOMMANDER_HOTKEY=cmd+space cargo run --release
```

### Bundling locally as `SupremeCommander.app` + `.dmg`

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
./scripts/bundle-macos.sh --package
open dist/SupremeCommander.app
```

This creates a universal `dist/SupremeCommander.dmg`. Local builds use ad-hoc signing. Without `SPARKLE_PUBLIC_KEY`, the menu links to GitHub Releases and automatic updates are disabled. To test the signed update path without Apple credentials, run `./scripts/test-release.sh`. It uses a temporary key and isolated test app.

## Releasing & CI/CD

### One-time setup

1. Run `./scripts/setup-sparkle.sh` with GitHub CLI signed in to the repository. It creates an Ed25519 key in your login Keychain, sets the `SPARKLE_PUBLIC_KEY` Actions variable and uploads `SPARKLE_PRIVATE_KEY` as an Actions secret. Back up the key securely. Keep the same pair across releases: installed copies require a valid signed feed.
2. Once enrolled in the Apple Developer Program, add these **Actions secrets**: `APPLE_CERTIFICATE_P12` (base64 of the exported **Developer ID Application** certificate and private key), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`, `APPLE_APP_PASSWORD` (app-specific password), and `APPLE_TEAM_ID`.
3. Allow the release workflow to push the generated `Casks/supremecommander.rb` to `main`. It pins the versioned DMG URL and SHA-256; the app and Homebrew use the same file.

### Publish a release

Update the version in `Cargo.toml` and `Cargo.lock`, merge to `main`, and tag that commit (e.g. `git tag v0.2.0 && git push origin v0.2.0`). The Release workflow also accepts manual runs **on a matching tag**.

CI runs Clippy, unit tests and a universal packaging smoke test. The release job signs the app and embedded framework, notarizes and staples the app before building the DMG, then signs, notarizes and staples the DMG. It verifies the disk image and Sparkle signatures before publishing `SupremeCommander.dmg`, `SHA256SUMS.txt` and `appcast.xml` together. The stable feed points at a version-specific download to keep checks and downloads consistent across releases.

## Headless Snapshots & Tests

```sh
cargo test
cargo build
./target/debug/supremecommander --scene apps --crop sc-root --scale 2 --snap apps.png
./target/debug/supremecommander --scene clipboard --crop sc-root --scale 2 --snap clipboard.png
./target/debug/supremecommander --scene math --crop sc-root --scale 2 --snap math.png
```
