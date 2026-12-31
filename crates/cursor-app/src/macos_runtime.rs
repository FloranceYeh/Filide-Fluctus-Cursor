use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cursor_core::{Config, MotionRegistry};
use cursor_platform::{CursorFrame, CursorInput, CursorPresenter};
use cursor_platform_macos::{
    cursor_hide::SystemCursorHider, cursor_shape::macos_cursor_mappings_path, MacCursorInput,
    MacCursorPresenter,
};
use cursor_render::{CursorRenderer, RigVectorRenderer, SceneAnimator};

const CURSOR_EDGE: u32 = 128;
const MACOS_SURFACE_TIERS_LOGICAL: [u32; 4] = [128, 192, 256, 384];
const MACOS_MAX_PHYSICAL_EDGE: u32 = 768;
const CMD_HIDE: u8 = b'H';
const CMD_SHOW: u8 = b'S';
const CMD_REASSERT: u8 = b'R';
const CMD_QUIT: u8 = b'Q';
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
            // SAFETY: Restore the previous handler after cursor restoration.
            unsafe {
                libc::sigaction(signal, &old, std::ptr::null_mut());
            }
        }
    }
}

/// Headless helper process that isolates `SetsCursorInBackground` +
/// `CGDisplayHideCursor` on its own `CGSConnectionID` so any WindowServer 5s
/// timeout cannot stall the overlay renderer. Restores the cursor on EOF/signal.
pub fn run_hide_helper() -> Result<()> {
    let _signals = Signals::install()?;
    let mut hider = SystemCursorHider::new();
    let mut stdin = std::io::stdin().lock();
    let mut buf = [0u8; 1];
    while !STOP.load(std::sync::atomic::Ordering::Relaxed) {
        match stdin.read(&mut buf) {
            Ok(0) => break,
            Ok(_) => match buf[0] {
                CMD_HIDE => {
                    if let Err(err) = hider.set_hidden(true) {
                        eprintln!("[macos-hide-helper] hide failed: {err}");
                    }
                }
                CMD_SHOW => {
                    if let Err(err) = hider.set_hidden(false) {
                        eprintln!("[macos-hide-helper] show failed: {err}");
                    }
                }
                CMD_REASSERT => {
                    if let Err(err) = hider.reassert_hidden() {
                        eprintln!("[macos-hide-helper] reassert failed: {err}");
                    }
                }
                CMD_QUIT => break,
                _ => {}
            },
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let _ = hider.set_hidden(false);
    Ok(())
}

struct HideHelperClient {
    child: Child,
    stdin: Option<ChildStdin>,
    hidden: bool,
    last_reassert: Instant,
}

impl HideHelperClient {
    fn spawn() -> Result<Self> {
        let exe = std::env::current_exe().context("resolve current executable path")?;
        let mut child = Command::new(exe)
            .arg("--macos-hide-helper")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .context("spawn macOS hide helper")?;
        let stdin = child.stdin.take();
        Ok(Self {
            child,
            stdin,
            hidden: false,
            last_reassert: Instant::now(),
        })
    }

    fn is_hidden(&self) -> bool {
        self.hidden
    }

    fn send(&mut self, cmd: u8) -> Result<()> {
        if let Some(stdin) = self.stdin.as_mut() {
            stdin.write_all(&[cmd]).context("write to hide helper")?;
            stdin.flush().context("flush hide helper pipe")?;
        }
        Ok(())
    }

    fn set_hidden(&mut self, hide: bool) -> Result<()> {
        if self.hidden == hide {
            return Ok(());
        }
        self.send(if hide { CMD_HIDE } else { CMD_SHOW })?;
        self.hidden = hide;
        Ok(())
    }

    fn reassert_hidden(&mut self) -> Result<()> {
        if self.hidden && self.last_reassert.elapsed() >= Duration::from_millis(200) {
            self.send(CMD_REASSERT)?;
            self.last_reassert = Instant::now();
        }
        Ok(())
    }
}

impl Drop for HideHelperClient {
    fn drop(&mut self) {
        let _ = self.send(CMD_QUIT);
        // Closing stdin sends EOF immediately so the helper restores even if
        // the parent exits abruptly.
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_millis(500);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) | Err(_) => return,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(None) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return;
                }
            }
        }
    }
}

/// The explicit runtime defaults to a bounded one-minute local trial.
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

