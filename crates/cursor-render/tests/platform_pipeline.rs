//! Exercises the same animation/rendering path used by native cursor runtimes.
use std::collections::HashSet;

use cursor_core::{
    Config, CursorKind, CursorPack, CursorSnapshot, MotionPack, MotionRegistry, ThemeVariant,
};
use cursor_platform::{CursorFrame, CursorInput, CursorPresenter, ServiceError};
use cursor_render::{CursorRenderer, RigVectorRenderer, SceneAnimator};
use glam::Vec2;

#[derive(Debug, Default)]
struct RecordedInput {
    tick: usize,
}

impl CursorInput for RecordedInput {
    type Error = ServiceError;
    fn sample_cursor(&mut self, now_sec: f64) -> Result<CursorSnapshot, Self::Error> {
        let tick = self.tick;
        self.tick += 1;
        let moving = tick < 60;
        let mut snap = CursorSnapshot {
            timestamp_sec: now_sec,
            position: Vec2::new(-100.0 + tick.min(60) as f32 * 2.0, 50.0),
            velocity: if moving {
                Vec2::new(240.0, 0.0)
            } else {
                Vec2::ZERO
            },
            kind: if tick < 70 {
                CursorKind::Normal
            } else {
                CursorKind::Text
            },
            wheel_delta: if tick == 40 { 120 } else { 0 },
            ..Default::default()
        };
        snap.buttons.left = (10..30).contains(&tick);
        Ok(snap)
    }
}

#[derive(Debug, Default)]
struct MemoryPresenter {
    frames: usize,
    images: HashSet<Vec<u8>>,
    position: (f64, f64),
}

impl CursorPresenter for MemoryPresenter {
    type Error = ServiceError;
    fn present_cursor(&mut self, frame: CursorFrame<'_>) -> Result<(), Self::Error> {
        frame.validate()?;
        assert!(frame.pixels.chunks_exact(4).any(|rgba| rgba[3] > 0));
        // tiny-skia produces premultiplied RGBA8.
        assert!(frame
            .pixels
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|c| *c <= p[3])));
        self.frames += 1;
        self.images.insert(frame.pixels.to_vec());
        self.position = frame.position;
        Ok(())
    }
}

#[test]
fn packs_input_animation_render_and_presentation_work_without_native_apis(
) -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::default();
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(MotionPack::from_json_str(include_str!(
        "../../../assets/packs/fluctus-extra.ffmpack"
    ))?);
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    renderer.set_pack(CursorPack::from_json_str(include_str!(
        "../../../assets/packs/filide-cursor.ffcpack"
    ))?);
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut input = RecordedInput::default();
    let mut coordinates = cursor_core::MotionCoordinates::default();
    let mut presenter = MemoryPresenter::default();
    let mut last_kind = CursorKind::Normal;
    let mut active_ticks = 0;
    for tick in 0..180 {
        let snap = input.sample_cursor(tick as f64 / 120.0)?;
        let motion = coordinates.normalize(&snap, cursor_core::CoordinateScale::ONE);
        let frame = scene.step(&motion, 1.0 / 120.0, &config, &registry, &renderer);
        last_kind = frame.kind;
        active_ticks += usize::from(frame.active);
        renderer.render_frame(frame.kind, &frame.transform)?;
        let (width, height) = renderer.frame_size();
        presenter.present_cursor(CursorFrame {
            width,
            height,
            pixels: renderer.frame_pixels(),
            position: (snap.position.x as f64, snap.position.y as f64),
            late_latch: !frame.transform.needs_sampled_anchor(),
        })?;
    }
    assert_eq!(presenter.frames, 180);
    assert_eq!(last_kind, CursorKind::Text);
    assert_eq!(presenter.position, (20.0, 50.0));
    assert!(active_ticks > 10);
    assert!(
        presenter.images.len() > 20,
        "input-driven animation must produce distinct frames"
    );
    scene.reset_pointer();
    scene.reset_finder(&config);
    scene.reset_transition(CursorKind::Text);
    scene.configure(&config, &registry);
    Ok(())
}
