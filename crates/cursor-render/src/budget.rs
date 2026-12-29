//! Performance budgets, tight dirty-rectangle calculation, and cross-platform
//! degradation policies for consistent low-overhead cursor rendering.

/// Axis-aligned pixel rectangle in surface coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DirtyRect {
    /// Returns the total pixel area covered by this rectangle.
    #[inline]
    pub const fn area(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Returns true if the rectangle covers zero pixels.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Returns the smallest rectangle enclosing both `self` and `other`.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = self
            .x
            .saturating_add(self.width)
            .max(other.x.saturating_add(other.width));
        let max_y = self
            .y
            .saturating_add(self.height)
            .max(other.y.saturating_add(other.height));
        Self {
            x: min_x,
            y: min_y,
            width: max_x.saturating_sub(min_x),
            height: max_y.saturating_sub(min_y),
        }
    }

    /// Clamps this rectangle to fit within `[0, surface_w) x [0, surface_h)`.
    pub fn clamp_to(self, surface_w: u32, surface_h: u32) -> Self {
        let x = self.x.min(surface_w);
        let y = self.y.min(surface_h);
        let width = self.width.min(surface_w.saturating_sub(x));
        let height = self.height.min(surface_h.saturating_sub(y));
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Computes the tight bounding rectangle of non-transparent pixels in a
/// tightly packed RGBA8 buffer, optionally unioned with the previous frame's
/// dirty rectangle so stale pixels are cleared on upload.
pub fn compute_alpha_dirty_rect(
    rgba: &[u8],
    width: u32,
    height: u32,
    prev_rect: Option<DirtyRect>,
) -> Option<DirtyRect> {
    let expected_len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if rgba.len() < expected_len {
        return prev_rect.map(|r| r.clamp_to(width, height));
    }

    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..height {
        let row_offset = (y as usize) * (width as usize) * 4;
        for x in 0..width {
            let alpha = rgba[row_offset + (x as usize) * 4 + 3];
            if alpha != 0 {
                if !found {
                    min_x = x;
                    min_y = y;
                    max_x = x;
                    max_y = y;
                    found = true;
                } else {
                    if x < min_x {
                        min_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                }
            }
        }
    }

    let current = if found {
        Some(DirtyRect {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        })
    } else {
        None
    };

    match (current, prev_rect.map(|r| r.clamp_to(width, height))) {
        (Some(cur), Some(prev)) => Some(cur.union(prev)),
        (Some(cur), None) => Some(cur),
        (None, Some(prev)) if !prev.is_empty() => Some(prev),
        _ => None,
    }
}

/// Canonical monitoring scenarios for motion-engine performance budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetScenario {
    /// Cursor stationary with no active animations.
    Idle,
    /// Continuous pointer movement with inertia / trail active.
    MoveOnly,
    /// Vector outline morphing between two cursor roles.
    PathMorph,
    /// Vector outline rendering with pixel invert mask active.
    PathInvert,
}

/// Quantitative resource limits for a given [`BudgetScenario`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameBudget {
    pub max_frame_cpu_us: u64,
    pub max_dirty_area_px: u64,
    pub max_idle_wakeups_per_sec: u32,
    pub max_cache_bytes: u64,
}

impl BudgetScenario {
    /// Returns the default target budget for this scenario.
    pub const fn default_budget(self) -> FrameBudget {
        match self {
            Self::Idle => FrameBudget {
                max_frame_cpu_us: 250,
                max_dirty_area_px: 0,
                max_idle_wakeups_per_sec: 1,
                max_cache_bytes: 16 * 1024 * 1024,
            },
            Self::MoveOnly => FrameBudget {
                max_frame_cpu_us: 2_500,
                max_dirty_area_px: 128 * 128,
                max_idle_wakeups_per_sec: 2,
                max_cache_bytes: 24 * 1024 * 1024,
            },
            Self::PathMorph => FrameBudget {
                max_frame_cpu_us: 6_000,
                max_dirty_area_px: 192 * 192,
                max_idle_wakeups_per_sec: 2,
                max_cache_bytes: 32 * 1024 * 1024,
            },
            Self::PathInvert => FrameBudget {
                max_frame_cpu_us: 8_000,
                max_dirty_area_px: 192 * 192,
                max_idle_wakeups_per_sec: 2,
                max_cache_bytes: 32 * 1024 * 1024,
            },
        }
    }
}

/// Single frame sample recorded by [`FrameBudgetTracker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSample {
    pub cpu_us: u64,
    pub dirty_area_px: u64,
    pub idle_wakeups_per_sec: u32,
    pub cache_bytes: u64,
}

