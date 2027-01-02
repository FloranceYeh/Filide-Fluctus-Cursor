//! Current desktop scan mode, separately for the monitor under the pointer.
//! Querying display topology every frame is expensive; HMONITOR lookup alone is cheap.
#[cfg(any(windows, test))]
use std::collections::HashMap;
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
const RECHECK: Duration = Duration::from_secs(3);
const FALLBACK_HZ: f64 = 60.0;
#[cfg(windows)]
static DISPLAY_EPOCH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Check the active primary display, not merely whether Guest Additions are installed.
#[cfg(windows)]
pub fn primary_display_is_virtualbox() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_PRIMARY_DEVICE,
    };

    for index in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: A null device enumerates adapters; `device` is sized and writable.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
            return false;
        }
        if device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
            return String::from_utf16_lossy(&device.DeviceString).starts_with("VirtualBox ");
        }
    }
    false
}

#[cfg(windows)]
pub(crate) fn display_changed() {
    DISPLAY_EPOCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[derive(Debug, Default)]
pub struct DisplayRefresh {
    #[cfg(any(windows, test))]
    entries: HashMap<isize, f64>,
    #[cfg(any(windows, test))]
    since: Option<Instant>,
    #[cfg(any(windows, test))]
    epoch: u32,
}

impl DisplayRefresh {
    #[cfg(windows)]
    pub fn hz_at(&mut self, x: i32, y: i32) -> f64 {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
        let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        self.cached(
            monitor.0 as isize,
            Instant::now(),
            DISPLAY_EPOCH.load(std::sync::atomic::Ordering::Relaxed),
            || monitor_rate(monitor),
        )
    }

    #[cfg(not(windows))]
    pub fn hz_at(&mut self, _x: i32, _y: i32) -> f64 {
        FALLBACK_HZ
    }

    #[cfg(any(windows, test))]
    fn cached(
        &mut self,
        key: isize,
        now: Instant,
        epoch: u32,
        query: impl FnOnce() -> Option<f64>,
    ) -> f64 {
        if self.epoch != epoch
            || self
                .since
                .map_or(true, |t| now.duration_since(t) >= RECHECK)
        {
            self.since = Some(now);
            self.epoch = epoch;
            self.entries.clear();
        }
        *self
            .entries
            .entry(key)
            .or_insert_with(|| query().unwrap_or(FALLBACK_HZ))
    }
}

// Zero / one can mean "default" in legacy drivers. Ignore unusable modes, not ordinary high Hz.
#[cfg(any(windows, test))]
fn validated_rate(num: u32, den: u32) -> Option<f64> {
    let hz = f64::from(num) / f64::from(den);
    (hz.is_finite() && hz > 1.0 && hz <= 10_000.0).then_some(hz)
}

#[cfg(windows)]
fn monitor_rate(monitor: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<f64> {
    use std::mem::size_of;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, ENUM_CURRENT_SETTINGS, MONITORINFOEXW,
    };

    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) }.as_bool() {
        return None;
    }
    if let Some(hz) = active_path_rate(&info.szDevice) {
        return Some(hz);
    }

    // CCD is not available on every virtual/RDP display. Ask for this device's current,
    // not its maximum or the primary monitor's, mode as an integer-Hz fallback.
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    if unsafe {
        EnumDisplaySettingsW(
            PCWSTR(info.szDevice.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
    }
    .as_bool()
    {
        validated_rate(mode.dmDisplayFrequency, 1)
    } else {
        None
    }
}

#[cfg(windows)]
fn active_path_rate(device: &[u16; 32]) -> Option<f64> {
    use std::mem::size_of;
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
    let name = |s: &[u16; 32]| s.iter().position(|&c| c == 0).unwrap_or(s.len());
    let flags = QDC_ONLY_ACTIVE_PATHS;
    for _ in 0..2 {
        let (mut np, mut nm) = (0, 0);
        if unsafe { GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) } != ERROR_SUCCESS
            || np == 0
            || nm == 0
        {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        let result = unsafe {
            QueryDisplayConfig(
                flags,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                None,
            )
        };
        if result == ERROR_INSUFFICIENT_BUFFER {
            continue;
        } // display hotplug between calls
        if result != ERROR_SUCCESS {
            return None;
        }
        for path in &paths[..np as usize] {
            if !path.targetInfo.targetAvailable.as_bool() {
                continue;
            }
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0
                || source.viewGdiDeviceName[..name(&source.viewGdiDeviceName)]
                    != device[..name(device)]
            {
                continue;
            }
            let rate = path.targetInfo.refreshRate;
            if let Some(hz) = validated_rate(rate.Numerator, rate.Denominator) {
                return Some(hz);
            }
        }
        break;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rates_preserve_fractional_and_high_refresh_modes() {
        assert_eq!(validated_rate(60000, 1001), Some(60000.0 / 1001.0));
        assert_eq!(validated_rate(540, 1), Some(540.0));
        assert_eq!(validated_rate(1, 0), None);
        assert_eq!(validated_rate(1, 1), None);
    }
    #[test]
    fn switches_outputs_without_requerying_and_handles_mode_changes() {
        let mut cache = DisplayRefresh::default();
        let t = Instant::now();
        assert_eq!(cache.cached(1, t, 0, || Some(59.94)), 59.94);
        assert_eq!(cache.cached(2, t, 0, || Some(360.0)), 360.0);
        assert_eq!(cache.cached(1, t, 0, || panic!("cache miss")), 59.94);
        assert_eq!(cache.cached(1, t, 1, || Some(165.0)), 165.0);
        assert_eq!(cache.cached(1, t + RECHECK, 1, || None), FALLBACK_HZ);
        assert_eq!(cache.cached(1, t + RECHECK * 2, 1, || Some(240.0)), 240.0);
    }
}
