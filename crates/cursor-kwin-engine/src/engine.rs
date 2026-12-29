//! KWin effect side-car engine: consumes pointer events over a Unix socket and
//! publishes rendered cursor frames into shared memory.
//!
//! The KWin effect owns the socket and shared frame file, spawns this process
//! and draws whatever frame is published.

use std::io::Read;
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use cursor_core::{
    ButtonMask, Config, CoordinateScale, CursorKind, CursorPack, CursorSnapshot, FramePacer,
    MotionCoordinates, MotionRegistry, PaceMode, PresentationGate,
};
use cursor_render::{CursorRenderer, RigVectorRenderer, SceneAnimator};
use glam::Vec2;

use crate::protocol::{
    decode_messages, encode_notification, InputMessage, MSG_FRAME_READY, MSG_YIELD,
};
use crate::shm::SharedFrames;

pub mod hyprland;

const CURSOR_EDGE: u32 = 128;
const EMBEDDED_DEFAULT_CONFIG: &str = include_str!("../../../assets/default-config.json");

#[derive(Debug)]
pub struct EngineArgs {
    pub socket: PathBuf,
    pub shm: PathBuf,
    pub config: Option<PathBuf>,
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<EngineArgs> {
    let mut socket = None;
    let mut shm = None;
    let mut config = None;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--socket" => {
                socket = Some(PathBuf::from(
                    iter.next().context("--socket requires a path")?,
                ))
            }
            "--shm" => shm = Some(PathBuf::from(iter.next().context("--shm requires a path")?)),
            "--config" => {
                config = Some(PathBuf::from(
                    iter.next().context("--config requires a path")?,
                ))
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    Ok(EngineArgs {
        socket: socket.context("missing --socket")?,
        shm: shm.context("missing --shm")?,
        config,
    })
}

struct ConfigWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
}

impl ConfigWatcher {
    fn new(path: PathBuf) -> Self {
        let last_modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self {
            path,
            last_modified,
        }
    }

    fn poll_reload(&mut self) -> Option<Config> {
        let modified = std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()?;
        if Some(modified) == self.last_modified {
            return None;
        }
        let raw = std::fs::read_to_string(&self.path).ok()?;
        let config = serde_json::from_str::<Config>(&raw).ok()?;
        self.last_modified = Some(modified);
        Some(config)
    }
}

fn resolve_config_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(|| {
        cursor_platform::AppPaths::discover()
            .config_file()
            .to_path_buf()
    })
}

fn load_config(path: &Path) -> Result<Config> {
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(config) = serde_json::from_str::<Config>(&raw) {
            return Ok(config);
        }
        eprintln!(
            "[fluctuscursor-engine] invalid configuration {}, using embedded defaults",
            path.display()
        );
    }
    serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)
        .context("embedded default configuration is invalid")
}

fn load_packs(config: &Config) -> (MotionRegistry, Vec<CursorPack>) {
    let motion_paths = config.active_motion_pack_paths();
    let (motion_registry, warnings) = MotionRegistry::with_pack_paths(&motion_paths);
    for warning in warnings {
        eprintln!("[fluctuscursor-engine] ignored motion pack: {warning}");
    }
    let mut packs = Vec::new();
    for path in config.active_cursor_pack_paths() {
        match cursor_core::CursorPack::from_file(&path) {
            Ok(pack) => packs.push(pack),
            Err(error) => eprintln!("[fluctuscursor-engine] ignored cursor pack {path}: {error}"),
        }
    }
    (motion_registry, packs)
}

fn make_renderer(config: &Config, packs: &[CursorPack], scale: f32) -> Result<RigVectorRenderer> {
    let edge = (CURSOR_EDGE as f32 * scale)
        .round()
        .clamp(1.0, crate::protocol::MAX_EDGE as f32) as u32;
    let mut renderer = RigVectorRenderer::new(edge, edge, config.theme)?;
    renderer.set_seed_color(config.cursor_seed_color);
    renderer.set_supersample_2x(config.supersample_2x);
    renderer.set_packs(packs.to_vec());
    renderer.set_base_scale(config.cursor_size_scale);
    renderer.set_output_scale(
        CoordinateScale::new(scale).context("invalid output scale in scale message")?,
    );
    Ok(renderer)
}

