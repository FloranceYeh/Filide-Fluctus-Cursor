# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.7.4] - 2027-01-02

### Added
- **Issue reporting guide**: The README now explains how to report issues respectfully and ask clear, actionable questions.

### Fixed
- **Windows cursor handoff**: Prevented the cursor flash caused by `SPI_SETCURSORS` when `YieldToNative` hands control back to Windows, and added automatic recovery when the blank cursor falls out of sync.
- **Platform-specific builds**: Restricted `blank_cursor_row_bytes` to Windows builds and test builds.

## [2.7.3] - 2027-01-02

### Added
- **Logging and diagnostics**: Added log rotation at 2 MiB, a panic hook, and a startup summary.

### Changed
- **Marketplace pack updates**: Updates now check semantic versions, support batch updates, and preserve pack order.
- **Documentation cleanup**: Removed the obsolete refactor log and outdated roadmaps.

### Fixed
- **Logging compatibility**: Fixed logging code to support Rust 1.80 (the minimum supported version) and pass the `clippy::expect_used` lint.

## [2.7.2] - 2027-01-02

### Changed
- **Idle animation timing**: The delay before idle animations start can now be configured independently of the sleep delay.

### Fixed
- **Windows on VirtualBox**: Use DirectX 12 for rendering and clip the GUI to its rounded corners.

## [2.7.1] - 2027-01-02

### Changed
- **Pack formatting**: Reformatted all cursor packs to follow the new formatting rules.
- **GUI tests**: The SHA-256 unit test no longer depends on a bundled pack file.

### Fixed
- **Elevated drag-and-drop on Windows**: Fixed access-denied errors on the import pipe while keeping client permissions to a minimum. Switched to `WM_DROPFILES` and updated the UIPI filter so files can be dropped onto an elevated window and wake it on drop.

## [2.7.0] - 2027-01-01

### Added
- **English and Simplified Chinese**: Switch languages from the top bar. Localization covers settings, the marketplace, the About page, shared controls and dialogs, built-in pack metadata, and validation errors.
- **Motion v3.2 playback**: Added two-phase `hold_at` behavior and `ReleaseMode::Launch`.
- **Font variants**: Choose Basic, SC, or CJK SC from variant chips. Additional fonts download on demand and load without restarting; use the right-click menu to remove downloaded variants.
- **Bilingual project resources**: Added English and Simplified Chinese issue templates and release notes, with contributor filtering in the release notes.

### Changed
- **Font packaging**: The app embeds a non-removable FilideFont Basic baseline instead of bundling the Simplified Chinese TTFs. Slim font variants are available as downloads, with system fonts as a CJK fallback.
- **Pack translations**: Extension packs can now carry their own translations in optional `i18n` fields. The app’s translation catalogs are embedded and loaded by `cursor-core`.

### Fixed
- **Preview and runtime localization**: Translated transition-style chips in the preview and fixed error formatting for fingerprints on Windows and macOS.
- **Font downloads**: Corrected the release URL by removing a duplicate `latest/download` segment.
- **Cross-platform builds**: Restricted the Arch updater’s Linux-only translation import to Linux builds.

## [2.6.0] - 2026-12-31

### Added
- **System HUD attachment pack**: Display system metrics on the cursor with separate CPU and memory widgets, a wavy battery ring, and a smooth seconds ring.
- **Signal-driven attachments**: Bind system signals to individual parts to control visibility, motion, overlay paths, state variants, and text badges. Signals are polled on demand across platforms.
- **Attachment pack management**: Import and manage external `.ffapack` files from Appearance, with dedicated navigation, a purple theme, marketplace support, and file associations.
- **Attachment configuration and testing**: Configure and apply v2 attachment profiles in separate tabs. Assign targets directly with conflict prevention, inspect active cursor pack types and fingerprints, and preview contexts in a test strip. Pack and target groups are collapsible.

### Changed
- **Built-in attachments**: Removed the bundled Cat Ears pack as attachment packs move to external `.ffapack` files.
- **Pack icons**: Standardized the cursor glyph across pack icons and gave `.ffapack` files a distinct star-and-circle icon.

