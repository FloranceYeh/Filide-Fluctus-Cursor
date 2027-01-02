use std::backtrace::{Backtrace, BacktraceStatus};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

use tracing_subscriber::EnvFilter;

/// Maximum size of a single log file before rotating to `.1` (2 MiB).
/// Keeping one backup caps total disk usage at 4 MiB.
pub const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024;

static PANIC_HOOK_ONCE: Once = Once::new();

pub fn log_file_path() -> PathBuf {
    cursor_platform::AppPaths::discover().log_file()
}

fn backup_log_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "app.log".into());
    name.push(".1");
    path.with_file_name(name)
}

fn rotate_file(path: &Path) {
    let backup = backup_log_path(path);
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, &backup);
}

struct RotatingFileWriter {
    path: PathBuf,
    max_bytes: u64,
    written: u64,
    file: Option<File>,
}

impl RotatingFileWriter {
    fn open(path: PathBuf, max_bytes: u64) -> io::Result<Self> {
        if fs::metadata(&path)
            .map(|m| m.len() >= max_bytes)
            .unwrap_or(false)
        {
            rotate_file(&path);
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let written = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            path,
            max_bytes,
            written,
            file: Some(file),
        })
    }

    fn rotate(&mut self) {
        if let Some(mut file) = self.file.take() {
            let _ = file.flush();
        }
        rotate_file(&self.path);
        if let Ok(file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            self.written = file.metadata().map(|m| m.len()).unwrap_or(0);
            self.file = Some(file);
        } else {
            self.written = 0;
        }
    }
}

impl Write for RotatingFileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.written > 0 && self.written.saturating_add(buf.len() as u64) > self.max_bytes {
            self.rotate();
        }
        let Some(file) = self.file.as_mut() else {
            return Ok(buf.len());
        };
        let n = file.write(buf)?;
        self.written = self.written.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

fn panic_payload_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    if let Some(msg) = info.payload().downcast_ref::<&str>() {
        (*msg).to_owned()
    } else if let Some(msg) = info.payload().downcast_ref::<String>() {
        msg.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

fn install_panic_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let thread_name = thread.name().unwrap_or("unnamed");
            let location = info
                .location()
                .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
                .unwrap_or_else(|| "unknown".to_owned());
            let message = panic_payload_message(info);
            let backtrace = Backtrace::capture();
            if backtrace.status() == BacktraceStatus::Captured {
                tracing::error!(
                    thread = thread_name,
                    location = %location,
                    message = %message,
                    backtrace = %backtrace,
                    "application panicked"
                );
            } else {
                tracing::error!(
                    thread = thread_name,
                    location = %location,
                    message = %message,
                    "application panicked"
                );
            }
            prev(info);
        }));
    });
}

pub fn init() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let path = log_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let initialized = if let Ok(writer) = RotatingFileWriter::open(path.clone(), MAX_LOG_FILE_BYTES)
    {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(Mutex::new(writer))
            .try_init()
            .is_ok()
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .try_init()
            .is_ok()
    };

    install_panic_hook();

    if initialized {
        tracing::info!(
            version = env!("CARGO_PKG_VERSION"),
            os = std::env::consts::OS,
            arch = std::env::consts::ARCH,
            log_file = %path.display(),
            max_log_bytes = MAX_LOG_FILE_BYTES,
            "logger initialized"
        );
    }
}

#[cfg(test)]
#[path = "tests/logging.rs"]
mod tests;