struct InputState {
    pointer: Vec2,
    buttons: u32,
    wheel: i32,
    kind: CursorKind,
    scale: f32,
    suspended: bool,
    last_sample_pos: Option<Vec2>,
    last_sample_time: Option<f64>,
}

impl InputState {
    fn new() -> Self {
        Self {
            pointer: Vec2::ZERO,
            buttons: 0,
            wheel: 0,
            kind: CursorKind::Normal,
            scale: 1.0,
            suspended: false,
            last_sample_pos: None,
            last_sample_time: None,
        }
    }

    /// Applies one message; returns the new output scale when it changed.
    fn apply(&mut self, message: InputMessage) -> Option<f32> {
        match message {
            InputMessage::Motion { buttons, x, y } => {
                self.buttons = buttons;
                self.pointer = Vec2::new(x, y);
            }
            InputMessage::Button {
                button,
                pressed,
                x,
                y,
            } => {
                let bit = match button {
                    0 => 1u32,
                    1 => 2,
                    2 => 4,
                    _ => 0,
                };
                if bit != 0 {
                    if pressed {
                        self.buttons |= bit;
                    } else {
                        self.buttons &= !bit;
                    }
                }
                self.pointer = Vec2::new(x, y);
            }
            InputMessage::Axis { v120, x, y } => {
                self.wheel = self.wheel.saturating_add(v120);
                self.pointer = Vec2::new(x, y);
            }
            InputMessage::Kind(name) => {
                self.kind = if name.trim().is_empty() {
                    CursorKind::UnknownCustom
                } else {
                    cursor_platform_linux::cursor_map::cursor_kind_from_x11_name(&name)
                };
            }
            InputMessage::Suspend => self.suspended = true,
            InputMessage::Resume => self.suspended = false,
            InputMessage::Scale(scale) => {
                if scale.is_finite() && scale > 0.1 && (scale - self.scale).abs() > 1e-3 {
                    self.scale = scale;
                    return Some(scale);
                }
            }
        }
        None
    }

    /// Builds the next raw input snapshot, draining the accumulated wheel delta.
    fn snapshot(&mut self, now_sec: f64) -> CursorSnapshot {
        let velocity = match (self.last_sample_pos, self.last_sample_time) {
            (Some(previous), Some(previous_time)) if now_sec > previous_time + 1e-6 => {
                (self.pointer - previous) / (now_sec - previous_time) as f32
            }
            _ => Vec2::ZERO,
        };
        self.last_sample_pos = Some(self.pointer);
        self.last_sample_time = Some(now_sec);
        let wheel_delta = self.wheel;
        self.wheel = 0;
        CursorSnapshot {
            position: self.pointer,
            velocity,
            kind: self.kind,
            buttons: ButtonMask {
                left: self.buttons & 1 != 0,
                right: self.buttons & 2 != 0,
                middle: self.buttons & 4 != 0,
            },
            wheel_delta,
            visible: true,
            timestamp_sec: now_sec,
        }
    }
}

fn wait_readable(stream: &UnixStream, timeout_ms: i32) -> bool {
    let mut poll_fd = libc::pollfd {
        fd: stream.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: polling a single valid pollfd structure on the stack.
        let result = unsafe { libc::poll(&mut poll_fd, 1, timeout_ms) };
        if result < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return false;
        }
        return result > 0;
    }
}

/// Reads all pending bytes; returns `false` when the effect closed the socket.
fn drain_socket(stream: &mut UnixStream, buffer: &mut Vec<u8>) -> Result<bool> {
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(false),
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::UnexpectedEof
                        | std::io::ErrorKind::NotConnected
                ) =>
            {
                return Ok(false);
            }
            Err(error) => return Err(error.into()),
        }
    }
}

