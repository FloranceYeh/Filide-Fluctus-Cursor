//! The menu owns independent settings and overlay processes with their own AppKit loops.
//! A private pipe doubles as the lifetime lease: EOF also covers menu process crashes.
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cursor_core::{Config, ThemeVariant};
use cursor_gui::SettingsCommand;
use cursor_platform_macos::status::{CursorState, MenuAction, StatusMenu};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionCommand {
    Start,
    Ready,
    Focus,
    ToggleTheme,
    CaptureCursor,
}

impl SessionCommand {
    fn to_byte(self) -> u8 {
        match self {
            Self::Start => b'G',
            Self::Ready => b'R',
            Self::Focus => b'F',
            Self::ToggleTheme => b'T',
            Self::CaptureCursor => b'C',
        }
    }

    fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            b'G' => Some(Self::Start),
            b'R' => Some(Self::Ready),
            b'F' => Some(Self::Focus),
            b'T' => Some(Self::ToggleTheme),
            b'C' => Some(Self::CaptureCursor),
            _ => None,
        }
    }
}

fn readable(pipe: &impl AsRawFd) -> io::Result<bool> {
    let mut fd = libc::pollfd {
        fd: pipe.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: fd is live for the call, and the array contains exactly one entry.
    match unsafe { libc::poll(&mut fd, 1, 0) } {
        -1 => {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                return Ok(false);
            }
            Err(err)
        }
        // HUP/ERR also mean the peer has gone away.
        count => Ok(count > 0),
    }
}

// Do not use buffered Stdin: a read-ahead would hide queued commands from poll.
pub(crate) fn read_command() -> io::Result<SessionCommand> {
    let mut byte = 0u8;
    loop {
        // SAFETY: the session exclusively reads stdin into one writable byte.
        match unsafe { libc::read(libc::STDIN_FILENO, (&mut byte as *mut u8).cast(), 1) } {
            1 => {
                return SessionCommand::from_byte(byte).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid session command")
                });
            }
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            _ => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
}

pub fn accept() -> anyhow::Result<()> {
    anyhow::ensure!(
        !io::stdin().is_terminal(),
        "start this process from the menu bar"
    );
    anyhow::ensure!(
        read_command()? == SessionCommand::Start,
        "invalid session start command"
    );
    Ok(())
}

pub fn ready() -> io::Result<()> {
    io::stdout().write_all(&[SessionCommand::Ready.to_byte()])?;
    io::stdout().flush()
}

pub fn control_pending() -> io::Result<bool> {
    readable(&io::stdin())
}

pub fn settings_command() -> Option<SettingsCommand> {
    match control_pending() {
        Ok(false) => None,
        Err(_) => Some(SettingsCommand::Close),
        Ok(true) => Some(match read_command() {
            Ok(SessionCommand::Focus) => SettingsCommand::Focus,
            Ok(SessionCommand::ToggleTheme) => SettingsCommand::ToggleTheme,
            Ok(SessionCommand::CaptureCursor) => SettingsCommand::CaptureCursor,
            _ => SettingsCommand::Close,
        }),
    }
}

struct Session(Child);

