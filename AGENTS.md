# AGENTS.md

Guidance for coding agents working in **Filide Fluctus Cursor**.

## Project Overview

- **Product**: Dynamic cursor engine with shared *Fluctus* motion, packs, rendering and GUI for **Filide Cursor**. The production desktop runtime covers Windows and macOS (Windows full runtime, macOS menu-bar runtime); Linux has the shared settings/preview foundation, an X11 prototype runtime, and a KDE Plasma 6 Wayland route (KWin effect plugin + separate Rust engine + KDE tray). See `docs/platform-architecture.md` and `docs/linux-architecture.md`.
- **License**: `GPL-3.0-only`
- **Toolchain**: Rust `stable` (`rust-version = "1.80"`, edition `2021`), components `rustfmt`, `clippy` (see `rust-toolchain.toml`).
- **Brand casing**:
  - `Filide Fluctus Cursor` / `Fluctus Cursor` — this overlay engine
  - `Filide Cursor` — static cursor theme pack (capital `FI`)
  - `Fluctus Community Packs` — community pack repository (`FloranceYeh/Fluctus-Community-Packs`)

## Workspace Layout

```text
crates/
├── cursor-core/          # Platform-agnostic config, motion/rig math, `.ffcpack` / `.ffmpack` parsing
├── cursor-platform/      # OS-neutral input, frame, desktop-service and path contracts
├── cursor-platform-desktop/ # Native desktop-service composition and dialogs
├── cursor-platform-win/  # Win32 hooks, overlay window, shell guard, elevation, DPI, WinINet HTTP (`http.rs`)
├── cursor-platform-linux/ # Linux session detection, curl HTTPS, kdialog/zenity dialogs, X11 prototype runtime
├── cursor-kwin-engine/   # KDE Plasma Wayland side-car engine (Unix socket events + shared-memory RGBA frames)
├── cursor-render/        # Geometry cache, rig vector renderer (`tiny-skia`), transforms (shared geometry and rig rendering)
├── cursor-guard/         # Watchdog / recovery helper binary
├── cursor-gui/           # Settings GUI (`eframe` / `egui` 0.31 + MD3 theme)
│   └── src/
│       ├── lib.rs            # App state, lifecycle, import modal, nav rail, preview, `run_gui`
│       ├── launch.rs         # eframe `NativeOptions`, native window rounding/chrome setup
│       ├── shell.rs          # Frameless rounded shell layout, 8-direction resize, title bar
│       ├── pages/            # One module per nav page: `appearance`, `motion`, `buttons`, `fingerprints`, `performance`, `marketplace`, `about`
│       ├── widgets.rs        # Shared MD3 controls, selectors, parameter rows, collapsible chip boxes
│       ├── pack_io.rs        # Config load/save, pack directory scanning/importing
│       ├── marketplace.rs    # Community pack index fetch, SHA-256 verification, atomic install
│       ├── md3_theme.rs      # Material Design 3 tokens, fonts, cards, switches
│       ├── preview.rs
│       └── seed_color_picker.rs
└── cursor-app/           # Main binary (`filide-fluctus-cursor`), runtime loop, tray, settings persistence
assets/
├── fonts/                # `FilideFontSC-Regular.ttf`, `FilideFontSC-SemiBold.ttf`
├── packs/                # Built-in `filide-cursor.ffcpack`, `fluctus-motion.ffmpack`, `fluctus-extra.ffmpack`
└── default-config.json
poc/
├── kwin-effect/          # KWin 6.8.4 effect plugin (thin display layer: hides cursor, forwards input, draws frames)
├── linux-tray/           # KF6 `KStatusNotifierItem` tray (open settings, toggle effect, autostart, quit)
└── linux-integration/    # User-level `install.sh` and root `install-system.sh`
packaging/arch/           # Arch Linux `PKGBUILD` (builds app, engine, KWin plugin, tray from this checkout)
```

## Build & Verification Commands

Run shared tests and checks from the repository root on Windows, macOS or Linux. Native desktop runtime validation requires its actual OS.

```bash
# Formatting & lints
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings

# Enable the bundled pre-commit rustfmt check (once per clone)
git config core.hooksPath .githooks

# Tests
cargo test -p cursor-gui
cargo test --workspace

# Release build
cargo build --release
```

