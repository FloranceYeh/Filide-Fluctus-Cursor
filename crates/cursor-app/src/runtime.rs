use anyhow::Result;
use cursor_core::{
    Config, CursorDisplayMode, FramePacer, PaceMode, PointerFinder, Spring1D, VisualInertia,
    resolve_display_mode,
};
use cursor_platform_win::shell_guard::ShellGuard;
use cursor_platform_win::timer::HighResTimerGuard;
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{CursorRenderer, D2DRenderer, FrameTransform};

use crate::tray::TrayController;

pub struct AppRuntime {
    config: Config,
    tracker: CursorTracker,
    shell_guard: ShellGuard,
    timer: HighResTimerGuard,
    pacer: FramePacer,
    inertia: VisualInertia,
    press_spring: Spring1D,
    finder: PointerFinder,
    renderer: D2DRenderer,
    tray: TrayController,
}

impl AppRuntime {
    pub fn new(config: Config) -> Self {
        let pacer = FramePacer::new(config.idle_sleep_after_ms);
        let finder = PointerFinder::new(
            config.finder.window_ms as f64 / 1000.0,
            config.finder.required_reversals,
        );
        Self {
            config,
            tracker: CursorTracker::new(),
            shell_guard: ShellGuard::new(),
            timer: HighResTimerGuard::default(),
            pacer,
            inertia: VisualInertia::default(),
            press_spring: Spring1D::new(1.0),
            finder,
            renderer: D2DRenderer::new(),
            tray: TrayController::default(),
        }
    }

    pub fn step(&mut self, now_sec: f64, dt: f32) -> Result<()> {
        let snap = self.tracker.sample(now_sec)?;
        let mut ctx = self.shell_guard.inspect_under_pointer(!self.tray.is_paused());
        ctx.cursor_kind = snap.kind;
        let mode = resolve_display_mode(ctx);

        let lag = if self.config.inertia.enabled {
            self.inertia
                .step(snap.velocity, dt, self.config.inertia.response_speed)
        } else {
            self.inertia.reset();
            Default::default()
        };
        let drag_offset = self
            .inertia
            .resolve_drag_offset(self.config.inertia.strength, self.config.inertia.max_drag_px);

        let target_press = if snap.buttons.left { 0.92 } else { 1.0 };
        let press_scale = self.press_spring.step(target_press, dt, 30.0, 0.72);
        let finder_scale = self.finder.update(
            snap.position,
            now_sec,
            self.config.finder.max_scale,
            self.config.finder.enabled,
        );

        let has_activity = snap.velocity.length_squared() > 1.0
            || lag.length_squared() > 1e-5
            || !self.press_spring.is_settled(1.0, 0.005)
            || finder_scale > 1.01;

        let pace = self.pacer.update(now_sec, has_activity, self.tray.is_paused());
        self.timer.set_active(pace == PaceMode::Active);

        if mode == CursorDisplayMode::DynamicOverlay && pace != PaceMode::Paused {
            let transform = FrameTransform {
                drag_offset,
                scale: press_scale * finder_scale,
                ..Default::default()
            };
            self.renderer.render_frame(snap.kind, &transform)?;
        }

        Ok(())
    }
}
