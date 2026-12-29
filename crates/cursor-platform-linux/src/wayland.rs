//! Honest Wayland capability probe per `docs/linux-architecture.md`.

use crate::session::{current_wayland_compositor, WaylandCompositor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaylandProbe {
    pub compositor: WaylandCompositor,
    pub global_cursor_supported: bool,
}

pub fn probe() -> WaylandProbe {
    WaylandProbe {
        compositor: current_wayland_compositor(),
        global_cursor_supported: false,
    }
}

pub fn unsupported_reason(compositor: WaylandCompositor) -> String {
    if compositor == WaylandCompositor::Hyprland {
        return "The --linux-x11-prototype backend requires an X11 session. On Hyprland, use fluctuscursor-kwin-engine --hyprland for the experimental overlay, or --gui for settings and preview.".into();
    }
    format!(
        "Global dynamic cursor overlay is not available under Wayland ({}) because standard Wayland protocols do not allow arbitrary clients to read global pointer coordinates or hide/replace the system cursor across other apps. Use --gui for settings, pack management, marketplace and live preview, or run under an X11 session with --linux-x11-prototype.",
        compositor.display_name()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_reason_names_compositor_and_gui_alternative() {
        let msg = unsupported_reason(WaylandCompositor::Hyprland);
        assert!(msg.contains("Hyprland"));
        assert!(msg.contains("--hyprland"));
        assert!(msg.contains("--gui"));
        assert!(msg.contains("--linux-x11-prototype"));
    }
}