KDE Plasma 6 Wayland route (Arch Linux; install `base-devel rust pkgconf kwin qt6-base qt6-declarative kstatusnotifieritem wayland libxkbcommon mesa libx11 libxi libxcursor libxrandr libxinerama` first):

```bash
# Side-car engine + KWin effect plugin + KDE tray
cargo build --release --locked -p cursor-kwin-engine
poc/kwin-effect/build.sh        # manual moc + g++ build -> poc/kwin-effect/build/fluctuscursor.so
poc/linux-tray/build.sh         # -> poc/linux-tray/build/fluctus-cursor-tray

# Desktop integration (user level), system pieces need root (or use ./scripts/package-arch.sh / packaging/arch/PKGBUILD)
poc/linux-integration/install.sh
sudo poc/linux-integration/install-system.sh

# One-command Arch Linux .pkg.tar.zst build & verification (also run by .github/workflows/release.yml)
./scripts/package-arch.sh
```

## Coding Conventions & Lints

- **Formatting (`rustfmt.toml`)**: `edition = "2021"`, `max_width = 100`, `use_small_heuristics = "Default"`, `newline_style = "Unix"`.
- **Workspace lints (`Cargo.toml`)**:
  - `unsafe_op_in_unsafe_fn = "deny"`
  - `missing_debug_implementations = "warn"`
  - `clippy::all = "warn"`, `clippy::unwrap_used = "warn"`, `clippy::expect_used = "warn"`
- **Dependencies (`deny.toml`)**: No wildcard versions, no unknown registries/git sources, and stick to the allowed licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `MPL-2.0`, `Unicode-3.0`, `Zlib`).
- **Networking**: Keep the binary lean. Shared code uses injected `PlatformServices::http_get_bytes`. Windows implements it through `cursor_platform_win::http` with WinINet, HTTPS-only, `INTERNET_OPEN_TYPE_PRECONFIG` and explicit timeouts. Other backends must report unsupported operations honestly. Avoid heavy HTTP/TLS dependencies.
- **Keep `cursor-gui` modular**: Put new settings pages under `crates/cursor-gui/src/pages/`, reusable UI components in `widgets.rs`, and pack/config file helpers in `pack_io.rs` instead of growing `lib.rs`.

## GUI & Security Gotchas

- **Theme tokens**: Prefer `Md3Tokens` from `md3_theme.rs` over hardcoded RGB colors so light/dark and seed-color theming stay consistent.
- **`egui` `ScrollArea` layout**: Never pass `f32::INFINITY` as `min_size` inside a `ScrollArea` (it triggers a `NaN` panic in `egui-0.31.1/src/layout.rs:636`). Use a finite computed width. Keep `about_page_renders_without_panic` passing as a headless regression check.
- **Frameless window corners (`shell.rs`)**: The shell background is a rounded `LayerId::background()` fill; the content card uses `CornerRadius { nw: 18, ne: 0, sw: 0, se: corner_radius }`. Keep the card's bottom `inner_margin` at `corner_radius` so `ScrollArea` content cannot square-clip over the rounded bottom-right corner.
- **KWin effect ABI**: `poc/kwin-effect` compiles against exact KWin headers (`6.8.4`) and must be rebuilt after KWin upgrades; a running `kwin_wayland` keeps the already-loaded `.so` mapped, so a rebuilt plugin only takes effect after KWin restarts / relogin. `metadata.json` must not contain `KPlugin.Id` (plugin id comes from the `.so` filename).
- **Diagnostics & Issue templates**: Never include local absolute paths, usernames, or secrets in copied diagnostics text or pre-filled GitHub Issue URLs. Keep URL query lengths bounded (`MAX_ISSUE_URL_LEN = 6000`).
- **Community packs**: Validate downloaded pack JSON before installing, guard against path traversal, write to a temp file and atomically rename, and preserve built-in pack names/metadata conventions documented in `docs/`.

## Git & Release Workflow

- Use Conventional Commits (e.g., `feat(gui): ...`, `fix(win): ...`, `refactor(gui): ...`, `docs: ...`, `ci(release): ...`).
- Keep one cohesive commit per feature/task; do not stage stray files such as `scripts/__pycache__/`.
- Releases are driven by `.github/workflows/release.yml` on version tags (`vX.Y.Z`), which builds the Windows binary, appends contributors between tags, and uploads the built-in packs from `assets/packs/`. Update `Cargo.toml`, `Cargo.lock`, and `CHANGELOG.md` together when bumping versions.
