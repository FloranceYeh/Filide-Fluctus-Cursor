#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cursor_kwin_engine::protocol::{
    encode_kind, encode_motion, encode_scale, MSG_FRAME_READY, MSG_YIELD, SHM_HEADER_SIZE,
    SHM_SEQ_OFFSET, SHM_SLOT_SIZE,
};
use cursor_kwin_engine::shm::create_shm_file;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "fluctuscursor-kwin-engine-test-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct EngineProcess {
    child: Child,
}

impl EngineProcess {
    fn spawn(socket: &Path, shm: &Path, config: &Path) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_fluctuscursor-kwin-engine"))
            .arg("--socket")
            .arg(socket)
            .arg("--shm")
            .arg(shm)
            .arg("--config")
            .arg(config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self { child }
    }

    fn wait_exit(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if let Ok(Some(_)) = self.child.try_wait() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_notification(stream: &mut UnixStream, expected: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 256];
    loop {
        while buffer.len() >= 8 {
            let kind = u32::from_le_bytes(buffer[0..4].try_into().unwrap());
            let len = u32::from_le_bytes(buffer[4..8].try_into().unwrap()) as usize;
            if buffer.len() < 8 + len {
                break;
            }
            buffer.drain(..8 + len);
            if kind == expected {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        stream
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        match stream.read(&mut chunk) {
            Ok(0) => return false,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut
                    || error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
}

struct FrameHeader {
    width: u32,
    height: u32,
    state: u32,
    seq: u64,
    has_alpha: bool,
}

fn read_frame_header(shm: &Path) -> FrameHeader {
    let bytes = std::fs::read(shm).unwrap();
    let width = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let height = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
    let state = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
    let seq = u64::from_le_bytes(
        bytes[SHM_SEQ_OFFSET..SHM_SEQ_OFFSET + 8]
            .try_into()
            .unwrap(),
    );
    let slot = (seq as usize) % 3;
    let offset = SHM_HEADER_SIZE + slot * SHM_SLOT_SIZE;
    let frame_bytes = &bytes[offset..offset + (width as usize * height as usize * 4)];
    let has_alpha = frame_bytes.chunks_exact(4).any(|pixel| pixel[3] != 0);
    FrameHeader {
        width,
        height,
        state,
        seq,
        has_alpha,
    }
}

#[test]
fn engine_publishes_frames_and_yields() {
    let dir = TempDir::new("session");
    let socket_path = dir.path.join("effect.sock");
    let shm_path = dir.path.join("frames.shm");
    create_shm_file(&shm_path).unwrap();
    let listener = UnixListener::bind(&socket_path).unwrap();
    let mut engine = EngineProcess::spawn(&socket_path, &shm_path, &dir.path.join("absent.json"));

    let (mut stream, _) = listener.accept().unwrap();

    stream.write_all(&encode_scale(1.25)).unwrap();
    stream.write_all(&encode_kind("default")).unwrap();
    stream.write_all(&encode_motion(0, 640.0, 360.0)).unwrap();

    // The engine renders the default Filide cursor at 128 * 1.25 = 160 px.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let header = read_frame_header(&shm_path);
        if header.width == 160 && header.height == 160 && header.state == 1 && header.seq > 0 {
            assert!(
                header.has_alpha,
                "published frame must contain drawn pixels"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "engine did not publish a 160px frame"
        );
        std::thread::sleep(Duration::from_millis(40));
    }
    assert!(
        read_notification(&mut stream, MSG_FRAME_READY, Duration::from_secs(3)),
        "effect must receive FRAME_READY notifications"
    );

    // An unknown client cursor (empty shape name) makes the engine yield.
    stream.write_all(&encode_kind("")).unwrap();
    assert!(
        read_notification(&mut stream, MSG_YIELD, Duration::from_secs(3)),
        "engine must send YIELD for unknown custom cursors"
    );
    let header = read_frame_header(&shm_path);
    assert_eq!(header.state, 0, "yield must blank the shared frame state");

    // Suspension also yields; resuming with a known shape publishes again.
    stream.write_all(&encode_kind("text")).unwrap();
    assert!(
        read_notification(&mut stream, MSG_FRAME_READY, Duration::from_secs(3)),
        "engine must resume publishing after a known cursor shape returns"
    );
    let header = read_frame_header(&shm_path);
    assert_eq!(header.state, 1);

    // Closing the socket makes the engine exit on its own.
    drop(stream);
    assert!(
        engine.wait_exit(Duration::from_secs(3)),
        "engine must exit when the effect closes the socket"
    );
}
