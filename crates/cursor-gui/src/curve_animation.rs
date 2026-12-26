//! Compact, on-demand cursor preview paired with the existing response-curve controls.
use crate::md3_theme::Md3Tokens;
use cursor_core::{
    ButtonAction, CursorKind, InertiaConfig, MotionCurve, MotionStyle, ScrollAnimConfig,
    ScrollSpinner, Spring1D, ThemeVariant, TransitionAnimator, TransitionConfig, VisualInertia,
};
use cursor_render::{CursorRenderer, FrameTransform, RigVectorRenderer};
use eframe::egui::{self, ColorImage, CornerRadius, Stroke};
use std::collections::HashMap;
use std::time::Duration;

const SIDE: usize = 96;
const HZ: f64 = 30.0;
const RUN: f64 = 1.6;
const CYCLE: f64 = 2.1;
const POSES: usize = (RUN * HZ) as usize + 1;

#[derive(Debug, Clone)]
pub enum Demo {
    Move(InertiaConfig),
    Switch(TransitionConfig),
    Click {
        curve: MotionCurve,
        action: ButtonAction,
        strength: f32,
        rebound: f32,
    },
    Scroll(ScrollAnimConfig),
    Response(MotionCurve),
}

impl Demo {
    fn description(&self) -> &'static str {
        match self {
            Self::Move(_) => "移动与停止",
            Self::Switch(_) => "状态切换",
            Self::Click { .. } => "按下与回弹",
            Self::Scroll(_) => "滚动响应",
            Self::Response(_) => "参数曲线演示",
        }
    }

    // Evaluate the same runtime simulation at fixed 120 Hz steps, independent of GUI paint rate.
    fn pose(
        &self,
        seconds: f64,
        renderer: &RigVectorRenderer,
    ) -> (CursorKind, FrameTransform<'static>, f32) {
        let step = 1. / 120.;
        let frames = (seconds / step as f64).round().min(240.) as usize;
        let mut t = FrameTransform::default();
        t.time_sec = seconds;
        match self {
            Self::Move(cfg) => {
                let mut inertia = VisualInertia::default();
                let (omega, damping) = cfg.curve.spring_tuning();
                let mut angle = 0f32;
                let mut angle_vel = 0f32;
                let front = -renderer.cursor_rig(CursorKind::Normal).axis;
                let rest_ang = front.y.atan2(front.x);
                let target_angle = -rest_ang;
                for i in 0..frames {
                    let moving = i < 48;
                    let mut vel = FrameTransform::default().drag_offset;
                    if moving {
                        vel.x = 850.;
                    }
                    inertia.step_tuned(vel, step, cfg.response_speed * omega, damping);
                    if cfg.style == MotionStyle::FollowHeading {
                        let target = if moving {
                            target_angle
                        } else if cfg.heading_hold {
                            angle
                        } else {
                            0.
                        };
                        let diff = (target - angle + std::f32::consts::PI)
                            .rem_euclid(std::f32::consts::TAU)
                            - std::f32::consts::PI;
                        let w = (cfg.response_speed * omega).clamp(4., 32.);
                        angle_vel += (diff * w * w - angle_vel * 2. * damping * w) * step;
                        angle += angle_vel * step;
                    }
                }
                t.drag_offset = inertia.resolve_drag_offset(cfg.strength, cfg.max_drag_px);
                t.motion_style = cfg.style;
                t.angle_rad = angle;
                (
                    CursorKind::Normal,
                    t,
                    ((seconds / 0.4).min(1.) as f32 - 0.5) * 30.,
                )
            }
            Self::Switch(cfg) => {
                // Use the author's shared bound transition animator, including custom-pack centers,
                // synchronized center mode, and the full configurable hotspot-return phase.
                let mut cfg = cfg.clone();
                cfg.enabled = true;
                let config = cursor_core::Config {
                    transition: cfg,
                    ..Default::default()
                };
                static BUILTIN: std::sync::OnceLock<cursor_core::MotionRegistry> =
                    std::sync::OnceLock::new();
                let registry = BUILTIN.get_or_init(cursor_core::MotionRegistry::with_builtin);
                let center = |k| renderer.center_offset(k, 0.0);
                let mut animator = TransitionAnimator::new(CursorKind::Normal);
                let mut tr =
                    animator.update_bound(CursorKind::Normal, 0., &config, registry, center);
                for i in 0..frames {
                    let kind = if i < 16 {
                        CursorKind::Normal
                    } else {
                        CursorKind::Text
                    };
                    tr = animator.update_bound(kind, step, &config, registry, center);
                }
                (tr.kind, t.with_transition(tr), 0.)
            }
            Self::Click {
                curve,
                action,
                strength,
                rebound,
            } => {
                let (omega, damp) = curve.spring_tuning();
                let mut spring = Spring1D::new(0.);
                for i in 0..frames {
                    let held = (14..39).contains(&i);
                    spring.step(
                        f32::from(held),
                        step,
                        30. * omega,
                        (damp - rebound.clamp(0., 4.) * 0.1).clamp(0.32, 1.),
                    );
                }
                let value = spring.value * strength.clamp(0., 2.);
                match action {
                    ButtonAction::Primary => t.primary_press = value,
                    ButtonAction::Squeeze => t.squeeze_press = value,
                    ButtonAction::Secondary => t.secondary_press = value,
                    ButtonAction::RotateTap => t.rotate_tap_press = value,
                    ButtonAction::None => {}
                }
                (CursorKind::Normal, t, 0.)
            }
            Self::Scroll(cfg) => {
                let mut cfg = cfg.clone();
                cfg.enabled = true;
                let mut spinner = ScrollSpinner::default();
                for i in 0..frames {
                    if i == 14 {
                        spinner.impulse(120, &cfg);
                    }
                    spinner.step_with_return(step, &cfg, i > 48 && cfg.auto_return);
                }
                t.angle_rad = spinner.angle_rad();
                (CursorKind::Normal, t, 0.)
            }
            Self::Response(curve) => {
                // External schema curves do not necessarily control spring/shape channels.
                // Show the exact analytical easing as a response demonstration, not a fake pack.
                let u = ((seconds - 0.10) / 0.8).clamp(0., 1.) as f32;
                let y = curve.easing().sample(u);
                (CursorKind::Normal, t, (y - 0.5) * 36.)
            }
        }
    }
}

