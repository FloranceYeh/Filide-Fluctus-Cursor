# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.3.0] - 2026-12-25

### Added
- 32×32 normalized cursor fingerprinting (`1024` bits) with interior `luma_mask` matching and hashing, distinguishing solid-filled cursors with identical alpha silhouettes (such as `zoom-in` `+` vs. `zoom-out` `-`).
- **10 built-in native 32×32 Windows/Chromium cursor templates**: `grab`, `grabbing`, `copy`, `alias`, `col-resize`, `row-resize`, `vertical-text`, `cell`, `zoom-in`, and `zoom-out`.
- Win32 monochrome cursor `(AND, XOR)` truth-table synthesis during fingerprint capture, enabling interior contrast extraction for cursors without `hbmColor`.
- Automatic filtering of known standard OS `HCURSOR` handles across hotkey, countdown, and 15-second recording fingerprint capture paths.
- 32×32 fingerprint preview in the settings GUI displaying silhouette and `luma_mask` interior details together, plus live capture status signaling (`capture-status.signal`).

### Changed
- Release workflow now runs `cursor-platform-win` unit tests, supports optional `publish_release` on `workflow_dispatch`, and falls back to auto-generated release notes when a matching `CHANGELOG.md` section is absent.
- Match `zoom-in` and `zoom-out` directly via 32×32 `luma_mask` fingerprints without the legacy interior heuristic override.

### Fixed
- Sync static fallback cursors on startup when enabled and initialize the settings UI indicator to match.
- Temporarily restore the native cursor during hotkey fingerprint capture and log capture/parse warnings.
- Save 15-second auto-recorded custom fingerprints as pending until assigned to a cursor kind.
- Hide native cursors for custom `HCURSOR` handles mapped to standard cursor kinds.
- Fix settings GUI polling timer for reloading newly captured fingerprints.

## [1.2.0] - 2026-12-25

### Added
- Full **30/30** parity with **FIlide Cursor** in the built-in `assets/packs/filide-cursor.ffcpack` and `cursor_geometry.rs` (light & dark themes):
  - Windows standard / Control Panel slots: `alternate` (`up` / `OCR_UP`), `pen` (`nwpen`, pack/preview only — no public `OCR_NWPEN`), `location` (`pin` / `OCR_PIN`), and `person` (`person` / `OCR_PERSON`).
  - Extended app-defined cursors: `grab`, `grabbing`, `copy`, `alias`, `context-menu`, `vertical-text`, `cell`, `zoom-in`, `zoom-out`, `col-resize`, `row-resize`, `all-scroll`, and `right-ptr`.
- Canonical `CursorKind` ID / Windows slot / Chinese label mapping (`id()`, `windows_slot()`, `display_name_zh()`, `from_id()` with aliases, `ALL_STANDARD`, `ALL_EXTENDED`, `ALL_KNOWN`).
- Lightweight 16×16 normalized silhouette fingerprinting & bounded `HCURSOR` cache (`FingerprintRegistry`), with **6 built-in Windows Chromium templates** (`grab`, `grabbing`, `copy`, `alias`, `cell`, `zoom-in` / `zoom-out`).
- Theme- and DPI-independent lens interior `+` / `-` contrast check to distinguish `zoom-in` from `zoom-out`.
- Zero-injection hiding of extended app-owned native cursors via dynamically loaded `magnification.dll` (`MagShowSystemCursor`), automatically restored on standard cursors, fallback, pause, or exit.
- Dynamic settings preview chips loaded from the active `.ffcpack` theme (`PackThemes::available_kinds`).
- One-shot `--dump-fingerprints [--seconds N] [--out path]` collector mode (no `WH_MOUSE_LL` hook installed, writes copy-pasteable Rust literals to a file).

### Changed
- Centralized all Windows `OCR_*` / registry slot mappings and built-in custom `HCURSOR` fingerprints into `crates/cursor-platform-win/src/cursor_mappings.rs`.
- Updated `README.md` and `docs/cursor-pack-guide.md` for all 30 cursor IDs, naming hierarchy (**Filide** style + *Fluctus* motion), dynamic preview behavior, and fingerprint collection workflow.
- Align workspace `Cargo.toml` license metadata from `MIT` to `GPL-3.0-only` to match `LICENSE` and `README.md`.
- Release workflow now extracts GitHub Release notes directly from the matching `CHANGELOG.md` section.

### Fixed
- Update cursor DPI scale dynamically per monitor under the pointer via `MonitorFromPoint` + `GetDpiForMonitor` instead of locking to startup `system_dpi()`.
- Avoid installing the global `WH_MOUSE_LL` hook in `--dump-fingerprints` mode (which stalled mouse input without a Win32 message loop).
- Fix `HCURSOR` type inference in `fingerprint.rs` and settings GUI hint text.

### Removed
- Remove `.github/workflows/ci.yml` (releases continue to build and publish via `.github/workflows/release.yml`).

## [1.1.0] - 2026-12-25

### Added
- Optional UAC elevation toggle ("以管理员权限运行") in both the system tray menu and settings UI, with safe `--wait-pid` handoff on relaunch.

### Fixed
- Wire `yield_on_fullscreen` and `yield_on_elevated` configuration flags into `AppRuntime::step` so disabling automatic yield takes effect.
- Apply the active `.ffcpack` cursor pack when rebuilding synced static cursors alongside theme, seed color, and size.
- Move Windows cursor lease unit tests after the implementation block.

### Removed
- Remove the unused legacy SVG `cursor-pack` crate and `usvg` workspace dependency (`Cargo.lock` -239 lines).

## [1.0.1] - 2026-12-25

### Fixed
- Use the Windows native file picker for `.ffcpack` imports, avoiding PowerShell startup and improving DPI scaling.
- Enable the Win32 I/O APIs required by named-pipe imports.
- Remove unused registry imports from Windows file association code.

### Changed
- Rename the application Cargo package to `filide-fluctus-cursor` and align Windows product metadata and pack association labels.

## [1.0.0] - 2026-12-24

### Added
- Unified `.ffcpack` vector cursor pack format with built-in **FIlide Cursor** template, directory scanning, import, and one-click hot-switching.
- Dynamic `material-colors` (HCT / MD3) palette generation for both cursor semantic tokens and the Fluctus Dashboard light/dark theme.
- Windows HKCU (no-admin) `.ffcpack` file association (`associate_ffcpack`, enabled by default) with automatic path sync when moving the single executable, dedicated multi-size icon resource (`,1`), Explorer refresh via `SHChangeNotify`, and named-pipe single-instance forwarding into an in-GUI confirmation modal.
- Unified single-executable architecture (`Filide-Fluctus-Cursor.exe`) dispatching `--gui`, `--guard`, and `--import`.
- Per-Monitor DPI V2 awareness, PathMorph cursor transitions, anchored drag/elastic/tilt/heading inertia, scroll wheel spinner, independent left/middle/right button animations, shake-to-find magnification, and single-shot static fallback cursor sync.
- Native Win32 tray thread, global pause/resume hotkey (`Ctrl + Alt + M`), optional Windows startup registration, and crash-recovery guard process.
- Automated `v*` tag verification, Windows x64 release packaging, SHA-256 checksums, and GitHub Release publishing in `.github/workflows/release.yml`.

### Fixed
- Unified `progress` / `wait` glow luminance ladder (`18 -> 40 -> 68 -> 88`) and exact-perimeter uniform seamless dash sweeps with zero stutter or step jumps.
- Unified all cursor outlines and tinted surfaces to MD3 semantic tokens (no raw RGB literals).
- Seamless looping across promo GIF assets, optimized at native 2× Retina resolution with `ffmpeg`.
