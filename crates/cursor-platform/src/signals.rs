use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cursor_core::{
    BatterySignal, ImeSignal, PerfSignal, SignalInterest, SystemSignalSnapshot, TimeSignal,
};

/// Default polling intervals per system signal category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalPollIntervals {
    pub time: Duration,
    pub battery: Duration,
    pub perf: Duration,
    pub ime: Duration,
}

impl Default for SignalPollIntervals {
    fn default() -> Self {
        Self {
            time: Duration::from_millis(250),
            battery: Duration::from_secs(15),
            perf: Duration::from_millis(1500),
            ime: Duration::from_millis(200),
        }
    }
}

/// Platform backend contract for reading live read-only system signals.
pub trait SystemSignalSource {
    fn poll_time(&mut self) -> TimeSignal {
        utc_time_signal_from_system_time(SystemTime::now())
    }

    fn poll_battery(&mut self) -> BatterySignal {
        BatterySignal::default()
    }

    fn poll_perf(&mut self) -> PerfSignal {
        PerfSignal::default()
    }

    fn poll_ime(&mut self) -> ImeSignal {
        ImeSignal::default()
    }
}

/// Converts a `SystemTime` into a UTC [`TimeSignal`] without external date/time crates.
#[must_use]
pub fn utc_time_signal_from_system_time(now: SystemTime) -> TimeSignal {
    let dur = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let secs_in_day = dur.as_secs() % 86_400;
    TimeSignal {
        hour: (secs_in_day / 3_600) as u8,
        minute: ((secs_in_day % 3_600) / 60) as u8,
        second: (secs_in_day % 60) as u8,
        millis: dur.subsec_millis() as u16,
    }
}

/// Parses the aggregate `cpu ...` line from Linux `/proc/stat` into `(idle, total)`.
#[must_use]
pub fn parse_proc_stat_cpu_totals(contents: &str) -> Option<(u64, u64)> {
    let line = contents.lines().find(|l| l.starts_with("cpu "))?;
    let mut vals = line
        .split_whitespace()
        .skip(1)
        .filter_map(|s| s.parse::<u64>().ok());
    let user = vals.next()?;
    let nice = vals.next()?;
    let system = vals.next()?;
    let idle = vals.next()?;
    let iowait = vals.next().unwrap_or(0);
    let irq = vals.next().unwrap_or(0);
    let softirq = vals.next().unwrap_or(0);
    let steal = vals.next().unwrap_or(0);
    let total = user
        .saturating_add(nice)
        .saturating_add(system)
        .saturating_add(idle)
        .saturating_add(iowait)
        .saturating_add(irq)
        .saturating_add(softirq)
        .saturating_add(steal);
    let idle_all = idle.saturating_add(iowait);
    Some((idle_all, total))
}

/// Computes normalized CPU usage `[0.0, 1.0]` from two consecutive `(idle, total)` samples.
#[must_use]
pub fn cpu_usage_from_totals(prev: (u64, u64), curr: (u64, u64)) -> Option<f32> {
    let total_delta = curr.1.checked_sub(prev.1)?;
    if total_delta == 0 {
        return None;
    }
    let idle_delta = curr.0.saturating_sub(prev.0);
    let busy = total_delta.saturating_sub(idle_delta);
    Some((busy as f32 / total_delta as f32).clamp(0.0, 1.0))
}

/// Parses memory usage ratio `[0.0, 1.0]` from Linux `/proc/meminfo`.
#[must_use]
pub fn parse_proc_meminfo_ratio(contents: &str) -> Option<f32> {
    let mut total_kb: Option<u64> = None;
    let mut available_kb: Option<u64> = None;
    for line in contents.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available_kb = rest.split_whitespace().next().and_then(|s| s.parse().ok());
        }
        if total_kb.is_some() && available_kb.is_some() {
            break;
        }
    }
    let total = total_kb?;
    if total == 0 {
        return None;
    }
    let available = available_kb?.min(total);
    let used = total.saturating_sub(available);
    Some((used as f32 / total as f32).clamp(0.0, 1.0))
}

/// Lazy cached poller that only queries OS sources referenced by active `SignalInterest`.
#[derive(Debug)]
pub struct LazySignalPoller<S> {
    source: S,
    intervals: SignalPollIntervals,
    snapshot: SystemSignalSnapshot,
    last_time: Option<Instant>,
    last_battery: Option<Instant>,
    last_perf: Option<Instant>,
    last_ime: Option<Instant>,
}

impl<S: SystemSignalSource> LazySignalPoller<S> {
    pub fn new(source: S) -> Self {
        Self::with_intervals(source, SignalPollIntervals::default())
    }

    pub fn with_intervals(source: S, intervals: SignalPollIntervals) -> Self {
        Self {
            source,
            intervals,
            snapshot: SystemSignalSnapshot::default(),
            last_time: None,
            last_battery: None,
            last_perf: None,
            last_ime: None,
        }
    }

