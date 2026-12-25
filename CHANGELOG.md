# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
