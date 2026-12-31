//! Linux X11 dynamic cursor runtime reusing shared `SceneAnimator` and `RigVectorRenderer`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cursor_core::{
    Config, CoordinateScale, CursorKind, FramePacer, MotionCoordinates, MotionRegistry, PaceMode,
    PresentationGate,
};
use cursor_platform::{CursorFrame, CursorInput, CursorPresenter};
use cursor_platform_linux::session::{
    current_session, current_wayland_compositor, LinuxSessionKind,
};
use cursor_platform_linux::wayland;
use cursor_platform_linux::x11::{X11CursorHider, X11CursorInput, X11OverlayPresenter};
use cursor_render::{CursorRenderer, RigVectorRenderer, SceneAnimator};

const CURSOR_EDGE: u32 = 256;
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn request_stop(_: libc::c_int) {
    STOP.store(true, std::sync::atomic::Ordering::Relaxed);
}

struct Signals {
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

impl Signals {
    fn install() -> Result<Self> {
        STOP.store(false, std::sync::atomic::Ordering::Relaxed);
        let mut guard = Self {
            previous: Vec::new(),
        };
        for signal in [libc::SIGINT, libc::SIGTERM] {
            // SAFETY: sigaction is initialized with a signal-safe atomic handler.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = request_stop as *const () as usize;
                libc::sigemptyset(&mut action.sa_mask);
                let mut old = std::mem::zeroed();
                if libc::sigaction(signal, &action, &mut old) != 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                guard.previous.push((signal, old));
            }
        }
        Ok(guard)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        for (signal, old) in self.previous.drain(..) {
            // SAFETY: Restore previous signal disposition on exit.
            unsafe {
                libc::sigaction(signal, &old, std::ptr::null_mut());
            }
        }
    }
}

/// Parses optional `--seconds N` (defaulting to a bounded 60-second local trial).
pub fn parse_seconds(args: &[String]) -> Result<u64> {
    match args.iter().position(|arg| arg == "--seconds") {
        None => Ok(60),
        Some(index) => {
            let value = args
                .get(index + 1)
                .context("--seconds requires a positive integer")?;
            let seconds: u64 = value
                .parse()
                .context("--seconds requires a positive integer")?;
            anyhow::ensure!(seconds > 0, "--seconds must be greater than zero");
            Ok(seconds)
        }
    }
}

fn load_packs(config: &Config) -> (MotionRegistry, Vec<cursor_core::CursorPack>) {
    let motion_paths = config.active_motion_pack_paths();
    let (motion_registry, warnings) = MotionRegistry::with_pack_paths(&motion_paths);
    for warning in warnings {
        eprintln!("[linux-x11] ignored motion pack: {warning}");
    }
    let mut packs = Vec::new();
    for path in config.active_cursor_pack_paths() {
        match cursor_core::CursorPack::from_file(&path) {
            Ok(pack) => packs.push(pack),
            Err(error) => eprintln!("[linux-x11] ignored cursor pack {path}: {error}"),
        }
    }
    (motion_registry, packs)
}

fn make_renderer(
    config: &Config,
    packs: &[cursor_core::CursorPack],
    scale: f32,
) -> Result<RigVectorRenderer> {
    let edge = (CURSOR_EDGE as f32 * scale).round() as u32;
    let mut renderer = RigVectorRenderer::new(edge, edge, config.theme)?;
    renderer.set_seed_color(config.cursor_seed_color);
    renderer.set_supersample_2x(config.supersample_2x);
    renderer.set_packs(packs.to_vec());
    renderer.set_attachment_packs(cursor_core::load_raw_attachment_packs(
        &config.enabled_attachment_packs,
    ));
    renderer.set_base_scale(config.cursor_size_scale);
    renderer.set_output_scale(
        CoordinateScale::new(scale).ok_or_else(|| anyhow::anyhow!("invalid X11 scale {scale}"))?,
    );
    Ok(renderer)
}