/// Result of comparing observed frame metrics against a [`FrameBudget`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetReport {
    pub scenario: BudgetScenario,
    pub within_budget: bool,
    pub peak_cpu_us: u64,
    pub peak_dirty_area_px: u64,
    pub peak_idle_wakeups_per_sec: u32,
    pub peak_cache_bytes: u64,
    pub violations: Vec<String>,
}

/// Tracks peak frame metrics for regression monitoring across scenarios.
#[derive(Debug, Default, Clone)]
pub struct FrameBudgetTracker {
    peak_cpu_us: u64,
    peak_dirty_area_px: u64,
    peak_idle_wakeups_per_sec: u32,
    peak_cache_bytes: u64,
    frame_count: u64,
}

impl FrameBudgetTracker {
    /// Records one frame sample.
    pub fn record_frame(&mut self, sample: FrameSample) {
        self.peak_cpu_us = self.peak_cpu_us.max(sample.cpu_us);
        self.peak_dirty_area_px = self.peak_dirty_area_px.max(sample.dirty_area_px);
        self.peak_idle_wakeups_per_sec = self
            .peak_idle_wakeups_per_sec
            .max(sample.idle_wakeups_per_sec);
        self.peak_cache_bytes = self.peak_cache_bytes.max(sample.cache_bytes);
        self.frame_count = self.frame_count.saturating_add(1);
    }

    /// Number of recorded samples.
    pub const fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Evaluates recorded peak metrics against `budget`.
    pub fn evaluate(&self, scenario: BudgetScenario, budget: FrameBudget) -> BudgetReport {
        let mut violations = Vec::new();
        if self.peak_cpu_us > budget.max_frame_cpu_us {
            violations.push(format!(
                "cpu {}us > {}us",
                self.peak_cpu_us, budget.max_frame_cpu_us
            ));
        }
        if self.peak_dirty_area_px > budget.max_dirty_area_px {
            violations.push(format!(
                "dirty_area {}px > {}px",
                self.peak_dirty_area_px, budget.max_dirty_area_px
            ));
        }
        if self.peak_idle_wakeups_per_sec > budget.max_idle_wakeups_per_sec {
            violations.push(format!(
                "idle_wakeups {} > {}",
                self.peak_idle_wakeups_per_sec, budget.max_idle_wakeups_per_sec
            ));
        }
        if self.peak_cache_bytes > budget.max_cache_bytes {
            violations.push(format!(
                "cache {}B > {}B",
                self.peak_cache_bytes, budget.max_cache_bytes
            ));
        }
        BudgetReport {
            scenario,
            within_budget: violations.is_empty(),
            peak_cpu_us: self.peak_cpu_us,
            peak_dirty_area_px: self.peak_dirty_area_px,
            peak_idle_wakeups_per_sec: self.peak_idle_wakeups_per_sec,
            peak_cache_bytes: self.peak_cache_bytes,
            violations,
        }
    }
}

/// Platform backend capabilities used to derive a consistent degradation plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatformCapabilitiesHint {
    pub supports_pixel_invert: bool,
    pub display_refresh_hz: f32,
    pub is_remote_session: bool,
}

/// Graceful degradation decisions shared by Windows, macOS, and Linux engines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatformDegradationPolicy {
    pub allow_pixel_invert: bool,
    pub allow_supersample_2x: bool,
    pub allow_particle_effects: bool,
    pub target_fps_cap: f32,
    pub static_fallback_recommended: bool,
}

impl PlatformDegradationPolicy {
    /// Derives a predictable degradation policy from runtime platform hints.
    pub fn from_capabilities(hint: PlatformCapabilitiesHint) -> Self {
        if hint.is_remote_session {
            return Self {
                allow_pixel_invert: false,
                allow_supersample_2x: false,
                allow_particle_effects: false,
                target_fps_cap: 30.0,
                static_fallback_recommended: true,
            };
        }
        let hz = if hint.display_refresh_hz.is_finite() && hint.display_refresh_hz > 0.0 {
            hint.display_refresh_hz
        } else {
            60.0
        };
        let low_refresh = hz < 50.0;
        Self {
            allow_pixel_invert: hint.supports_pixel_invert,
            allow_supersample_2x: !low_refresh,
            allow_particle_effects: !low_refresh,
            target_fps_cap: hz.clamp(15.0, 240.0),
            static_fallback_recommended: false,
        }
    }
}

#[cfg(test)]
#[path = "tests/budget.rs"]
mod tests;