    #[must_use]
    pub fn snapshot(&self) -> SystemSignalSnapshot {
        self.snapshot
    }

    /// Polls any requested signal whose interval has elapsed.
    /// Returns `(current_snapshot, changed)` where `changed` uses meaningful display thresholds.
    pub fn poll_if_needed(
        &mut self,
        interest: SignalInterest,
        now: Instant,
    ) -> (SystemSignalSnapshot, bool) {
        if interest.is_empty() {
            return (self.snapshot, false);
        }
        let prev = self.snapshot;

        if interest.time
            && self.last_time.map_or(true, |t| {
                now.saturating_duration_since(t) >= self.intervals.time
            })
        {
            self.snapshot.time = self.source.poll_time();
            self.last_time = Some(now);
        }
        if interest.battery
            && self.last_battery.map_or(true, |t| {
                now.saturating_duration_since(t) >= self.intervals.battery
            })
        {
            self.snapshot.battery = self.source.poll_battery();
            self.last_battery = Some(now);
        }
        if interest.perf
            && self.last_perf.map_or(true, |t| {
                now.saturating_duration_since(t) >= self.intervals.perf
            })
        {
            self.snapshot.perf = self.source.poll_perf();
            self.last_perf = Some(now);
        }
        if interest.ime
            && self.last_ime.map_or(true, |t| {
                now.saturating_duration_since(t) >= self.intervals.ime
            })
        {
            self.snapshot.ime = self.source.poll_ime();
            self.last_ime = Some(now);
        }

        let changed = self.snapshot.changed_for(&prev, interest);
        (self.snapshot, changed)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use cursor_core::{ImeMode, SignalInterest};

    #[derive(Default)]
    struct MockSource {
        time_calls: u32,
        battery_calls: u32,
        perf_calls: u32,
        ime_calls: u32,
        second: u8,
    }

    impl SystemSignalSource for MockSource {
        fn poll_time(&mut self) -> TimeSignal {
            self.time_calls += 1;
            TimeSignal {
                hour: 12,
                minute: 0,
                second: self.second,
                millis: 0,
            }
        }

        fn poll_battery(&mut self) -> BatterySignal {
            self.battery_calls += 1;
            BatterySignal {
                present: true,
                percent: 0.75,
                charging: false,
            }
        }

        fn poll_perf(&mut self) -> PerfSignal {
            self.perf_calls += 1;
            PerfSignal {
                cpu: 0.25,
                mem: 0.50,
            }
        }

        fn poll_ime(&mut self) -> ImeSignal {
            self.ime_calls += 1;
            ImeSignal::new("zh", ImeMode::Native, false)
        }
    }

    #[test]
    fn lazy_poller_only_queries_requested_signals_and_respects_intervals() {
        let mut poller = LazySignalPoller::new(MockSource::default());
        let t0 = Instant::now();

        let (_, changed) = poller.poll_if_needed(SignalInterest::NONE, t0);
        assert!(!changed);
        assert_eq!(poller.source.time_calls, 0);
        assert_eq!(poller.source.battery_calls, 0);

        let interest = SignalInterest {
            time: true,
            ime: true,
            ..SignalInterest::NONE
        };
        let (snap, changed) = poller.poll_if_needed(interest, t0);
        assert!(changed);
        assert_eq!(snap.time.hour, 12);
        assert_eq!(snap.ime.mode, ImeMode::Native);
        assert_eq!(poller.source.time_calls, 1);
        assert_eq!(poller.source.ime_calls, 1);
        assert_eq!(poller.source.battery_calls, 0);
        assert_eq!(poller.source.perf_calls, 0);

        // Within interval: no additional calls
        let (_, changed) = poller.poll_if_needed(interest, t0 + Duration::from_millis(50));
        assert!(!changed);
        assert_eq!(poller.source.time_calls, 1);

        // After time interval with updated value
        poller.source.second = 1;
        let (snap, changed) = poller.poll_if_needed(interest, t0 + Duration::from_millis(300));
        assert!(changed);
        assert_eq!(snap.time.second, 1);
        assert_eq!(poller.source.time_calls, 2);
    }

    #[test]
    fn parses_proc_stat_and_meminfo() {
        let stat_a = "cpu  100 0 50 850 0 0 0 0 0 0\n";
        let stat_b = "cpu  140 0 60 900 0 0 0 0 0 0\n";
        let a = parse_proc_stat_cpu_totals(stat_a).unwrap();
        let b = parse_proc_stat_cpu_totals(stat_b).unwrap();
        let usage = cpu_usage_from_totals(a, b).unwrap();
        assert!((usage - 0.5).abs() < 1e-4);

        let meminfo = "MemTotal:       16000000 kB\nMemFree:         2000000 kB\nMemAvailable:    4000000 kB\n";
        let ratio = parse_proc_meminfo_ratio(meminfo).unwrap();
        assert!((ratio - 0.75).abs() < 1e-4);
    }
}
