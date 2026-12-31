//! World-space transparent FX overlay planning, damage-rect coalescing, and fullscreen suspension.
//!
//! Decouples large trails, ripples, and particle bursts from the small hotspot cursor window so
//! platform backends (Windows DirectComposition `Present1`, macOS `CAMetalLayer`, Linux Wayland
//! `wl_surface_damage_buffer`) can present only changed regions and hide completely when idle.

/// Default upper bound on per-frame damage rectangles passed to a compositor.
pub const MAX_DAMAGE_RECTS: usize = 8;

/// Axis-aligned rectangle in physical screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl ScreenRect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width as i32)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height as i32)
    }

    pub fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// Expands the rectangle on all four sides by `pad` pixels (clamped to `>= 0`).
    pub fn padded(&self, pad: i32) -> Self {
        if self.is_empty() || pad <= 0 {
            return *self;
        }
        let p = pad as u32;
        Self {
            x: self.x.saturating_sub(pad),
            y: self.y.saturating_sub(pad),
            width: self.width.saturating_add(p.saturating_mul(2)),
            height: self.height.saturating_add(p.saturating_mul(2)),
        }
    }

    /// Returns `true` when `self` and `other` overlap or touch edges.
    pub fn intersects_or_touches(&self, other: &Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.x <= other.right()
            && other.x <= self.right()
            && self.y <= other.bottom()
            && other.y <= self.bottom()
    }

    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Self {
            x: left,
            y: top,
            width: right.saturating_sub(left).max(0) as u32,
            height: bottom.saturating_sub(top).max(0) as u32,
        }
    }

    /// Intersects `self` with `bounds`, returning `None` if nothing remains inside.
    pub fn clamp_to(&self, bounds: &Self) -> Option<Self> {
        if self.is_empty() || bounds.is_empty() {
            return None;
        }
        let left = self.x.max(bounds.x);
        let top = self.y.max(bounds.y);
        let right = self.right().min(bounds.right());
        let bottom = self.bottom().min(bounds.bottom());
        if right <= left || bottom <= top {
            return None;
        }
        Some(Self {
            x: left,
            y: top,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        })
    }
}

/// Merges overlapping/touching damage rectangles and caps the list length to `max_rects`.
pub fn coalesce_damage_rects(rects: &[ScreenRect], max_rects: usize) -> Vec<ScreenRect> {
    let cap = max_rects.max(1);
    let mut out: Vec<ScreenRect> = rects.iter().copied().filter(|r| !r.is_empty()).collect();

    // Iteratively merge any overlapping or touching pair.
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..out.len() {
            for j in (i + 1)..out.len() {
                if out[i].intersects_or_touches(&out[j]) {
                    out[i] = out[i].union(&out[j]);
                    out.swap_remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }

    // If still above the compositor cap, fold the pair with the smallest added bounding area.
    while out.len() > cap {
        let mut best_pair = (0usize, 1usize);
        let mut best_waste = u64::MAX;
        for i in 0..out.len() {
            for j in (i + 1)..out.len() {
                let u = out[i].union(&out[j]);
                let waste = u.area().saturating_sub(out[i].area() + out[j].area());
                if waste < best_waste {
                    best_waste = waste;
                    best_pair = (i, j);
                }
            }
        }
        let (i, j) = best_pair;
        out[i] = out[i].union(&out[j]);
        out.swap_remove(j);
    }

    out
}

/// Runtime policy for the dedicated world-space transparent FX overlay layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxLayerPolicy {
    /// Hide the FX overlay after this many seconds with no active effects or damage.
    pub idle_hide_after_sec: f64,
    /// Suspend FX presentation while a fullscreen app/game is active to preserve MPO/FLIP.
    pub pause_on_fullscreen: bool,
    /// Safety margin (pixels) added around each active effect rect before clamping.
    pub damage_padding_px: i32,
    /// Maximum number of damage rects emitted per frame.
    pub max_damage_rects: usize,
}

impl Default for FxLayerPolicy {
    fn default() -> Self {
        Self {
            idle_hide_after_sec: 0.35,
            pause_on_fullscreen: true,
            damage_padding_px: 4,
            max_damage_rects: MAX_DAMAGE_RECTS,
        }
    }
}

/// Per-frame instruction produced by [`FxLayerPlanner`] for the platform FX backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FxFramePlan {
    /// Present the world-space FX surface on `monitor`, redrawing/uploading only `damage_rects`.
    Active {
        monitor: ScreenRect,
        damage_rects: Vec<ScreenRect>,
    },
    /// No active effects remain and previous damage has been cleared; hide or stop committing.
    IdleHide,
    /// Fullscreen game/video detected under `pause_on_fullscreen`; yield compositor resources.
    SuspendedFullscreen,
}

/// Stateful planner managing damage history, idle hiding, and fullscreen suspension.
#[derive(Debug, Clone, Default)]
pub struct FxLayerPlanner {
    policy: FxLayerPolicy,
    prev_damage: Vec<ScreenRect>,
    last_active_sec: Option<f64>,
    last_monitor: Option<ScreenRect>,
}

impl FxLayerPlanner {
    pub fn new(policy: FxLayerPolicy) -> Self {
        Self {
            policy,
            prev_damage: Vec::new(),
            last_active_sec: None,
            last_monitor: None,
        }
    }

    pub fn policy(&self) -> FxLayerPolicy {
        self.policy
    }

    pub fn set_policy(&mut self, policy: FxLayerPolicy) {
        self.policy = policy;
    }

    /// Resets cached damage history (call when changing monitors or recreating the swapchain).
    pub fn reset(&mut self) {
        self.prev_damage.clear();
        self.last_active_sec = None;
        self.last_monitor = None;
    }

    /// Plans the next FX overlay frame for `monitor` at `now_sec`.
    pub fn plan_frame(
        &mut self,
        now_sec: f64,
        monitor: ScreenRect,
        active_effect_rects: &[ScreenRect],
        fullscreen_active: bool,
    ) -> FxFramePlan {
        if self.policy.pause_on_fullscreen && fullscreen_active {
            self.prev_damage.clear();
            return FxFramePlan::SuspendedFullscreen;
        }

        if self.last_monitor != Some(monitor) {
            self.prev_damage.clear();
            self.last_monitor = Some(monitor);
        }

        let current: Vec<ScreenRect> = active_effect_rects
            .iter()
            .filter_map(|r| r.padded(self.policy.damage_padding_px).clamp_to(&monitor))
            .collect();

        if !current.is_empty() {
            self.last_active_sec = Some(now_sec);
            let mut combined = self.prev_damage.clone();
            combined.extend_from_slice(&current);
            let damage_rects = coalesce_damage_rects(&combined, self.policy.max_damage_rects);
            self.prev_damage = current;
            return FxFramePlan::Active {
                monitor,
                damage_rects,
            };
        }

        // Flush previous frame's damage once so no stale trail pixels remain on screen.
        if !self.prev_damage.is_empty() {
            let flush = coalesce_damage_rects(&self.prev_damage, self.policy.max_damage_rects);
            self.prev_damage.clear();
            return FxFramePlan::Active {
                monitor,
                damage_rects: flush,
            };
        }

        if let Some(last) = self.last_active_sec {
            if now_sec >= last && now_sec - last < self.policy.idle_hide_after_sec {
                return FxFramePlan::Active {
                    monitor,
                    damage_rects: Vec::new(),
                };
            }
        }

        FxFramePlan::IdleHide
    }
}

#[cfg(test)]
#[path = "tests/fx_layer.rs"]
mod tests;
