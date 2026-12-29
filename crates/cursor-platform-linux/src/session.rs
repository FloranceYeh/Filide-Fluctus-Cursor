//! Linux display session and Wayland compositor detection.

use cursor_platform::{BackendDescriptor, BackendId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSessionKind {
    X11,
    Wayland,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaylandCompositor {
    Hyprland,
    Sway,
    KWin,
    GnomeMutter,
    WlrootsOther,
    Unknown,
}

impl WaylandCompositor {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Hyprland => "Hyprland",
            Self::Sway => "Sway",
            Self::KWin => "KDE KWin",
            Self::GnomeMutter => "GNOME Mutter",
            Self::WlrootsOther => "wlroots compositor",
            Self::Unknown => "unknown Wayland compositor",
        }
    }
}

pub fn detect_session_from(
    xdg_session_type: Option<&str>,
    wayland_display: Option<&str>,
    x11_display: Option<&str>,
) -> LinuxSessionKind {
    if let Some(kind) = xdg_session_type.map(|s| s.trim().to_ascii_lowercase()) {
        if kind == "wayland" {
            return LinuxSessionKind::Wayland;
        }
        if kind == "x11" {
            return LinuxSessionKind::X11;
        }
    }
    if wayland_display.is_some_and(|s| !s.trim().is_empty()) {
        return LinuxSessionKind::Wayland;
    }
    if x11_display.is_some_and(|s| !s.trim().is_empty()) {
        return LinuxSessionKind::X11;
    }
    LinuxSessionKind::Unknown
}

pub fn detect_wayland_compositor_from(
    xdg_current_desktop: Option<&str>,
    hyprland_sig: Option<&str>,
    swaysock: Option<&str>,
) -> WaylandCompositor {
    if hyprland_sig.is_some_and(|s| !s.trim().is_empty()) {
        return WaylandCompositor::Hyprland;
    }
    if swaysock.is_some_and(|s| !s.trim().is_empty()) {
        return WaylandCompositor::Sway;
    }
    let desktop = xdg_current_desktop
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if desktop.contains("hyprland") {
        WaylandCompositor::Hyprland
    } else if desktop.contains("sway") {
        WaylandCompositor::Sway
    } else if desktop.contains("kde") || desktop.contains("plasma") {
        WaylandCompositor::KWin
    } else if desktop.contains("gnome") {
        WaylandCompositor::GnomeMutter
    } else if desktop.contains("river")
        || desktop.contains("labwc")
        || desktop.contains("niri")
        || desktop.contains("wlroots")
    {
        WaylandCompositor::WlrootsOther
    } else {
        WaylandCompositor::Unknown
    }
}

pub fn current_session() -> LinuxSessionKind {
    detect_session_from(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        std::env::var("DISPLAY").ok().as_deref(),
    )
}

pub fn current_wayland_compositor() -> WaylandCompositor {
    detect_wayland_compositor_from(
        std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
        std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok().as_deref(),
        std::env::var("SWAYSOCK").ok().as_deref(),
    )
}

pub fn current_backend_descriptor() -> BackendDescriptor {
    let id = match current_session() {
        LinuxSessionKind::X11 => BackendId::LinuxX11,
        LinuxSessionKind::Wayland => BackendId::LinuxWayland,
        LinuxSessionKind::Unknown => BackendId::LinuxUnknown,
    };
    // Kept as NativeRuntimePlanned until live Arch Linux desktop acceptance is recorded.
    BackendDescriptor::native_runtime_planned(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_session_and_fallback_order() {
        assert_eq!(
            detect_session_from(Some("wayland"), None, Some(":0")),
            LinuxSessionKind::Wayland
        );
        assert_eq!(
            detect_session_from(Some("X11"), Some("wayland-0"), Some(":0")),
            LinuxSessionKind::X11
        );
        assert_eq!(
            detect_session_from(None, Some("wayland-1"), Some(":0")),
            LinuxSessionKind::Wayland
        );
        assert_eq!(
            detect_session_from(None, None, Some(":0")),
            LinuxSessionKind::X11
        );
        assert_eq!(
            detect_session_from(None, Some("  "), None),
            LinuxSessionKind::Unknown
        );
    }

    #[test]
    fn detects_common_wayland_compositors() {
        assert_eq!(
            detect_wayland_compositor_from(None, Some("abc"), None),
            WaylandCompositor::Hyprland
        );
        assert_eq!(
            detect_wayland_compositor_from(None, None, Some("/run/sway.sock")),
            WaylandCompositor::Sway
        );
        assert_eq!(
            detect_wayland_compositor_from(Some("KDE"), None, None),
            WaylandCompositor::KWin
        );
        assert_eq!(
            detect_wayland_compositor_from(Some("ubuntu:GNOME"), None, None),
            WaylandCompositor::GnomeMutter
        );
        assert_eq!(
            detect_wayland_compositor_from(Some("niri"), None, None),
            WaylandCompositor::WlrootsOther
        );
        assert_eq!(
            detect_wayland_compositor_from(Some("custom"), None, None),
            WaylandCompositor::Unknown
        );
    }
}