/// Runs the X11 overlay runtime (bounded trial when `run_seconds` is `Some`).
pub fn run_x11(config_path: PathBuf, run_seconds: Option<u64>) -> Result<()> {
    match current_session() {
        LinuxSessionKind::Wayland => {
            anyhow::bail!(
                "{}",
                wayland::unsupported_reason(current_wayland_compositor())
            );
        }
        LinuxSessionKind::Unknown => {
            anyhow::bail!(
                "No X11 display detected (DISPLAY unset). Start under X11 to run --linux-x11-prototype, or use --gui for settings and preview."
            );
        }
        LinuxSessionKind::X11 => {}
    }

    let _signals = Signals::install()?;
    let mut watcher = crate::settings::ConfigWatcher::new(config_path.clone());
    let mut config = crate::settings::load_or_default(&config_path)?;
    let (mut motion_registry, mut packs) = load_packs(&config);

    let mut input = X11CursorInput::new()?;
    let scale = input.query_scale();
    let edge = (CURSOR_EDGE as f32 * scale).round() as u32;
    let mut presenter = X11OverlayPresenter::new(edge, edge)?;
    let mut hider = X11CursorHider::new()?;
    let mut renderer = make_renderer(&config, &packs, scale)?;
    let mut scene = SceneAnimator::new(&config, &motion_registry);
    let mut motion_coordinates = MotionCoordinates::default();
    let mut pacer = FramePacer::new(config.idle_sleep_after_ms);
    let mut signal_poller = cursor_platform::LazySignalPoller::new(
        cursor_platform_linux::signals::LinuxSystemSignalSource::new(),
    );
    let mut gate = PresentationGate::default();
    let coord_scale =
        CoordinateScale::new(scale).ok_or_else(|| anyhow::anyhow!("invalid X11 scale {scale}"))?;

    eprintln!(
        "[linux-x11] started scale={scale:.2} scroll_xi2={} hide_native={}",
        input.scroll_available(),
        config.hide_native_cursor
    );
    if let Some(seconds) = run_seconds {
        eprintln!("[linux-x11] running for {seconds}s; press Ctrl-C to stop and restore cursor.");
    }

    let start = Instant::now();
    let mut last = start;
    let mut next_config_check = start + Duration::from_millis(500);
    let mut frames = 0u64;
    let mut yielded = 0u64;

    loop {
        if STOP.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        let now = Instant::now();
        let now_sec = now.duration_since(start).as_secs_f64();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        if run_seconds.is_some_and(|seconds| now_sec >= seconds as f64) {
            break;
        }
        if now >= next_config_check {
            next_config_check = now + Duration::from_millis(500);
            if let Some(next) = watcher.poll_reload() {
                (motion_registry, packs) = load_packs(&next);
                scene.configure(&next, &motion_registry);
                renderer.set_packs(packs.clone());
                renderer.set_attachment_packs(cursor_core::load_raw_attachment_packs(
                    &next.enabled_attachment_packs,
                ));
                renderer.set_theme(next.theme);
                renderer.set_seed_color(next.cursor_seed_color);
                renderer.set_supersample_2x(next.supersample_2x);
                renderer.set_base_scale(next.cursor_size_scale);
                pacer = FramePacer::new(next.idle_sleep_after_ms);
                if !next.hide_native_cursor {
                    hider.set_hidden(false);
                }
                config = next;
            }
        }

        let sample = input.sample_cursor(now_sec)?;
        if sample.kind == CursorKind::UnknownCustom {
            yielded += 1;
            hider.set_hidden(false);
            presenter.set_visible(false);
            std::thread::sleep(Duration::from_millis(8));
            continue;
        }

        let motion = motion_coordinates.normalize(&sample, coord_scale);
        renderer.sync_active_attachments(&config, motion.kind, None);
        let sig_interest = renderer.required_attachment_signals();
        let (sig_snapshot, sig_changed) = signal_poller.poll_if_needed(sig_interest, now);
        let mut frame = scene.step(&motion, dt, &config, &motion_registry, &renderer);
        frame.transform.signals = (!sig_interest.is_empty()).then_some(sig_snapshot);
        let pace = pacer.update(now_sec, frame.active || sig_changed, false);
        let period = config.active_frame_period(60.0);
        let update_period = config.active_update_period(60.0);

        if gate.present(
            now_sec,
            period,
            update_period,
            pace == PaceMode::Active,
            true,
        ) {
            let late_latch = !frame.transform.needs_sampled_anchor();
            renderer.render_frame(frame.kind, &frame.transform)?;
            let (w, h) = renderer.frame_size();
            presenter.present_cursor(CursorFrame {
                width: w,
                height: h,
                pixels: renderer.frame_pixels(),
                position: (sample.position.x as f64, sample.position.y as f64),
                late_latch,
            })?;
            hider.set_hidden(config.hide_native_cursor);
            frames += 1;
        }

        std::thread::sleep(match pace {
            PaceMode::Active => update_period.min(Duration::from_millis(16)),
            PaceMode::Idle => Duration::from_millis(4),
            PaceMode::Paused => Duration::from_millis(16),
        });
    }

    hider.set_hidden(false);
    presenter.set_visible(false);
    eprintln!("[linux-x11] stopped and restored cursor. frames={frames} yielded={yielded}");
    Ok(())
}