fn send_notification(stream: &mut UnixStream, kind: u32) {
    let message = encode_notification(kind);
    if let Err(error) = stream.write_all(&message) {
        if !matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock
                | std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::Interrupted
        ) {
            eprintln!("[fluctuscursor-engine] notification send failed: {error}");
        }
    }
}

pub fn run(args: EngineArgs) -> Result<()> {
    let mut stream = UnixStream::connect(&args.socket)
        .with_context(|| format!("connect to effect socket {}", args.socket.display()))?;
    stream.set_nonblocking(true)?;
    let mut frames = SharedFrames::open(&args.shm)
        .with_context(|| format!("open shared frame area {}", args.shm.display()))?;

    let config_path = resolve_config_path(args.config);
    let mut config = load_config(&config_path)?;
    let mut watcher = ConfigWatcher::new(config_path);
    let (mut registry, mut packs) = load_packs(&config);

    let mut input = InputState::new();
    let mut renderer = make_renderer(&config, &packs, input.scale)?;
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut coordinates = MotionCoordinates::default();
    let mut pacer = FramePacer::new(config.idle_sleep_after_ms);
    let mut gate = PresentationGate::default();

    let start = Instant::now();
    let mut last_step = start;
    let mut next_config_check = start + Duration::from_millis(500);
    let mut yield_announced = false;
    let mut wait_ms = 8i32;
    let mut buffer = Vec::new();

    eprintln!(
        "[fluctuscursor-engine] connected socket={} shm={}",
        args.socket.display(),
        args.shm.display()
    );

    loop {
        if wait_readable(&stream, wait_ms) && !drain_socket(&mut stream, &mut buffer)? {
            eprintln!("[fluctuscursor-engine] effect closed the socket; exiting");
            break;
        }

        let mut resumed = false;
        let mut scale_changed = None;
        for message in decode_messages(&mut buffer) {
            if matches!(message, InputMessage::Resume) {
                resumed = true;
            }
            if let Some(scale) = input.apply(message) {
                scale_changed = Some(scale);
            }
        }
        if resumed {
            coordinates.reset_input_history();
            scene.reset_pointer();
        }
        if let Some(scale) = scale_changed {
            renderer = make_renderer(&config, &packs, scale)?;
        }

        let now = Instant::now();
        if now >= next_config_check {
            next_config_check = now + Duration::from_millis(500);
            if let Some(next) = watcher.poll_reload() {
                (registry, packs) = load_packs(&next);
                scene.configure(&next, &registry);
                renderer = make_renderer(&next, &packs, input.scale)?;
                pacer = FramePacer::new(next.idle_sleep_after_ms);
                config = next;
                eprintln!("[fluctuscursor-engine] configuration reloaded");
            }
        }

        let should_yield = input.suspended
            || input.kind == CursorKind::UnknownCustom
            || !config.hide_native_cursor;
        if should_yield {
            if !yield_announced {
                frames.mark_blank();
                send_notification(&mut stream, MSG_YIELD);
                yield_announced = true;
            }
            wait_ms = 30;
            continue;
        }
        yield_announced = false;

        let now_sec = now.duration_since(start).as_secs_f64();
        let dt = now
            .duration_since(last_step)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        last_step = now;

        let native = input.snapshot(now_sec);
        let logical = coordinates.normalize(&native, CoordinateScale::ONE);
        let frame = scene.step(&logical, dt, &config, &registry, &renderer);
        let pace = pacer.update(now_sec, frame.active, false);
        let period = config.active_frame_period(60.0);
        let update_period = config.active_update_period(60.0);

        if gate.present(
            now_sec,
            period,
            update_period,
            pace == PaceMode::Active,
            true,
        ) {
            renderer.render_frame(frame.kind, &frame.transform)?;
            let (width, height) = renderer.frame_size();
            frames.publish(renderer.frame_pixels(), width, height)?;
            send_notification(&mut stream, MSG_FRAME_READY);
        }

        wait_ms = if pace == PaceMode::Active {
            (update_period.as_millis() as i32).clamp(1, 8)
        } else {
            30
        };
    }

    Ok(())
}
