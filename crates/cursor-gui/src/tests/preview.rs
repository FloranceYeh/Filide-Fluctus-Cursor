use super::*;
use cursor_core::{Config, CursorKind, MotionRegistry, ThemeVariant};
use cursor_render::{RigVectorRenderer, SceneAnimator};
use egui::{pos2, vec2, Event, PointerButton, Pos2};

fn button(pos: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    }
}

/// Exercise egui's real hit testing and the surrounding scroll area.
fn preview_frame(
    ctx: &egui::Context,
    preview: &mut PreviewInput,
    events: Vec<Event>,
) -> (CursorSnapshot, f32, egui::Rect) {
    let mut result = (CursorSnapshot::default(), 0.0, egui::Rect::NOTHING);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(480.0, 320.0))),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let response = preview_canvas_layout(ui);
                    result.2 = response.rect;
                    result.0 = preview.sample(&response, 0.016);
                    ui.set_min_height(1000.0);
                });
            result.1 = scroll.state.offset.y;
        });
    });
    result
}

#[test]
fn drag_is_captured_and_clamped_until_release() {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let mut step = |events| preview_frame(&ctx, &mut preview, events);
    let inside = pos2(50.0, 120.0);
    let outside = pos2(310.0, 100.0);
    step(vec![]);
    let (hover, _, _) = step(vec![Event::PointerMoved(inside)]);
    assert_eq!(hover.velocity, Vec2::ZERO);
    let (press, _, _) = step(vec![button(inside, PointerButton::Primary, true)]);
    assert!(press.buttons.left);
    assert_eq!(press.position, Vec2::ZERO);
    let (drag, _, _) = step(vec![Event::PointerMoved(pos2(60.0, 100.0))]);
    assert_eq!(drag.position, Vec2::new(20.0, -40.0));
    assert!(drag.velocity.y < -1000.0);
    let (edge, scroll, _) = step(vec![Event::PointerMoved(outside)]);
    assert_eq!(edge.position, Vec2::new(FRAME_SIZE as f32 * 0.5, -40.0));
    assert_eq!(scroll, 0.0);
    let (release, _, _) = step(vec![button(outside, PointerButton::Primary, false)]);
    assert!(!release.buttons.any());
    let (hover, _, _) = step(vec![Event::PointerMoved(inside)]);
    assert_eq!(hover.position, edge.position);
    assert_eq!(hover.velocity, Vec2::ZERO);
}

#[test]
fn wheel_is_local_including_the_smoothing_tail() {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let mut step = |events| preview_frame(&ctx, &mut preview, events);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, -1.0),
        modifiers: Default::default(),
    };
    step(vec![]);
    let (snap, scroll, _) = step(vec![Event::PointerMoved(pos2(60.0, 60.0)), wheel.clone()]);
    assert_eq!(snap.wheel_delta, -120);
    assert_eq!(scroll, 0.0);
    let (_, tail, _) = step(vec![Event::PointerMoved(pos2(300.0, 60.0))]);
    assert_eq!(tail, 0.0);
    let (outside, scroll, _) = step(vec![wheel]);
    assert_eq!(outside.wheel_delta, 0);
    assert!(scroll > 0.0);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn preview_texture_fills_the_visible_rounded_frame() -> Result<(), cursor_render::RenderError> {
    let mut app = SettingsApp::new("test-preview/config.json".into())?;
    let tokens = Md3Tokens::for_theme(app.config.theme, app.config.cursor_seed_color);
    let ctx = egui::Context::default();
    app.show_hotspot = true;
    app.preview_input.offset = Vec2::new(-CANVAS_SIZE * 0.5, 0.0);
    let output = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.preview_canvas(ui, tokens));
        });
    });
    let texture = app.preview_texture.as_ref().unwrap();
    assert_eq!(texture.size(), [FRAME_SIZE as usize; 2]);
    let rects: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => Some(rect),
            _ => None,
        })
        .collect();
    let image = rects
        .iter()
        .find(|r| {
            r.brush
                .as_ref()
                .is_some_and(|b| b.fill_texture_id == texture.id())
        })
        .unwrap();
    assert_eq!(image.rect.size(), vec2(182.0, 182.0));
    assert_eq!(image.corner_radius, egui::CornerRadius::same(16));
    let matches_image = |r: &&egui::epaint::RectShape| {
        r.rect == image.rect && r.corner_radius == image.corner_radius
    };
    assert!(rects
        .iter()
        .any(|r| matches_image(r) && r.fill == tokens.surface_container));
    assert!(rects
        .iter()
        .any(|r| matches_image(r) && r.stroke.color == tokens.outline_variant));
    let pixels = app.preview_renderer.frame_pixels();
    assert!(pixels
        .chunks_exact(4 * FRAME_SIZE as usize)
        .any(|row| row[3] != 0));
    Ok(())
}