impl Session {
    fn start(path: &Path, mode: &str) -> Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg(mode)
            .arg("--config")
            .arg(path)
            .stdin(Stdio::piped());
        if mode == "--macos-runtime" {
            command.stdout(Stdio::piped());
        } else if mode == "--macos-settings" {
            command
                .arg("--daemon-pid")
                .arg(std::process::id().to_string());
        }
        let mut session = Self(command.spawn()?);
        session.send(SessionCommand::Start)?;
        Ok(session)
    }

    fn send(&mut self, command: SessionCommand) -> Result<()> {
        self.0
            .stdin
            .as_mut()
            .context("missing control pipe")?
            .write_all(&[command.to_byte()])?;
        Ok(())
    }

    fn is_ready(&mut self) -> Result<bool> {
        let output = self.0.stdout.as_mut().context("missing runtime pipe")?;
        if !readable(output)? {
            return Ok(false);
        }
        let mut byte = [0];
        output.read_exact(&mut byte)?;
        anyhow::ensure!(
            SessionCommand::from_byte(byte[0]) == Some(SessionCommand::Ready),
            "invalid runtime response"
        );
        Ok(true)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Release ownership first. If the overlay itself is stuck, terminating
        // it also closes the separate hide helper's input, restoring the cursor.
        drop(self.0.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(2);
        while let Ok(None) = self.0.try_wait() {
            if Instant::now() >= deadline {
                if self.0.kill().is_ok() {
                    let _ = self.0.wait();
                }
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

struct Resident {
    path: PathBuf,
    runtime: Option<Session>,
    gui: Option<Session>,
    state: CursorState,
    hotkeys: cursor_core::HotkeyConfig,
    hide_tray_icon: bool,
}

impl Resident {
    fn refresh(&mut self) -> Result<()> {
        if let Some(gui) = &mut self.gui {
            if gui.0.try_wait()?.is_some() {
                self.gui = None;
            }
        }
        if let Some(runtime) = &mut self.runtime {
            if let Some(status) = runtime.0.try_wait()? {
                tracing::warn!(?status, "cursor runtime exited");
                self.runtime = None;
                self.state = CursorState::Failed;
            } else if self.state == CursorState::Starting {
                match runtime.is_ready() {
                    Ok(true) => self.state = CursorState::Running,
                    Ok(false) => (),
                    Err(error) => {
                        self.state = CursorState::Failed;
                        self.runtime = None;
                        return Err(error);
                    }
                }
            }
        }
        Ok(())
    }

    fn handle(&mut self, action: MenuAction) -> Result<()> {
        match action {
            MenuAction::Settings => match &mut self.gui {
                Some(gui) => gui.send(SessionCommand::Focus)?,
                None => self.gui = Some(Session::start(&self.path, "--macos-settings")?),
            },
            MenuAction::ToggleTheme => {
                // With settings open it remains the only writer of the config.
                if let Some(gui) = &mut self.gui {
                    gui.send(SessionCommand::ToggleTheme)?;
                } else {
                    let mut config: Config = serde_json::from_slice(&std::fs::read(&self.path)?)?;
                    config.theme = match config.theme {
                        ThemeVariant::Light => ThemeVariant::Dark,
                        ThemeVariant::Dark => ThemeVariant::Light,
                    };
                    crate::settings::save_config(&self.path, &config)?;
                }
            }
            MenuAction::TogglePause => {
                if self.runtime.take().is_some() {
                    self.state = CursorState::Paused;
                } else {
                    self.state = CursorState::Failed;
                    self.runtime = Some(Session::start(&self.path, "--macos-runtime")?);
                    self.state = CursorState::Starting;
                }
            }
            MenuAction::CaptureCursor => {
                if let Some(gui) = &mut self.gui {
                    gui.send(SessionCommand::CaptureCursor)?;
                } else {
                    let mut gui = Session::start(&self.path, "--macos-settings")?;
                    gui.send(SessionCommand::CaptureCursor)?;
                    self.gui = Some(gui);
                }
            }
            MenuAction::Quit => {
                self.runtime = None;
                self.gui = None;
            }
        }
        Ok(())
    }
}

pub fn run(path: PathBuf) -> Result<()> {
    if !path.try_exists()? {
        crate::settings::save_config(&path, &crate::settings::load_or_default(&path)?)?;
    }
    let mut menu = StatusMenu::new()?;
    let config = crate::settings::load_or_default(&path)?;
    if let Err(error) = menu.set_hotkeys(
        &config.hotkeys.toggle_pause,
        &config.hotkeys.capture_cursor,
        &config.hotkeys.open_gui,
    ) {
        tracing::warn!(?error, "could not register macOS global shortcuts");
    }
    menu.set_visible(!config.hide_tray_icon);
    let mut resident = Resident {
        path,
        runtime: None,
        gui: None,
        state: CursorState::Inactive,
        hotkeys: config.hotkeys,
        hide_tray_icon: config.hide_tray_icon,
    };
    match Session::start(&resident.path, "--macos-runtime") {
        Ok(runtime) => {
            resident.runtime = Some(runtime);
            resident.state = CursorState::Starting;
        }
        Err(error) => {
            tracing::error!(?error, "could not start cursor runtime on launch");
            resident.state = CursorState::Failed;
        }
    }
    loop {
        let had_runtime = resident.runtime.is_some();
        let action = menu.next_action(resident.state);
        let update_quit_signal =
            cursor_gui::update_quit_signal_path(&resident.path, std::process::id());
        if update_quit_signal.exists() && std::fs::remove_file(&update_quit_signal).is_ok() {
            tracing::info!("graceful quit requested by in-app updater");
            resident.runtime = None;
            resident.gui = None;
            return Ok(());
        }
        if let Ok(config) = crate::settings::load_or_default(&resident.path) {
            if config.hotkeys != resident.hotkeys {
                match menu.set_hotkeys(
                    &config.hotkeys.toggle_pause,
                    &config.hotkeys.capture_cursor,
                    &config.hotkeys.open_gui,
                ) {
                    Ok(()) => resident.hotkeys = config.hotkeys,
                    Err(error) => {
                        tracing::warn!(?error, "could not register macOS global shortcuts");
                        resident.hotkeys = config.hotkeys;
                    }
                }
            }
            if config.hide_tray_icon != resident.hide_tray_icon {
                resident.hide_tray_icon = config.hide_tray_icon;
                menu.set_visible(!resident.hide_tray_icon);
            }
        }
        if let Err(error) = resident.refresh() {
            tracing::error!(?error, "could not check menu children");
        }
        if let Some(action) = action {
            // Never turn a pause/cancel click into a restart if the child died
            // while AppKit was tracking the open menu.
            if action == MenuAction::TogglePause && had_runtime && resident.runtime.is_none() {
                continue;
            }
            if let Err(error) = resident.handle(action) {
                tracing::error!(?action, ?error, "menu command failed");
            }
            if action == MenuAction::Quit {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SessionCommand;

    #[test]
    fn session_commands_round_trip_the_legacy_bytes() {
        for command in [
            SessionCommand::Start,
            SessionCommand::Ready,
            SessionCommand::Focus,
            SessionCommand::ToggleTheme,
        ] {
            assert_eq!(SessionCommand::from_byte(command.to_byte()), Some(command));
        }
        assert_eq!(SessionCommand::from_byte(0), None);
    }
}