#[derive(Default)]
struct Stage {
    calls: u64,
    slow: u64,
    max: Duration,
}

impl Stage {
    fn measure<T>(&mut self, name: &str, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = work();
        self.record(name, start.elapsed());
        result
    }

    fn record(&mut self, name: &str, elapsed: Duration) {
        self.calls += 1;
        self.max = self.max.max(elapsed);
        if elapsed > Duration::from_millis(20) {
            self.slow += 1;
            eprintln!(
                "[macos-prototype] slow stage={name} elapsed_ms={:.3}",
                elapsed.as_secs_f64() * 1000.0
            );
        }
    }
}

#[derive(Default)]
struct Timings(std::collections::BTreeMap<&'static str, Stage>);

impl Timings {
    fn measure<T>(&mut self, name: &'static str, work: impl FnOnce() -> T) -> T {
        self.0.entry(name).or_default().measure(name, work)
    }

    fn set_hidden(&mut self, hider: &mut HideHelperClient, hide: bool) -> Result<()> {
        if hider.is_hidden() != hide {
            self.measure(if hide { "hide" } else { "show" }, || {
                hider.set_hidden(hide)
            })?;
        }
        Ok(())
    }
}

impl Drop for Timings {
    fn drop(&mut self) {
        for (name, stage) in &self.0 {
            eprintln!(
                "[macos-prototype] timing stage={name} calls={} slow={} max_ms={:.3}",
                stage.calls,
                stage.slow,
                stage.max.as_secs_f64() * 1000.0
            );
        }
    }
}

fn load_packs(config: &Config) -> (MotionRegistry, Vec<cursor_core::CursorPack>) {
    let motion_paths = config.active_motion_pack_paths();
    let (motion_registry, warnings) = MotionRegistry::with_pack_paths(&motion_paths);
    let loaded_motion = motion_paths.len() - warnings.len();
    for warning in warnings {
        eprintln!("[macos-prototype] ignored motion pack: {warning}");
    }

    let mut packs = Vec::new();
    for path in config.active_cursor_pack_paths() {
        match cursor_core::CursorPack::from_file(&path) {
            Ok(pack) => packs.push(pack),
            Err(error) => eprintln!("[macos-prototype] ignored cursor pack {path}: {error}"),
        }
    }
    eprintln!(
        "[macos-prototype] external_cursor_packs={} external_motion_packs={loaded_motion}",
        packs.len()
    );
    (motion_registry, packs)
}

fn make_renderer(
    config: &Config,
    packs: &[cursor_core::CursorPack],
    scale: f64,
    logical_edge: u32,
) -> Result<RigVectorRenderer> {
    let edge =
        ((logical_edge as f64 * scale).round() as u32).clamp(2, MACOS_MAX_PHYSICAL_EDGE) & !1;
    let mut renderer = RigVectorRenderer::new(edge, edge, config.theme)?;
    renderer.set_seed_color(config.cursor_seed_color);
    renderer.set_supersample_2x(config.supersample_2x);
    renderer.set_packs(packs.to_vec());
    renderer.set_attachment_packs(cursor_core::load_raw_attachment_packs(
        &config.enabled_attachment_packs,
    ));
    renderer.set_base_scale(config.cursor_size_scale);
    renderer.set_output_scale(
        cursor_core::CoordinateScale::new(scale as f32)
            .ok_or_else(|| anyhow::anyhow!("invalid backing scale {scale}"))?,
    );
    eprintln!("[macos-prototype] backing_scale={scale}");
    Ok(renderer)
}

fn frame_interval(config: &Config) -> Duration {
    Duration::from_secs_f64(1.0 / (config.max_fps as f64).clamp(30.0, 240.0))
}

/// A bounded standalone trial or a menu-owned session (no timeout).
pub fn run(config_path: std::path::PathBuf, run_seconds: Option<u64>) -> Result<()> {
    let _signals = Signals::install()?;
    let managed = run_seconds.is_none();
    let mut watcher = crate::settings::ConfigWatcher::new(config_path.clone());
    let mut config: Config = if managed {
        // Never fall back to defaults that could hide the native cursor.
        serde_json::from_slice(&std::fs::read(&config_path)?)?
    } else {
        crate::settings::load_or_default(&config_path)?
    };
    let (mut motion_registry, mut packs) = load_packs(&config);
    let mut presenter = MacCursorPresenter::new(CURSOR_EDGE, CURSOR_EDGE, !managed)?;
    let mappings_path = macos_cursor_mappings_path(&config_path);
    let mut input = MacCursorInput::with_mappings_path(Some(mappings_path))?;
    let mut timings = Timings::default();
    let mut hider = if config.hide_native_cursor {
        Some(HideHelperClient::spawn()?)
    } else {
        None
    };
    eprintln!(
        "[macos-prototype] shape=CGSGetGlobalCursorData hide_helper={}",
        hider.is_some()
    );
    if let Some(seconds) = run_seconds {
        eprintln!("[macos-prototype] running for {seconds}s. Press Control-C or click FFC in the menu bar to stop and restore. Global scroll monitor={}", presenter.scroll_available());
    }
    let mut frame_time = frame_interval(&config);
    let initial = input.sample_cursor(0.0)?;
    let mut scale =
        presenter.backing_scale_at((initial.position.x as f64, initial.position.y as f64));
    let mut sizer = cursor_render::AdaptiveSurfaceSizer::new(MACOS_SURFACE_TIERS_LOGICAL, 1.5);
    let mut renderer = make_renderer(&config, &packs, scale, sizer.current_logical_edge())?;
    let mut frames = 0u64;
    let mut yielded = 0u64;
    let mut role = None;
    let mut roles = std::collections::BTreeSet::new();
    let mut button_samples = 0u64;
    let mut scroll_total = 0i64;

    let mut scene = SceneAnimator::new(&config, &motion_registry);
    let mut motion_coordinates = cursor_core::MotionCoordinates::default();
    let mut signal_poller = cursor_platform::LazySignalPoller::new(
        cursor_platform_macos::signals::MacosSystemSignalSource::new(),
    );
    // Account for first-time AppKit event dispatch separately from animation.
    timings.measure("startup_pump", || presenter.pump_events());
    let start = Instant::now();
    let mut previous = start;
    const CHECK_INTERVAL: Duration = Duration::from_millis(250);
    let mut next_check = start + CHECK_INTERVAL;
    if managed {
        crate::macos_session::ready()?;
    }
    loop {
        timings.measure("pump_events", || presenter.pump_events());
        if STOP.load(std::sync::atomic::Ordering::Relaxed) || presenter.stop_requested() {
            break;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(previous);
        if elapsed < frame_time {
            std::thread::sleep(frame_time - elapsed);
            continue;
        }
        let timestamp = now.duration_since(start).as_secs_f64();
        if run_seconds.is_some_and(|seconds| timestamp >= seconds as f64)
            || (managed && crate::macos_session::control_pending()?)
        {
            break;
        }
        if managed && now >= next_check {
            next_check = now + CHECK_INTERVAL;
            if let Some(next) = watcher.poll_reload() {
                if !next.hide_native_cursor {
                    if let Some(helper) = hider.as_mut() {
                        timings.set_hidden(helper, false)?;
                    }
                } else if hider.is_none() {
                    hider = Some(HideHelperClient::spawn()?);
                }
                // A re-import can replace a pack without changing its path.
                (motion_registry, packs) = timings.measure("reload", || load_packs(&next));
                scene.configure(&next, &motion_registry);
                renderer.set_packs(packs.clone());
                renderer.set_attachment_packs(cursor_core::load_raw_attachment_packs(
                    &next.enabled_attachment_packs,
                ));
                renderer.set_theme(next.theme);
                renderer.set_seed_color(next.cursor_seed_color);
                renderer.set_supersample_2x(next.supersample_2x);
                renderer.set_base_scale(next.cursor_size_scale);
                frame_time = frame_interval(&next);
                eprintln!(
                    "[macos-runtime] reloaded max_fps={} hide_native_cursor={}",
                    next.max_fps, next.hide_native_cursor
                );
                config = next;
            }
        }
        let mut sample = timings.measure("sample", || input.sample_cursor(timestamp))?;
        sample.wheel_delta = presenter.take_scroll();
        scroll_total += sample.wheel_delta as i64;
        button_samples +=
            u64::from(sample.buttons.left || sample.buttons.middle || sample.buttons.right);
        let motion = motion_coordinates.normalize(&sample, cursor_core::CoordinateScale::ONE);
        let changed = role != Some(sample.kind);
        if changed {
            eprintln!("[macos-prototype] role={:?}", sample.kind);
            role = Some(sample.kind);
            roles.insert(format!("{:?}", sample.kind));
        }
        if sample.kind == cursor_core::CursorKind::UnknownCustom {
            yielded += 1;
            if changed {
                if let Some(helper) = hider.as_mut() {
                    timings.set_hidden(helper, false)?;
                }
                timings.measure("overlay_hide", || presenter.set_visible(false));
            }
            previous = now;
            continue;
        }
        if config.hide_native_cursor {
            if let Some(helper) = hider.as_mut() {
                helper.reassert_hidden()?;
            }
        }
        let next_scale = timings.measure("scale", || {
            presenter.backing_scale_at((sample.position.x as f64, sample.position.y as f64))
        });
        if next_scale != scale {
            scale = next_scale;
            renderer = timings.measure("rebuild", || {
                make_renderer(&config, &packs, scale, sizer.current_logical_edge())
            })?;
        }
        let late_latch = timings.measure("render", || {
            renderer.sync_active_attachments(&config, motion.kind, None);
            let sig_interest = renderer.required_attachment_signals();
            let (sig_snapshot, _sig_changed) =
                signal_poller.poll_if_needed(sig_interest, now);
            let mut frame = scene.step(
                &motion,
                elapsed.as_secs_f32(),
                &config,
                &motion_registry,
                &renderer,
            );
            frame.transform.signals = (!sig_interest.is_empty()).then_some(sig_snapshot);
            let logical_edge = sizer.update_for_frame(
                timestamp,
                &frame.transform,
                48.0 * config.cursor_size_scale.max(0.5),
            );
            let physical_edge = ((logical_edge as f64 * scale).round() as u32)
                .clamp(2, MACOS_MAX_PHYSICAL_EDGE)
                & !1;
            let effective_logical = (physical_edge as f64 / scale).round().max(2.0) as u32;
            // Avoid 4x SSAA memory/CPU blow-up on Retina when the canvas expands past 512px.
            let allow_ssaa = config.supersample_2x && !(scale >= 1.5 && physical_edge > 512);
            renderer.set_supersample_2x(allow_ssaa);
            if renderer.resize(physical_edge, physical_edge)? {
                presenter.resize(effective_logical, effective_logical);
            }
            renderer
                .render_frame(frame.kind, &frame.transform)
                .map(|_| !frame.transform.needs_sampled_anchor())
        })?;
        let (width, height) = renderer.frame_size();
        timings.measure("present", || {
            presenter.present_cursor(CursorFrame {
                width,
                height,
                pixels: renderer.frame_pixels(),
                position: (sample.position.x as f64, sample.position.y as f64),
                late_latch,
            })
        })?;
        // Acquire the hide count only after the replacement frame was uploaded.
        if let Some(helper) = hider.as_mut() {
            timings.set_hidden(helper, config.hide_native_cursor)?;
        }
        if frames == 0 {
            eprintln!(
                "[macos-prototype] first frame presented, hide_count_held={}",
                hider.as_ref().is_some_and(HideHelperClient::is_hidden)
            );
        }
        frames += 1;
        previous = now;
    }
    if let Some(helper) = hider.as_mut() {
        timings.set_hidden(helper, false)?;
    }
    timings.measure("overlay_hide", || presenter.set_visible(false));
    drop(hider);
    drop(timings);
    eprintln!("[macos-prototype] stopped. Balanced hide count. frames={frames} native_yield_samples={yielded} button_samples={button_samples} scroll_total={scroll_total} roles={roles:?}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_stage_threshold_is_strict_and_max_is_retained() {
        let mut stage = Stage::default();
        for ms in [20, 1001, 21, 1] {
            stage.record("sample", Duration::from_millis(ms));
        }
        assert_eq!((stage.calls, stage.slow), (4, 2));
        assert_eq!(stage.max, Duration::from_millis(1001));
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn prototype_duration_is_bounded_and_validated() -> Result<()> {
        assert_eq!(parse_seconds(&args(&[]))?, 60);
        assert_eq!(parse_seconds(&args(&["--seconds", "5"]))?, 5);
        for values in [
            &["--seconds"][..],
            &["--seconds", "0"],
            &["--seconds", "-1"],
            &["--seconds", "oops"],
        ] {
            assert!(parse_seconds(&args(values)).is_err());
        }
        Ok(())
    }
}