#[test]
fn hotspot_reaches_all_four_edges_and_follows_the_rounded_corner() {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let mut step = |events| preview_frame(&ctx, &mut preview, events);
    let (_, _, canvas) = step(vec![]);
    let center = canvas.center();
    step(vec![Event::PointerMoved(center)]);
    step(vec![button(center, PointerButton::Primary, true)]);
    for edge in [
        canvas.left_center(),
        canvas.right_center(),
        canvas.center_top(),
        canvas.center_bottom(),
    ] {
        let (snap, _, _) = step(vec![Event::PointerMoved(edge)]);
        let offset = snap.position / PIXELS_PER_POINT;
        assert_eq!(center + vec2(offset.x, offset.y), edge);
    }
    let (snap, _, _) = step(vec![Event::PointerMoved(canvas.max)]);
    let offset = snap.position / PIXELS_PER_POINT;
    let pos = center + vec2(offset.x, offset.y);
    let distance = canvas.shrink(CORNER_RADIUS).distance_to_pos(pos);
    assert!((distance - CORNER_RADIUS).abs() < 0.001);
    assert!(pos.x > canvas.right() - 5.0 && pos.y > canvas.bottom() - 5.0);
}

#[test]
fn wheel_is_captured_in_the_outer_band_but_not_outside_the_corner() {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let (_, _, canvas) = preview_frame(&ctx, &mut preview, vec![]);
    let mut wheel_at = |pos| {
        preview_frame(
            &ctx,
            &mut preview,
            vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: vec2(0.0, -1.0),
                    modifiers: Default::default(),
                },
            ],
        )
    };
    let (inside, scroll, _) = wheel_at(canvas.left_center() + vec2(2.0, 0.0));
    assert_eq!(inside.wheel_delta, -120);
    assert_eq!(scroll, 0.0);
    let (outside, scroll, _) = wheel_at(canvas.min + vec2(2.0, 2.0));
    assert_eq!(outside.wheel_delta, 0);
    assert!(scroll > 0.0);
}

#[test]
fn short_clicks_render_feedback_for_all_three_buttons() -> Result<(), cursor_render::RenderError> {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let config = Config::default();
    let registry = MotionRegistry::with_builtin();
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    renderer.render_frame(CursorKind::Normal, &Default::default())?;
    let original = renderer.frame_pixels().to_vec();
    let pos = pos2(80.0, 60.0);
    preview_frame(&ctx, &mut preview, vec![Event::PointerMoved(pos)]);
    for key in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        let (snap, _, _) = preview_frame(
            &ctx,
            &mut preview,
            vec![button(pos, key, true), button(pos, key, false)],
        );
        let mut animator = SceneAnimator::new(&config, &registry);
        let frame = animator.step(&snap, 0.016, &config, &registry, &renderer);
        assert!(frame.active);
        renderer.render_frame(frame.kind, &frame.transform)?;
        assert!(renderer.frame_pixels() != original, "{key:?} click missing");
        assert!(!preview_frame(&ctx, &mut preview, vec![]).0.buttons.any());
    }
    Ok(())
}

#[test]
fn preview_drag_drives_extra_trail_and_cancels_long_press() -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let mut preview = PreviewInput::default();
    let mut config = Config::default();
    config.gestures.long_press_enabled_left = true;
    config.gestures.double_click_enabled_left = true;
    let mut registry = MotionRegistry::with_builtin();
    let mut extra = cursor_core::MotionPack::from_json_str(include_str!(
        "../../../../assets/packs/fluctus-extra.ffmpack"
    ))
    .map_err(anyhow::Error::msg)?;
    if let Some(pin) = extra.motions.iter_mut().find(|m| m.id == "extra-pin") {
        pin.playback = Some(cursor_core::PlaybackSpec {
            hold: cursor_core::PlaybackHold::End,
            ..Default::default()
        });
    }
    registry.register_pack(extra);
    for (slot, id) in [
        ("move", "extra-comet"),
        ("click_left", "extra-snap"),
        ("double_click_left", "extra-flip"),
        ("long_press_left", "extra-pin"),
    ] {
        config.motion_bindings.insert(slot.into(), id.into());
    }
    let renderer = RigVectorRenderer::new(FRAME_SIZE, FRAME_SIZE, ThemeVariant::Light)?;
    let mut animator = SceneAnimator::new(&config, &registry);
    let mut time = 0.0;
    let mut step = |events| {
        let (mut snap, _, _) = preview_frame(&ctx, &mut preview, events);
        time += 0.016;
        snap.timestamp_sec = time;
        let frame = animator.step(&snap, 0.016, &config, &registry, &renderer);
        (frame.transform.motion_sample, frame.transform.trail.len())
    };
    let pos = pos2(70.0, 70.0);
    let press = button(pos, PointerButton::Primary, true);
    let release = button(pos, PointerButton::Primary, false);
    step(vec![Event::PointerMoved(pos)]);
    assert!(step(vec![press.clone()]).0.rotate_deg < 0.0);
    let (moving, points) = step(vec![Event::PointerMoved(pos2(110.0, 70.0))]);
    assert!(moving.dot_morph > 0.0 && points >= 2);
    for _ in 0..50 {
        step(vec![]);
    }
    assert!(step(vec![]).0.is_neutral());
    step(vec![release.clone()]);
    step(vec![press.clone()]);
    step(vec![release.clone()]);
    let double = step(vec![press]).0;
    assert_eq!(double.rotate_deg, 0.0);
    assert!(double.scale_across < 1.0);
    for _ in 0..50 {
        step(vec![]);
    }
    assert!(step(vec![]).0.scale_along > 1.1);
    assert!(step(vec![release]).0.is_neutral());
    Ok(())
}
