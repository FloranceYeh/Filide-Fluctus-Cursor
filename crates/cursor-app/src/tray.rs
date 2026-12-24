/// System tray icon and global hotkey (`Ctrl+Alt+M`) controller placeholder.
#[derive(Debug, Default)]
pub struct TrayController {
    paused: bool,
}

impl TrayController {
    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn toggle_pause(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }
}