### Fixed
- **Attachment loading and effects**: Load attachment packs on startup, deduplicate profile IDs, correct slot mappings, isolate runtime settings, and forward click ripple and spark effects.
- **Layout and rendering**: Let cursor chips wrap in the Apply tab and align signal text badges to whole pixels.
- **Runtime and build**: Initialize signal polling correctly on macOS and synchronize `Cargo.lock` with the renderer’s `ab_glyph` dependency.

## [2.5.0] - 2026-12-31

### Added
- **Adaptive overlays**: Added DPI-aware surface sizing with adaptive size tiers, edge feathering, and renderer resizing. On macOS, overlays now resize at runtime.
- **Screen-space effects**: Added screen-space effects layer planning, merged overlapping redraw regions, and paused effects in fullscreen.
- **Motion v3.1**: Added a shared driver for overlays and emitters, preset application, and per-shape part tags and pivots with local part tracks.
- **Settings resets**: Added separate actions to reset motion settings or restore all settings to their defaults.
- **Cursor pack coverage**: Added a raster diagram that shows which cursor roles a pack covers.

### Changed
- **Overlay performance**: Increased default overlay edge lengths, capped dynamic overlay size on macOS, and skipped redundant Retina supersampling above 512 px.
- **Motion rendering**: Optimized rendering for overlays and emitters.
- **Linux launcher**: Unified the desktop entry so it starts both the tray and the cursor effect in the background.

### Fixed
- **Motion slots**: Corrected sampling of part tracks, overlays, and emitters in context and button slots.
- **Seed capability**: Corrected how the GUI determines effective seed support.

## [2.4.1] - 2026-12-30

### Added
- **Release automation**: Added a workflow that opens release pull requests with AI-generated changelogs.

### Changed
- **Windows tray icon**: Simplified tray icon visibility handling with `Result::inspect`.