#[derive(Clone)]
struct Tile {
    signature: String,
    start: f64,
    seen: u64,
    frame: i32,
    texture: Option<egui::TextureHandle>,
    offset: f32,
    poses: Vec<Option<(CursorKind, FrameTransform<'static>, f32)>>,
}
#[derive(Clone, Default)]
struct Tiles(HashMap<egui::Id, Tile>);
fn cache_id() -> egui::Id {
    egui::Id::new("response_curve_preview_cache")
}

fn window_visible(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        let v = i.viewport();
        !v.minimized.unwrap_or(false)
            && !v.close_requested()
            && v.inner_rect.map_or(true, |r| r.is_positive())
    })
}

/// Only visible cards render. Keep all visible entries; expired or minimized views release textures.
pub fn prune(ctx: &egui::Context) {
    let pass = ctx.cumulative_pass_nr();
    let visible = window_visible(ctx);
    ctx.data_mut(|d| {
        if visible {
            d.get_temp_mut_or_default::<Tiles>(cache_id())
                .0
                .retain(|_, v| pass.saturating_sub(v.seen) <= 1);
        } else {
            d.remove::<Tiles>(cache_id());
        }
    });
}

pub fn show(
    ui: &mut egui::Ui,
    id: &str,
    demo: Demo,
    renderer: &mut RigVectorRenderer,
    theme: ThemeVariant,
    seed: [u8; 3],
    tokens: Md3Tokens,
) {
    let width = ui.available_width().clamp(80., 290.);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 68.), egui::Sense::click());
    if !ui.is_rect_visible(rect) || !window_visible(ui.ctx()) {
        return;
    }
    let now = ui.input(|i| i.time);
    let pass = ui.ctx().cumulative_pass_nr();
    let id = ui.id().with(id).with("cursor-animation");
    let signature = format!("{demo:?}:{theme:?}:{seed:?}:{}", renderer.pack_revision());
    let mut all = ui
        .ctx()
        .data_mut(|d| d.remove_temp::<Tiles>(cache_id()))
        .unwrap_or_default();
    let tile = all.0.entry(id).or_insert_with(|| Tile {
        signature: signature.clone(),
        start: now,
        seen: pass,
        frame: -1,
        texture: None,
        offset: 0.,
        poses: vec![None; POSES],
    });
    // Reuse the sampled trajectory on subsequent loops; reset it only if appearance/motion changed.
    if tile.signature != signature {
        tile.signature = signature;
        tile.poses.fill(None);
        tile.start = now;
        tile.frame = -1;
    } else if response.clicked() {
        tile.start = now;
        tile.frame = -1;
    }
    tile.seen = pass;
    // Keep the actual demonstration unchanged, pause briefly at the end and hide its restart
    // with a short preview-only fade. No texture uploads during the held/fading final pose.
    let phase = (now - tile.start).max(0.).rem_euclid(CYCLE);
    let frame = (phase.min(RUN) * HZ) as i32;
    let fade = if phase < 0.12 {
        (phase / 0.12) as f32
    } else if phase > RUN + 0.16 {
        ((CYCLE - phase - 0.12) / 0.22).clamp(0., 1.) as f32
    } else {
        1.
    };
    let alpha = (fade * 255.0).round() as u8;
    if frame != tile.frame || tile.texture.is_none() {
        renderer.set_theme(theme);
        renderer.set_seed_color(seed);
        renderer.set_base_scale(1.32);
        let (kind, pose, offset) = *tile.poses[frame as usize]
            .get_or_insert_with(|| demo.pose(frame as f64 / HZ, renderer));
        if renderer.render_frame(kind, &pose).is_ok() {
            let (w, h) = renderer.frame_size();
            // Reuse the actual preview renderer (including selected packs), upload only a center tile.
            // 96x96 is a magnified logical demonstration; presentation is fully independent of desktop.
            if w as usize >= SIDE && h as usize >= SIDE {
                let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
                let left = (w as usize - SIDE) / 2;
                let top = (h as usize - SIDE) / 2;
                for y in top..top + SIDE {
                    let i = (y * w as usize + left) * 4;
                    rgba.extend_from_slice(&renderer.frame_pixels()[i..i + SIDE * 4]);
                }
                let image = ColorImage::from_rgba_premultiplied([SIDE, SIDE], &rgba);
                if let Some(tex) = tile.texture.as_mut() {
                    tex.set(image, egui::TextureOptions::LINEAR);
                } else {
                    tile.texture = Some(ui.ctx().load_texture(
                        format!("curve-{id:?}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                tile.frame = frame;
                tile.offset = offset;
            }
        }
    }
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, CornerRadius::same(14), tokens.surface_container);
    p.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );
    let area = egui::Rect::from_min_size(
        rect.min + egui::vec2(4., 4.),
        egui::vec2(100f32.min(rect.width() - 8.), 60.),
    );
    let ctr = area.center() + egui::vec2(tile.offset, 0.);
    p.line_segment(
        [area.left_center(), area.right_center()],
        Stroke::new(1_f32, tokens.outline_variant),
    );
    if let Some(tex) = &tile.texture {
        let img = egui::Rect::from_center_size(ctr, egui::vec2(68., 68.));
        p.with_clip_rect(area).image(
            tex.id(),
            img,
            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
            egui::Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha),
        );
    }
    if rect.width() > 160. {
        let x = area.right() + 8.;
        p.text(
            egui::pos2(x, rect.top() + 13.),
            egui::Align2::LEFT_TOP,
            demo.description(),
            egui::FontId::proportional(12.5),
            tokens.on_surface,
        );
        p.text(
            egui::pos2(x, rect.top() + 35.),
            egui::Align2::LEFT_TOP,
            "自动循环 · 点击重播",
            egui::FontId::proportional(11.),
            tokens.on_surface_variant,
        );
    }
    let _ = response.on_hover_text("点击重播曲线动画");
    ui.ctx().request_repaint_after(Duration::from_millis(33));
    ui.ctx().data_mut(|d| d.insert_temp(cache_id(), all));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_card_loops_after_slow_ui_refresh() {
        let ctx = egui::Context::default();
        let mut r = RigVectorRenderer::new(320, 320, ThemeVariant::Light).unwrap();
        let tokens = Md3Tokens::for_theme(ThemeVariant::Light, [5, 150, 105]);
        for seconds in [0., 1.8, 2.5, 3.3] {
            let _ = ctx.run(
                egui::RawInput {
                    time: Some(seconds),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320., 200.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    prune(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        show(
                            ui,
                            "test",
                            Demo::Response(MotionCurve::SpringSnappy),
                            &mut r,
                            ThemeVariant::Light,
                            [5, 150, 105],
                            tokens,
                        );
                    });
                },
            );
        }
        let tiles = ctx.data(|d| d.get_temp::<Tiles>(cache_id())).unwrap();
        assert_eq!(tiles.0.len(), 1);
        let tile = tiles.0.values().next().unwrap();
        assert_eq!(
            tile.frame,
            ((3.3_f64 - tile.start).rem_euclid(CYCLE).min(RUN) * HZ) as i32
        );
        assert!(tile.poses.iter().flatten().count() >= 3);
        assert!(tile.frame < (RUN * HZ) as i32);
    }
    #[test]
    fn more_than_six_visible_cards_keep_their_textures_and_minimize_releases_them() {
        let ctx = egui::Context::default();
        let mut r = RigVectorRenderer::new(320, 320, ThemeVariant::Light).unwrap();
        let tokens = Md3Tokens::for_theme(ThemeVariant::Light, [5, 150, 105]);
        for (time, minimized, count) in [(0.0, false, 8), (0.34, false, 8), (0.6, true, 0)] {
            let mut input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(460., 950.),
                )),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .minimized = Some(minimized);
            let _ = ctx.run(input, |ctx| {
                prune(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    for i in 0..8 {
                        show(
                            ui,
                            &format!("curve-{i}"),
                            Demo::Response(MotionCurve::SpringSnappy),
                            &mut r,
                            ThemeVariant::Light,
                            [5, 150, 105],
                            tokens,
                        );
                    }
                });
            });
            let tiles = ctx
                .data(|d| d.get_temp::<Tiles>(cache_id()))
                .unwrap_or_default();
            assert_eq!(tiles.0.len(), count);
            if time > 0.0 && !minimized {
                assert!(tiles
                    .0
                    .values()
                    .all(|t| t.start < 0.1 && t.poses.iter().flatten().count() >= 2));
            }
        }
    }
    #[test]
    fn switch_preview_uses_new_center_modes_and_hotspot_return() {
        use cursor_core::TransitionCenterMode;
        let r = RigVectorRenderer::new(320, 320, ThemeVariant::Light).unwrap();
        let base = TransitionConfig {
            style: cursor_core::TransitionStyle::PathMorph,
            duration_ms: 400,
            ..Default::default()
        };
        let hotspot = Demo::Switch(TransitionConfig {
            center_mode: TransitionCenterMode::Hotspot,
            ..base.clone()
        });
        let center = Demo::Switch(TransitionConfig {
            center_mode: TransitionCenterMode::AfterMorph,
            hotspot_return_ms: 300,
            ..base
        });
        assert!(hotspot.pose(0.28, &r).1.switch_center.is_none());
        assert!(center.pose(0.28, &r).1.switch_center.is_some());
        assert!(center.pose(1.3, &r).1.switch_center.is_none());
    }

    #[test]
    fn curve_changes_the_actual_click_spring() {
        let r = RigVectorRenderer::new(320, 320, ThemeVariant::Light).unwrap();
        let a = Demo::Click {
            curve: MotionCurve::Linear,
            action: ButtonAction::Primary,
            strength: 1.,
            rebound: 1.,
        };
        let b = Demo::Click {
            curve: MotionCurve::SpringBouncy,
            action: ButtonAction::Primary,
            strength: 1.,
            rebound: 1.,
        };
        assert_ne!(
            a.pose(0.27, &r).1.primary_press,
            b.pose(0.27, &r).1.primary_press
        );
    }
    #[test]
    fn all_response_previews_paint_within_small_screen() {
        let ctx = egui::Context::default();
        let mut r = RigVectorRenderer::new(320, 320, ThemeVariant::Dark).unwrap();
        let tokens = Md3Tokens::for_theme(ThemeVariant::Dark, [5, 150, 105]);
        let demos = [
            Demo::Move(InertiaConfig::default()),
            Demo::Switch(TransitionConfig::default()),
            Demo::Click {
                curve: MotionCurve::SpringSnappy,
                action: ButtonAction::Squeeze,
                strength: 1.,
                rebound: 1.,
            },
            Demo::Scroll(ScrollAnimConfig::default()),
            Demo::Response(MotionCurve::SpringBouncy),
        ];
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320., 480.),
                )),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (i, d) in demos.iter().enumerate() {
                        show(
                            ui,
                            &i.to_string(),
                            d.clone(),
                            &mut r,
                            ThemeVariant::Dark,
                            [5, 150, 105],
                            tokens,
                        );
                    }
                });
            },
        );
        assert!(!output.shapes.is_empty());
        assert!(output.textures_delta.set.len() >= 5);
    }
}
