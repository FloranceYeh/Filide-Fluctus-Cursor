//! Hyprland IPC provides logical positions; layer-shell owns only the visual overlay.
use super::*;
use anyhow::ensure;
use std::sync::atomic::{AtomicBool, Ordering};

mod overlay;

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

struct Hyprland {
    socket: PathBuf,
    restore: Option<&'static str>,
}

impl Hyprland {
    fn connect() -> Result<Self> {
        let instance = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").context("not in Hyprland")?;
        let dir = PathBuf::from(std::env::var("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(instance);
        Ok(Self {
            socket: dir.join(".socket.sock"),
            restore: None,
        })
    }

    fn request(&self, command: &str) -> Result<String> {
        let mut stream = UnixStream::connect(&self.socket).context("connect to Hyprland IPC")?;
        stream.set_read_timeout(Some(Duration::from_secs(1)))?;
        stream.write_all(command.as_bytes())?;
        let mut reply = String::new();
        stream.take(4096).read_to_string(&mut reply)?;
        Ok(reply)
    }

    fn position(&self) -> Result<(i32, i32)> {
        let reply = self.request("/cursorpos")?;
        let (x, y) = reply
            .split_once(',')
            .context("invalid cursorpos response")?;
        Ok((x.trim().parse()?, y.trim().parse()?))
    }

    fn hide(&mut self) -> Result<()> {
        let option: serde_json::Value =
            serde_json::from_str(&self.request("j/getoption cursor:invisible")?)?;
        if option["bool"]
            .as_bool()
            .context("missing cursor:invisible option")?
        {
            return Ok(());
        }
        for (hide, show) in [
            (
                "/eval hl.config({cursor={invisible=true}})",
                "/eval hl.config({cursor={invisible=false}})",
            ),
            (
                "/keyword cursor:invisible true",
                "/keyword cursor:invisible false",
            ),
        ] {
            self.restore = Some(show);
            if self.request(hide)?.trim() == "ok" {
                return Ok(());
            }
            self.restore = None;
        }
        anyhow::bail!("Hyprland could not hide the native cursor; try --overlay-only")
    }
}

impl Drop for Hyprland {
    fn drop(&mut self) {
        if let Some(command) = self.restore {
            if !matches!(self.request(command), Ok(reply) if reply.trim() == "ok") {
                eprintln!("Could not restore native cursor; run hyprctl reload");
            }
        }
    }
}

pub fn run() -> Result<()> {
    let overlay_only = match std::env::args().skip(2).collect::<Vec<_>>().as_slice() {
        [] => false,
        [flag] if flag == "--overlay-only" => true,
        _ => anyhow::bail!("usage: fluctuscursor-kwin-engine --hyprland [--overlay-only]"),
    };
    // SAFETY: the handler only sets a lock-free atomic, leaving IPC cleanup to Drop.
    unsafe {
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            ensure!(
                libc::signal(signal, stop as *const () as libc::sighandler_t) != libc::SIG_ERR,
                "signal setup failed"
            );
        }
    }
    // Declare the lock first so it outlives the cursor restoration guard.
    let lock;
    let mut hypr = Hyprland::connect()?;
    lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(hypr.socket.with_file_name("fluctus-cursor.lock"))?;
    // SAFETY: lock owns this fd for the lifetime of the session.
    ensure!(
        unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "another Fluctus overlay is running"
    );
    let mut display = overlay::Display::connect()?;
    let path = resolve_config_path(None);
    let mut config = load_config(&path)?;
    let mut watcher = ConfigWatcher::new(path);
    let (mut registry, packs) = load_packs(&config);
    let mut renderer = make_renderer(&config, &packs, 1.0)?;
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut input = InputState::new();
    let mut coordinates = MotionCoordinates::default();
    let start = Instant::now();
    let mut last = start;
    let mut check = start;
    let mut next_visibility_check = start;
    let mut previous = None;
    let mut active = true;
    while !STOP.load(Ordering::Relaxed) {
        let pos = hypr.position()?;
        let now = Instant::now();
        if now >= check {
            check = now + Duration::from_millis(500);
            if let Some(next) = watcher.poll_reload() {
                let (motions, packs) = load_packs(&next);
                registry = motions;
                renderer = make_renderer(&next, &packs, 1.0)?;
                scene.configure(&next, &registry);
                config = next;
                active = true;
            }
            ensure!(
                overlay_only || config.hide_native_cursor,
                "native cursor enabled in settings"
            );
        }
        if active || previous != Some(pos) {
            input.pointer = Vec2::new(pos.0 as f32, pos.1 as f32);
            let snapshot = input.snapshot(start.elapsed().as_secs_f64());
            let logical = coordinates.normalize(&snapshot, CoordinateScale::ONE);
            let dt = (now - last).as_secs_f32().clamp(0.001, 0.05);
            let frame = scene.step(&logical, dt, &config, &registry, &renderer);
            active = frame.active;
            last = now;
            previous = Some(pos);
            renderer.render_frame(frame.kind, &frame.transform)?;
            display.draw(pos, renderer.frame_pixels())?;
        } else if now >= next_visibility_check {
            display.sync()?;
        }
        if now >= next_visibility_check {
            // A compositor config reload can reset cursor:invisible.
            if !overlay_only {
                hypr.hide()?;
            }
            next_visibility_check = now + Duration::from_secs(1);
        }
        let period = config
            .active_frame_period(60.0)
            .max(Duration::from_millis(8));
        std::thread::sleep(period.saturating_sub(now.elapsed()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn restores_only_when_hidden_by_us() -> Result<()> {
        let socket = std::env::temp_dir().join(format!("ffc-test-{}.sock", std::process::id()));
        let listener = UnixListener::bind(&socket)?;
        let server = std::thread::spawn(move || -> Result<()> {
            for (command, reply) in [
                ("/cursorpos", "-10, 20"),
                ("j/getoption cursor:invisible", r#"{"bool":true}"#),
                ("j/getoption cursor:invisible", r#"{"bool":false}"#),
                ("/eval hl.config({cursor={invisible=true}})", "ok"),
                ("/eval hl.config({cursor={invisible=false}})", "ok"),
            ] {
                let (mut client, _) = listener.accept()?;
                let mut buf = vec![0; command.len()];
                client.read_exact(&mut buf)?;
                assert_eq!(buf, command.as_bytes());
                client.write_all(reply.as_bytes())?;
            }
            Ok(())
        });
        for hidden in [true, false] {
            let mut ipc = Hyprland {
                socket: socket.clone(),
                restore: None,
            };
            if hidden {
                assert_eq!(ipc.position()?, (-10, 20));
            }
            ipc.hide()?;
            assert_eq!(ipc.restore.is_none(), hidden);
        }
        std::fs::remove_file(socket)?;
        server
            .join()
            .map_err(|_| anyhow::anyhow!("mock IPC failed"))?
    }
}