### Fixed
- **Windows startup and relaunch**: Retry tray icon creation if it fails at startup, and bring the settings window to the foreground when the app is relaunched (#73).

## [2.4.0] - 2026-12-30

### Added
- **Per-layer timelines, dynamic channels & blend modes (#71)**: Added normalized time `window` (`[start, end]`) and `window_outside` (`hidden` / `hold`) for `overlay_paths` and `emitters`, per-layer `tracks` with 25 `OverlayChannel`s (including `stroke_scale`, `hue_shift_deg`, geometry, and `wave_*`) and 11 `EmitterChannel`s (including `opacity`, `hue_shift_deg`, transforms, `angle_deg`, `spread_deg`, `speed_scale`, `size_scale`, and `gravity_y`), per-layer RGB `color` override, `blend_mode` (`normal` / `screen` / `add`), and emitter `life_stagger` (`0.0..=0.95`) for continuous particle streams.
- **Marketplace filters & quick actions (#70)**: Added install-status and capability filters in the community marketplace, plus quick action buttons to open the packs folder and clear the market cache.

### Changed
- **GUI polish (#70)**: Removed the unused preview response graph, kept the context test strip full-width with a right-aligned jump button, matched issue card default height to left-column cards, used the accent color for active scrollbar handles, and replaced hyphens with spaces in related project labels.

## [2.3.2] - 2026-12-30

### Added
- **Marketplace download stats & popularity ranking (#68)**: Added background loading and local caching for community `stats.json` (from the rolling `packs-dist` release), Release-first pack downloads with SHA-256/size verification and raw/external fallback, per-pack download counts, a Default/Popular sort toggle with `#N` rank badges, and cumulative app download stats on the About page.

### Fixed
- **Release workflow changelog extraction**: Fixed a variable assignment order bug in `.github/workflows/release.yml` where `$notes` was never assigned inside the changelog match loop, causing GitHub Releases to fall back to auto-generated commit notes instead of reading `CHANGELOG.zh-CN.md` / `CHANGELOG.md`.

## [2.3.1] - 2026-12-30

### Added
- **Markdown release notes rendering (#66)**: Added a dependency-free Markdown parser and MD3 renderer in the update card supporting headings, nested lists, block quotes, fenced code blocks, horizontal rules, inline emphasis/code, safe `http`/`https` link validation, and compact labels for GitHub PR/Issue/Compare URLs.
- **Context state quick test strip (#65)**: Added a contextual test strip under Event Animations → Context State with hover/select/drag widgets (`Wait`/`Progress`, `Pointer`, read-only selectable text, spring-back drag slider) and a quick jump button to Preview.

### Fixed
- **Context test strip alignment & tooltip (#65)**: Aligned labels, test widgets, and the Preview jump button on the same horizontal midline, removed the duplicate hover tooltip on the text-selecting input, and widened the text-select box and drag test track to 200px.

## [2.3.0] - 2026-12-29

### Added
- **Motion Engine V3 (`.ffmpack` `format_version: 3`)**: Added layered `overlay_paths`, directional/inward `emitters`, faux-3D tilt channels (`rotate_x_deg`, `rotate_y_deg`), `overlay_progress` / `overlay_opacity`, `OverlaySpace` (`world`, `cursor`, `local` aligned to cursor `rig.axis`), `LayerTransform`, and unified `PlaybackSpec` with parameter overrides (`duration_ms`, `playback_direction`, `playback_repeat`, `playback_hold`, `release_mode`, `release_ms`).
- **Arch Linux in-app updater (#57)**: Added SHA-256 and KWin ABI verified pacman package updates via `pkexec` on Arch Linux x86_64, with post-update KWin effect reload, tray restart, and helper cleanup.
- **Conditional path inversion & comet performance (#55)**: Added configurable luma-difference threshold for Windows path inversion, independent comet colors with dot inversion inheritance, asynchronous desktop sampling (`screen_sampler`), dot layer caching, dirty-rect bounds, and tray double-click to open/focus settings.

### Changed
- **Removed legacy `long_press_hold_*` toggle**: Hold and release behavior is now defined by each motion's `playback` specification and customizable via user `params` overrides.
- **Relaxed effect channel scope**: `ripple_opacity` and `particle_opacity` can now be used on any declarative motion, not only `click`.

### Fixed
- **Forward-compatible motion pack header pre-check (#61)**: Pre-check `format_version` (and surface `min_ffc_version` when present) in `MotionPack::from_json_str` before full serde deserialization so future schema versions report an actionable version error instead of `unknown variant`.
- **Dev mode GUI cleanup**: Terminate the spawned `--gui` child process tree when stopping or restarting `scripts/dev.ps1` and `scripts/dev.sh`.
- **Bitmap cursor retention during movement dot morph (#55)**: Keep bitmap cursors visible when movement reaches a full dot.

## [2.2.1] - 2026-12-29

### Added
- **Community marketplace motion pack capability tags**: Added optional `events`, `uses_physical_inputs`, `uses_declarative_waves`, `uses_effects`, and `uses_operators` parsing to `CommunityPackEntry`, displaying compact event coverage, capability labels, and minimum version warnings (only when incompatible) on motion pack cards.

## [2.2.0] - 2026-12-29

### Added
- **Motion engine Phase 1 (composition & stability)**: Unified desktop runtime and settings preview on `SceneAnimator` with explicit `MotionSample` slot ordering and clamping; switched spring, inertia, and scroll solvers to analytical solutions with 720 Hz fixed sub-stepping for move filtering; hardened `PathMorph` pairing and interpolation for high-curvature contours, mismatched subpath counts, and invert masks; added 60 / 144 / 240 Hz replay tests.
- **Motion engine Phase 2 (secondary motion, context loops & physics inputs)**: Added optional `rig_anchors` for per-part secondary damping with parent inheritance; added five context state slots (`busy`, `text-selecting`, `dragging`, `hover-link`, `idle`); added `click` ripple/particle effect channels and `move` physical input mapping (`speed`, `acceleration`, `angular_velocity`).
- **Motion engine Phase 3 (`.ffmpack` v2 & authoring primitives)**: Added `format_version: 2` declarative `WaveSpec` tracks (`sine`, `triangle`, `damped_sine`, `pulse`) while preserving full `format_version: 1` compatibility; added `ParamSchema::group`, `MotionDef::presets` with key validation, and `MotionPackCapabilities` / `MotionPack::capabilities()`.
- **Motion engine Phase 4 (performance budgets, dirty rects & degradation policy)**: Added `DirtyRect` / `compute_alpha_dirty_rect`, `BudgetScenario` / `FrameBudgetTracker`, and `PlatformCapabilitiesHint` / `PlatformDegradationPolicy` in `cursor-render`.
- **Live preview response trajectory graph**: Added a rolling 120-frame target input vs. actual motion response chart at the bottom of the preview card.

### Changed
- **Unified event & card collapse behavior**: Moved context loops from Move Animation into Event Animations as a dedicated Context tab using collapsible dashed chip boxes, and hid detailed settings across all animation cards when their enable switch is turned off.
- **Unified motion reset & preset controls**: Restyled `render_motion_params` presets and reset buttons with `chip_button` in a fixed right-aligned footer row (disabled when no overrides exist) to eliminate vertical layout jumps while dragging sliders.

### Fixed
- **`idle` context fallback**: Fixed unbound `hover-link` blocking `idle` state loop playback.

## [2.1.1] - 2026-12-29

### Changed
- **Settings warning box**: Extracted a reusable notice box component in `cursor-gui` and reused the warning style for the Windows `CursorBaseSize > 32` hint while keeping severity variants reachable on non-Windows builds.
- **Promo assets wording**: Removed Windows/macOS-specific wording from generated promo assets.

### Fixed
- **Windows multi-monitor static fallback cursor scaling**: Rendered synced static fallback cursors using system DPI instead of per-monitor DPI so they no longer shrink on lower-DPI secondary monitors, without introducing blurry bitmap downscaling.
- **Windows `CursorBaseSize` detection in GUI**: Forwarded `system_cursor_base_size()` through desktop services so the settings page displays the warning when Windows's pointer size is set above the default (`32`).
- **Promo video script output path**: Output generated promo videos to the repository `dist/` directory instead of a hardcoded temporary path.

## [2.1.0] - 2026-12-29

### Added
- **Linux backend, KDE Plasma 6 Wayland route & Arch Linux packaging**: Added `cursor-platform-linux` (session detection, system `curl` HTTPS, `kdialog`/`zenity` dialogs, X11 prototype runtime) and the `cursor-kwin-engine` side-car (Unix socket + shared-memory frames) used by the KWin effect plugin, KDE tray, desktop integration scripts, `packaging/arch/PKGBUILD`, and the one-command `scripts/package-arch.sh` builder. Arch Linux `archlinux-x86_64` packages (`pkg.tar.zst` + SHA-256) are now built and published by the Release workflow, and Arch Linux checks run in the Cross-platform CI workflow.
- **Windows automatic remote-control compatibility**: Added `RemoteControlCompat` (`allow-capture` / `static-cursor` / `off`) so RDP sessions or sustained injected pointer motion (Sunshine, UU Remote, ToDesk, Sunlogin, RustDesk, Parsec, etc.) no longer leave remote viewers with an invisible pointer when capture exclusion is enabled. Includes tray and settings controls, diagnostics output, and one-time legacy config migration that preserves strict exclusion for existing capture-excluded configs.
- **Shared atomic config store**: Added `config_store` with cross-process OS locking (Windows `share_mode(0)`, Unix `flock`), atomic temp-file + rename writes, and 3-way field merging so concurrent GUI and runtime saves no longer lose updates or overwrite valid configs on read errors. The GUI now shows a recovery banner and retries automatically on lock contention or transient read failures, while keeping the original file protected.
- **Required issue title & label presets**: The 「关于」 page Issue form now requires a real title (blank or template-prefix-only titles are rejected) and attaches the matching `bug` / `enhancement` / `question` label when opening the GitHub new-issue page.

### Changed
- **GUI copy & layout**: Refreshed the 「关于」 page hero layout (larger app icon, unified tagline, open-source license/author row) and the 「辅助与性能」 page section captions (`性能` / `避让`), and kept section headers using the theme primary color.
- **README & docs**: Documented path-level invert, Windows desktop adaptation, remote-control compatibility, config store, issue-form requirements, the KDE Plasma 6 Wayland route, and Arch Linux packaging in `README.md`.
- **macOS runtime status**: Promoted macOS from `NativeRuntimeExperimental` to `NativeRuntimeAvailable` (`BackendStage::NativeRuntimeAvailable`, `cursor_overlay: true`), and updated README, `AGENTS.md`, `docs/platform-architecture.md`, `docs/roadmap.md` (M2 complete) and `docs/macos-rebuild.md` to describe the menu-bar runtime as a standard runtime instead of experimental/prototype.
- **Repository tooling**: Added the rustfmt pre-commit hook (`.githooks/pre-commit`).

### Fixed
- **Windows static fallback cursor clipping**: Off-center static fallback cursors (e.g. top-left pointer packs) are now cropped around their visible pixels and hotspot instead of being clipped by a fixed center-anchored canvas.
- **Windows remote compat stability**: Fixed concurrency and state-consistency issues in the remote-control compatibility path (persist-then-apply with rollback on save failure, atomic pointer activity tracking, and config signature checks to prevent GUI/runtime TOCTOU skew).
- **GUI & runtime startup**: Guarded startup config load contention with explicit retry states, stabilized the remote-input stress tests, and sync the 「关于」 page Issue editor height with the settings window.

## [2.0.3] - 2026-12-28

### Added
- **Path-level cursor inversion (`invert`)**: Added per-shape `invert` targets (`none` / `fill` / `stroke` / `both`) to `.ffcpack`, with Windows overlay support that inverts background pixels under annotated paths in real time; the built-in Filide Cursor pack now marks 30 paths as invertible.
- **Pack capability summary**: Unified seed color and path inversion under the 「光标包能力」 section in 「主题与拓展」, showing 「支持种子色 / 固定配色」 and 「支持反色」 according to the active cursor pack.
- **Community marketplace pack details**: Cursor pack cards now show light/dark cursor counts (e.g. `亮色 30 + 暗色 30`) and capabilities (`支持种子色` / `固定配色` / `支持反色`), while the minimum client version requirement is only shown when the running client is incompatible.

### Changed
- **Capability wording & pack cards**: Unified the invert capability label to 「支持反色」, split appearance pack cards into reusable rows with unified capability styling, and aligned the global cursor size label weight.
- **Windows overlay performance**: Tightened invert capture rectangles and gated mask work on the `invert_cursor_paths` config.

### Fixed
- **Windows in-app updater integrity level**: Preserved the original executable's mandatory integrity label on both the staged update and `.bak` rollback copy so binaries extracted in low-integrity directories no longer launch at Low IL; tainted executables are promoted back to Medium IL automatically. Added a Windows startup integrity guard that warns via a native dialog and exits instead of silently spinning in the background.
- **Windows overlay self-capture**: Avoided self-capture flicker when capture exclusion is disabled.
- **Render & path morph**: Preserved the invert mask and avoided stroke alpha dips during `PathMorph` transitions.

## [2.0.1] - 2026-12-28

### Added
- **Open-GUI global hotkey (`open_gui`)**: Added a configurable global shortcut on Windows and macOS to open or focus the settings window (default unbound), integrated with existing hotkey conflict detection and menu shortcut hints.
- **Hide tray / menu-bar icon (`hide_tray_icon`)**: Added an option on Windows and macOS to hide the system tray or menu-bar icon while keeping the background runtime active, with an MD3 confirmation alert recommending an open-GUI shortcut before hiding.

### Changed
- **Promo assets & README**: Unified all 9 `assets/promo/` images to the light mint-white theme, removed duplicate drag/click panels from `motion-morph-demo.gif`, updated `fingerprint-mapping-demo.gif` and `generate_promo_video.py` to cover all 17 built-in templates and macOS CGS shape matching, and refreshed macOS Gatekeeper / auto-updater notes in `README.md`.

## [2.0.0] - 2026-12-28

> **Note for v1.6.1 users:** The new in-app updater ships in `v2.0.0`. Please download and install `v2.0.0` manually once; subsequent releases can be updated directly inside the app.
>
> **macOS Gatekeeper note:** The Universal 2 `.app` bundle is ad-hoc signed (`codesign --force --sign -`) and **not** notarized by Apple. If macOS blocks it on first launch, move `Filide Fluctus Cursor.app` into `/Applications` and run:
> `xattr -dr com.apple.quarantine "/Applications/Filide Fluctus Cursor.app"`
> (If you are upgrading from an older copy, you can also verify the archive checksum using the attached `.sha256` file.)

### Added
- **In-app update checking & safe self-update**: Added GitHub Releases checking (with `releases.atom` fallback), mandatory SHA-256 verification (`digest` or `.sha256` sidecar), zero-`unsafe` Central Directory ZIP extraction, macOS `codesign --verify --strict` validation, detached `--apply-update` replacement helper with atomic rollback, and coordinated Windows shutdown/rollback on launch failure.
- **Native macOS experience & shortcuts**: Added menu bar monochrome template icon, padded squircle `app-icon.icns`, native top-left traffic lights, `Regular` activation policy on `--gui`/pack-import launches, custom cursor fingerprint mappings and capture workflow, and global cursor shortcuts with formatted hotkey display.
- **Cross-platform debug workflow**: Added `--debug` launch flag (`FFC_DEBUG_MODE=1`), compile-time 8-char Git SHA injection in `cursor-gui` (with `-dirty` detection), and zero-dependency watch-and-restart dev scripts (`scripts/dev.sh`, `scripts/dev.ps1`).
- **Resizable frameless settings window**: Added 8-direction edge/corner resizing, maximize/restore controls, and double-click maximize on Windows/Linux, while keeping native AppKit resizing and traffic lights on macOS.

### Changed
- **Architecture cleanup & docs**: Completed phased refactor (`LaunchMode`, `SessionCommand`, `launch.rs`, `shell.rs`, `win_polling.rs`, `LayoutTokens`), added `CONTRIBUTING.md`, `docs/linux-architecture.md`, and `.gitattributes`, and refreshed `README.md` to lead with product features and accurate platform/build guides.
- **GUI & copy polish**: Unified action buttons and fingerprint card layout, repaired About page two-column overflow/responsive stacking, refreshed minimum window size on DPI changes, and standardized `Filide Cursor` brand casing.

### Fixed
- **Windows OLE drag-and-drop & `SysDragImage` layering**: Recognized `ole32.dll` private drag cursors (`#1`–`#7`) across Windows versions and DPI scales, added 1-cell cross-DPI outline tolerance in `CursorFingerprint::similarity`, raised the dynamic overlay above `SysDragImage` with bounded retries, and stabilized the Explorer text cursor.
- **Security, IPC & runtime reliability**: Hardened Windows named pipe SDDL (`FILE_FLAG_FIRST_PIPE_INSTANCE`, `PIPE_REJECT_REMOTE_CLIENTS`, user SID write-only, clean wake & join on drop), failed fast on incomplete system cursor backups, fixed `shell_guard.rs` unaligned reads and elevated `CreateMutexW` `ERROR_ACCESS_DENIED`, added `raw.githubusercontent.com` → jsDelivr → GitHub Contents API three-tier proxy fallback on Windows/macOS, throttled macOS hide-helper `reassert_hidden` IPC, cleaned up hide-helper child processes on drop, and fixed macOS `http.m` timeout races.
- **Core & render fixes**: Added PCA non-finite coordinate guards, shortest-arc ±180° scroll return, single-application transition opacity/screen translation, and declarative finder-scale activity checks.

## [1.6.1] - 2026-12-27

### Fixed
- Restored visible system cursors when suspending desktop rendering or relaunching with UAC elevation, and kept cursor state synchronized after static-cursor application failures.

## [1.6.0] - 2026-12-26

### Added
- **Community pack marketplace**: Added a built-in `社区市场` page backed by `Fluctus-Community-Packs` with local disk caching for `index.json` and preview PNGs, mandatory `sha256` / `size_bytes` verification on download, pagination (`10` packs per page) with a bounded async preview queue (`3` concurrent requests) and retry-on-failure, click-to-zoom preview lightbox, large filter pills, and collapsible `motion_names` chips on motion pack cards (no redundant corner label).
- **Optional bitmap cursor compatibility**: Added `PackBitmap`, `PackBitmapFrame`, and optional `PackCursor.bitmap` in `cursor-core`, plus zero-dependency base64/PNG decoding and direct hotspot blit rendering (static or `.ani`-style multi-frame playback) in `cursor-render`. Vector deformation, drag/rotation, press animations, `PathMorph`, and seed-color recoloring are intentionally skipped for bitmap cursors.
- **Pack management & compatibility warnings**: Added optional `min_ffc_version` with warn-only checks (never blocking local imports), right-click deletion for external `.ffcpack` / `.ffmpack` chips (including invalid packs), icon-matched light/dark pack badge colors, and extra author/metadata display for `Fluctus Extra`.
- **Issue templates & promo assets**: Added GitHub issue templates linking to community pack submission, `AGENTS.md`, a community marketplace promo image (`assets/promo/marketplace-demo.png`), README link, and marketplace video scene script.

### Changed
- **Release workflow & docs split**: Stopped uploading pack files in `.github/workflows/release.yml`, linked pack guides directly to `Fluctus-Community-Packs`, and updated release contributor generation to resolve real GitHub `@login` mentions via the Compare API with `users.noreply.github.com` fallback.
- **GUI structure & cleanup**: Split the monolithic `cursor-gui` `lib.rs` into `pages`, `widgets`, and `pack_io`, locked the marketplace refresh button width, removed the redundant curve animation preview strip and placeholder marketplace motion preview strip, and added unit tests for app settings, logging, and CLI parsing.

## [1.5.0] - 2026-12-26

### Added
- **Streamlined About page & Issue feedback form**: Replaced the legacy playground page with a dedicated `关于` page at the bottom of the navigation rail featuring a native vector cursor icon, wrapped Star/Releases buttons, related project links, a left-column quick actions card (`打开配置目录`, `复制诊断信息`), and a right-column full-height Issue form with compact template pills (`漏洞报告`, `功能请求`, `使用咨询`), editable title input, and URL-encoded GitHub Issue submission.
- **Live environment diagnostics**: Added `os_version_string()` (`RtlGetVersion` on Windows for accurate Windows 10/11 reporting) and built-in/external `.ffcpack` / `.ffmpack` pack detection (filenames only, without leaking local user paths) to the pre-filled Issue diagnostics.
- **Extended motion engine & curve previews**: Added extra cursor motion channels, synchronized center transition mode, display-rate follow mode, and visible-only looping cursor previews for response curves.
- **Release workflow enhancements**: Updated `.github/workflows/release.yml` to fetch full git history, append release contributors to release notes, and upload `filide-cursor.ffcpack`, `fluctus-motion.ffmpack`, and `fluctus-extra.ffmpack`.

### Changed
- **Removed global reset button**: Removed the global `恢复默认设置` button from the navigation rail footer.
- **Shell class chip alignment**: Matched custom native-fallback window class chip height and styling with built-in tags.
- **Static cursor sync prompt**: Prompted static cursor sync when appearance settings change.

### Fixed
- **Capture exclusion default**: Disabled `exclude_from_capture` by default to prevent invisible cursors inside DXGI/WGC-captured windows (such as Lossless Scaling).
- **Overlay stability & responsiveness**: Kept overlay origin stable during animations, throttled overlay z-order recovery, yielded cleanly during Alt+Tab and higher Z-order band occlusion, survived UAC desktop switches, reduced presentation overhead, improved drag responsiveness, and cached exact cursor poses, palettes, and morph contours.
- **Wheel hook & GUI stability**: Avoided wheel hook startup deadlock, stabilized fingerprint previews while scrolling, and fixed a `NaN` layout panic in the About page Issue editor.

## [1.4.0] - 2026-12-25

### Added
- **`.ffmpack` motion pack format & built-in pack**: Added decoupled motion pack support (`format_version: 1`) with the embedded `assets/packs/fluctus-motion.ffmpack` (`Fluctus Motion` v1.0.0), covering 5 `MotionEventKind` categories (`move`, `switch`, `click`, `scroll`, `finder`) and 7 built-in presets (`anchored-drag`, `path-morph`, `primary-press`, `squeeze`, `secondary-wing`, `scroll-spinner`, `magnify-focus`).
- **Windows `.ffmpack` file association & drag-and-drop import**: Added HKCU (no-admin) `.ffmpack` file association with a dedicated multi-size icon resource (`,2`), single-instance import confirmation modal, and drag-and-drop import for both `.ffcpack` and `.ffmpack` files directly into the settings GUI.
- **Multi-pack layering**: Enabled layering multiple `.ffcpack` cursor packs and `.ffmpack` motion packs (`enabled_cursor_packs` / `enabled_motion_packs`), where later packs override earlier ones cleanly.
- **`ParamSchema::enabled_when` dependency syntax**: Added declarative AND/negation (`"!flag"`) parameter dependency rules with validation and unit test coverage (`enabled_when_gates_and_validates`), e.g. gating `max_deg` on `["!unlimited"]` and `unwind_turns` on `["unlimited", "auto_return"]`.
- **Decoupled `SlotPlayer` exclusive dispatch**: Introduced independent per-slot `SlotPlayer` playback and `Config::motion_bindings` / `motion_param_overrides`, removing hardcoded built-in motion ID blacklists across runtime and GUI preview.
- **Global `morph_by_center` transition option**: Applied center-pivot morphing followed by hotspot alignment globally across all cursor switch transition animations.
- **Decoupled finder motion with trigger sensitivity**: Added `MotionEventKind::Finder` with the `magnify-focus` (`放大聚焦`) preset and configurable trigger `sensitivity` (`0.5×–2.0×`, default `1.0×`).
- **Per-pack collapsible dashed chip boxes & grouped fingerprint dropdown**: Rendered one collapsible dashed chip box per source pack across motion and cursor selection views, and grouped the fingerprint target dropdown by cursor pack.

### Changed
- **Settings navigation & tab renames**: Reorganized and renamed tabs to align with actual capabilities: `主题与拓展`, `移动动画`, `事件动画` (containing `左键点击`, `中键点击`, `右键点击`, `滚轮动画`, `寻针动画`), `指纹映射`, and `辅助与性能`.
- **Schema-driven independent parameter rows**: Rendered scroll and finder motion parameters directly from `ParamSchema` on independent rows (`Float`, `Bool`, `Enum`, `Curve`).
- **Layered cursor pack decoupling**: Updated runtime and GUI to respect layered cursor pack declarations via `cursor_is_radial`, `cursor_rig`, `effective_cursor_counts`, and multi-pack `pack_supports_seed` / `pack_default_seed`.
- **Finder naming alignment**: Renamed `寻针放大` → `寻针动画` and the built-in preset `shake-magnify` / `晃动放大` → `magnify-focus` / `放大聚焦` so the trigger event (shaking) and motion behavior (magnifying focus) stay distinct.
- **Documentation**: Updated `README.md`, `docs/motion-pack-guide.md`, and `docs/cursor-pack-guide.md` for `v1.4.0`.

### Fixed
- Prevented `follow_heading` from overriding externally bound move animations by computing `effective_move_style` before heading tracking.
- Fixed external switch, scroll, and opacity sampling in `MotionSample` (including `TransitionAnimator::progress`, `motion_sample.opacity` in vector/morph drawing, signed scroll pendulum rotation, and GUI preview wiring).
- Reset `ScrollSpinner` cleanly when switching or clearing scroll bindings.

### Removed
- Removed 6 unused dead helper functions across `cursor-gui` and `cursor-app` and consolidated import reload paths onto `load_motion_registry_paths_for_gui`.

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
- Full **30/30** parity with **Filide Cursor** in the built-in `assets/packs/filide-cursor.ffcpack` and `cursor_geometry.rs` (light & dark themes):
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
- Unified `.ffcpack` vector cursor pack format with built-in **Filide Cursor** template, directory scanning, import, and one-click hot-switching.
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
