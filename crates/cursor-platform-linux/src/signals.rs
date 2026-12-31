use std::fs;
use std::path::Path;

use cursor_core::{BatterySignal, PerfSignal};
use cursor_platform::{
    cpu_usage_from_totals, parse_proc_meminfo_ratio, parse_proc_stat_cpu_totals,
    SystemSignalSource,
};

/// Linux implementation of [`SystemSignalSource`] backed by `/proc` and `/sys/class/power_supply`.
#[derive(Debug, Default)]
pub struct LinuxSystemSignalSource {
    prev_cpu: Option<(u64, u64)>,
}

impl LinuxSystemSignalSource {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SystemSignalSource for LinuxSystemSignalSource {
    fn poll_battery(&mut self) -> BatterySignal {
        let base = Path::new("/sys/class/power_supply");
        let Ok(entries) = fs::read_dir(base) else {
            return BatterySignal::default();
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
            if kind.trim() != "Battery" {
                continue;
            }
            let cap_raw = fs::read_to_string(path.join("capacity")).unwrap_or_default();
            let Ok(cap) = cap_raw.trim().parse::<u8>() else {
                continue;
            };
            let status = fs::read_to_string(path.join("status")).unwrap_or_default();
            let charging = matches!(status.trim(), "Charging" | "Full");
            return BatterySignal {
                present: true,
                percent: (f32::from(cap.min(100)) / 100.0).clamp(0.0, 1.0),
                charging,
            };
        }
        BatterySignal::default()
    }

    fn poll_perf(&mut self) -> PerfSignal {
        let mut cpu = 0.0;
        if let Ok(stat) = fs::read_to_string("/proc/stat") {
            if let Some(curr) = parse_proc_stat_cpu_totals(&stat) {
                if let Some(prev) = self.prev_cpu {
                    cpu = cpu_usage_from_totals(prev, curr).unwrap_or(0.0);
                }
                self.prev_cpu = Some(curr);
            }
        }
        let mem = fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| parse_proc_meminfo_ratio(&s))
            .unwrap_or(0.0);
        PerfSignal { cpu, mem }
    }
}
