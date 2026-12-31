use cursor_core::{BatterySignal, ImeMode, ImeSignal, PerfSignal, TimeSignal};
use cursor_platform::{cpu_usage_from_totals, SystemSignalSource};

/// Windows implementation of [`SystemSignalSource`] using lightweight Win32 API calls
/// without adding extra `windows` crate feature dependencies.
#[derive(Debug, Default)]
pub struct WinSystemSignalSource {
    prev_cpu: Option<(u64, u64)>,
}

impl WinSystemSignalSource {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Maps a Win32 primary language ID (`LOWORD(hkl) & 0x3FF`) to a short BCP-47 tag.
#[must_use]
pub fn win_lang_id_to_tag(lang_id: u16) -> &'static str {
    match lang_id & 0x03FF {
        0x04 => "zh",
        0x09 => "en",
        0x11 => "ja",
        0x12 => "ko",
        0x0C => "fr",
        0x07 => "de",
        0x0A => "es",
        0x19 => "ru",
        _ => "",
    }
}

/// Interprets `IMC_GETCONVERSIONMODE` bitflags (`IME_CMODE_NATIVE = 0x0001`).
#[must_use]
pub fn win_ime_mode_from_conversion(lang_tag: &str, conv_mode: usize) -> ImeMode {
    const IME_CMODE_NATIVE: usize = 0x0001;
    if conv_mode & IME_CMODE_NATIVE != 0 {
        ImeMode::Native
    } else if lang_tag == "en" {
        ImeMode::Ascii
    } else {
        ImeMode::Ascii
    }
}

impl SystemSignalSource for WinSystemSignalSource {
    #[cfg(windows)]
    fn poll_time(&mut self) -> TimeSignal {
        let mut st = SystemTimeStruct::default();
        // SAFETY: `st` is a valid writable `SYSTEMTIME` struct on the stack.
        unsafe {
            GetLocalTime(&mut st);
        }
        TimeSignal {
            hour: st.hour.min(23) as u8,
            minute: st.minute.min(59) as u8,
            second: st.second.min(59) as u8,
            millis: st.milliseconds.min(999),
        }
    }

    #[cfg(windows)]
    fn poll_battery(&mut self) -> BatterySignal {
        let mut status = SystemPowerStatus::default();
        // SAFETY: `status` is a valid writable `SYSTEM_POWER_STATUS` struct on the stack.
        let ok = unsafe { GetSystemPowerStatus(&mut status) };
        if ok == 0 {
            return BatterySignal::default();
        }
        // `battery_flag == 128` means no system battery; `battery_life_percent == 255` means unknown.
        if (status.battery_flag & 128) != 0 || status.battery_life_percent == 255 {
            return BatterySignal {
                present: false,
                percent: 0.0,
                charging: status.ac_line_status == 1,
            };
        }
        BatterySignal {
            present: true,
            percent: (f32::from(status.battery_life_percent.min(100)) / 100.0).clamp(0.0, 1.0),
            charging: status.ac_line_status == 1 || (status.battery_flag & 8) != 0,
        }
    }

    #[cfg(windows)]
    fn poll_perf(&mut self) -> PerfSignal {
        let mut idle = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        let mut cpu = 0.0;
        // SAFETY: All three output pointers reference valid stack structs.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let idle_u = idle.as_u64();
            let total_u = kernel.as_u64().saturating_add(user.as_u64());
            let curr = (idle_u, total_u);
            if let Some(prev) = self.prev_cpu {
                cpu = cpu_usage_from_totals(prev, curr).unwrap_or(0.0);
            }
            self.prev_cpu = Some(curr);
        }

        let mut mem_status = MemoryStatusEx {
            length: core::mem::size_of::<MemoryStatusEx>() as u32,
            ..Default::default()
        };
        let mut mem = 0.0;
        // SAFETY: `mem_status.length` is initialized to struct size per Win32 contract.
        if unsafe { GlobalMemoryStatusEx(&mut mem_status) } != 0 {
            mem = (mem_status.memory_load.min(100) as f32 / 100.0).clamp(0.0, 1.0);
        }
        PerfSignal { cpu, mem }
    }

    #[cfg(windows)]
    fn poll_ime(&mut self) -> ImeSignal {
        const VK_CAPITAL: i32 = 0x14;
        const WM_IME_CONTROL: u32 = 0x0283;
        const IMC_GETCONVERSIONMODE: usize = 0x0001;
        const SMTO_ABORTIFHUNG: u32 = 0x0002;

        // SAFETY: Read-only Win32 queries; `SendMessageTimeoutW` bounds blocking to 40 ms.
        let (caps_lock, lang_tag, mode) = unsafe {
            let caps = (GetKeyState(VK_CAPITAL) & 1) != 0;
            let fg = GetForegroundWindow();
            let mut pid = 0u32;
            let tid = if !fg.is_null() {
                GetWindowThreadProcessId(fg, &mut pid)
            } else {
                0
            };
            let hkl = GetKeyboardLayout(tid);
            let lang_id = (hkl as usize & 0xFFFF) as u16;
            let lang = win_lang_id_to_tag(lang_id);

            let mut conv_mode = 0usize;
            let mut has_ime_mode = false;
            if !fg.is_null() {
                let ime_wnd = ImmGetDefaultIMEWnd(fg);
                if !ime_wnd.is_null() {
                    let ok = SendMessageTimeoutW(
                        ime_wnd,
                        WM_IME_CONTROL,
                        IMC_GETCONVERSIONMODE,
                        0,
                        SMTO_ABORTIFHUNG,
                        40,
                        &mut conv_mode,
                    );
                    has_ime_mode = ok != 0;
                }
            }
            let mode = if has_ime_mode {
                win_ime_mode_from_conversion(lang, conv_mode)
            } else if lang == "en" {
                ImeMode::Ascii
            } else if lang.is_empty() {
                ImeMode::Unknown
            } else {
                ImeMode::Native
            };
            (caps, lang, mode)
        };
        ImeSignal::new(lang_tag, mode, caps_lock)
    }

    #[cfg(not(windows))]
    fn poll_time(&mut self) -> TimeSignal {
        let _ = &mut self.prev_cpu;
        cursor_platform::utc_time_signal_from_system_time(std::time::SystemTime::now())
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct SystemTimeStruct {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}

#[cfg(windows)]
impl FileTime {
    fn as_u64(&self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTimeStruct);
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
    fn GetSystemTimes(
        lp_idle_time: *mut FileTime,
        lp_kernel_time: *mut FileTime,
        lp_user_time: *mut FileTime,
    ) -> i32;
    fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetKeyState(n_virt_key: i32) -> i16;
    fn GetForegroundWindow() -> *mut core::ffi::c_void;
    fn GetWindowThreadProcessId(hwnd: *mut core::ffi::c_void, lpdw_process_id: *mut u32) -> u32;
    fn GetKeyboardLayout(id_thread: u32) -> *mut core::ffi::c_void;
    fn SendMessageTimeoutW(
        hwnd: *mut core::ffi::c_void,
        msg: u32,
        w_param: usize,
        l_param: isize,
        fu_flags: u32,
        u_timeout: u32,
        lpdw_result: *mut usize,
    ) -> isize;
}

#[cfg(windows)]
#[link(name = "imm32")]
extern "system" {
    fn ImmGetDefaultIMEWnd(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_win_lang_id_and_ime_mode() {
        assert_eq!(win_lang_id_to_tag(0x0804), "zh");
        assert_eq!(win_lang_id_to_tag(0x0409), "en");
        assert_eq!(win_lang_id_to_tag(0x0411), "ja");
        assert_eq!(win_ime_mode_from_conversion("zh", 0x0001), ImeMode::Native);
        assert_eq!(win_ime_mode_from_conversion("zh", 0x0000), ImeMode::Ascii);
    }
}
