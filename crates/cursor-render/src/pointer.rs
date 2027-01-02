//! Shared desktop and settings-preview input animations.
use crate::transform::{ActiveEmitter, ActiveOverlay, ClickEffect};
use crate::{FrameTransform, RigVectorRenderer};
use cursor_core::{
    ButtonAction, Config, CursorKind, CursorSnapshot, GestureButton, MotionRegistry, MotionStyle,
    MovePlayer, PointerGestureDetector, ScrollSpinner, SlotPlayer, Spring1D, VisualInertia,
};

#[derive(Debug, Default)]
pub struct PointerAnimator {
    pub movement: MovePlayer,
    pub(crate) context: cursor_core::ContextPlayer,
    // At most one burst per physical button. Retain storage between frames.
    clicks: Vec<ClickEffect>,
    overlays: Vec<ActiveOverlay>,
    emitters: Vec<ActiveEmitter>,
    part_samples: Vec<(String, cursor_core::PartSample)>,
    inertia: VisualInertia,
    heading_angle: f32,
    heading_vel: f32,
    last_velocity_angle: Option<f32>,
    last_kind: CursorKind,
    scroll_spinner: ScrollSpinner,
    scroll_return_pending: bool,
    scroll_player: SlotPlayer,
    scroll_origin: glam::Vec2,
    gestures: PointerGestureDetector,
    buttons: [ButtonPlayers; 3],
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_motion_effects(
    overlays: &mut Vec<ActiveOverlay>,
    emitters: &mut Vec<ActiveEmitter>,
    motion: &cursor_core::MotionDef,
    sample: cursor_core::MotionSample,
    offset: glam::Vec2,
    progress: f32,
    intensity: f32,
    sign: f32,
    loop_time: Option<f32>,
) {
    let intensity = intensity.clamp(0.0, 1.0);
    if (motion.overlay_paths.is_empty() && motion.emitters.is_empty()) || intensity <= 0.001 {
        return;
    }
    let has_overlay_progress = motion
        .channels
        .contains_key(&cursor_core::MotionChannel::OverlayProgress);
    let has_overlay_opacity = motion
        .channels
        .contains_key(&cursor_core::MotionChannel::OverlayOpacity);
    let overlay_progress = if has_overlay_progress {
        sample.overlay_progress.clamp(0.0, 1.0)
    } else {
        progress.clamp(0.0, 1.0)
    };
    let overlay_opacity = (if has_overlay_opacity {
        sample.overlay_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    }) * intensity;
    let emitter_opacity = (if has_overlay_opacity {
        sample.overlay_opacity.clamp(0.0, 1.0)
    } else if sample.particle_opacity > 0.0 {
        sample.particle_opacity.clamp(0.0, 1.0)
    } else if loop_time.is_some() {
        1.0
    } else {
        (1.0 - progress).clamp(0.0, 1.0)
    }) * intensity;
    for spec in &motion.overlay_paths {
        overlays.push(ActiveOverlay {
            offset,
            progress,
            overlay_progress,
            opacity: overlay_opacity,
            sign,
            spec: spec.clone(),
        });
    }
    for spec in &motion.emitters {
        emitters.push(ActiveEmitter {
            offset,
            progress,
            opacity: emitter_opacity,
            sign,
            loop_time,
            spec: spec.clone(),
        });
    }
}

#[derive(Debug, Default)]
struct ButtonPlayers {
    spring: Spring1D,
    click: SlotPlayer,
    origin: glam::Vec2,
    double: SlotPlayer,
    long: SlotPlayer,
    long_origin: glam::Vec2,
}

impl PointerAnimator {
    /// Discard input and trail history while retaining the configured move binding.
    pub fn reset(&mut self) {
        self.movement.reset();
        self.context.reset();
        *self = Self {
            movement: std::mem::take(&mut self.movement),
            context: std::mem::take(&mut self.context),
            ..Default::default()
        };
    }

    /// Return a frame borrowing the current trail and whether playback needs another tick.
    pub fn step<'a>(
        &'a mut self,
        snap: &CursorSnapshot,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        renderer: &RigVectorRenderer,
        overlay_visible: bool,
    ) -> (FrameTransform<'a>, bool) {
        let mut temp_overlays = Vec::new();
        let mut temp_emitters = Vec::new();
        let (active, frame_data) = {
            let mut copy_back = FrameTransform::default();
            let (f, a) = self.step_into_buffers(
                snap,
                dt,
                config,
                registry,
                renderer,
                overlay_visible,
                &mut temp_overlays,
                &mut temp_emitters,
            );
            copy_back.trail_color = f.trail_color;
            copy_back.rig_offsets = f.rig_offsets;
            copy_back.source_offsets = f.source_offsets;
            copy_back.hotspot = f.hotspot;
            copy_back.drag_offset = f.drag_offset;
            copy_back.angle_rad = f.angle_rad;
            copy_back.heading_angle = f.heading_angle;
            copy_back.scroll_angle = f.scroll_angle;
            copy_back.velocity_angle = f.velocity_angle;
            copy_back.motion_style = f.motion_style;
            copy_back.scale = f.scale;
            copy_back.switch_scale = f.switch_scale;
            copy_back.morph_from = f.morph_from;
            copy_back.morph_t = f.morph_t;
            copy_back.switch_center = f.switch_center;
            copy_back.center_sample = f.center_sample;
            copy_back.motion_pivot = f.motion_pivot;
            copy_back.opacity = f.opacity;
            copy_back.primary_press = f.primary_press;
            copy_back.squeeze_press = f.squeeze_press;
            copy_back.secondary_press = f.secondary_press;
            copy_back.rotate_tap_press = f.rotate_tap_press;
            copy_back.motion_sample = f.motion_sample;
            copy_back.time_sec = f.time_sec;
            (a, copy_back)
        };
        self.overlays = temp_overlays;
        self.emitters = temp_emitters;
        let mut frame = frame_data;
        frame.trail = self.movement.trail();
        frame.clicks = &self.clicks;
        frame.overlays = &self.overlays;
        frame.emitters = &self.emitters;
        (frame, active)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_into_buffers<'a>(
        &'a mut self,
        snap: &CursorSnapshot,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        renderer: &RigVectorRenderer,
        overlay_visible: bool,
        overlays: &mut Vec<ActiveOverlay>,
        emitters: &mut Vec<ActiveEmitter>,
    ) -> (FrameTransform<'a>, bool) {
        overlays.clear();
        emitters.clear();
        let mut frame = FrameTransform {
            time_sec: snap.timestamp_sec,
            ..Default::default()
        };
        if snap.velocity.length() > 24.0 {
            let target = snap.velocity.y.atan2(snap.velocity.x) + std::f32::consts::FRAC_PI_2;
            self.last_velocity_angle = Some(match self.last_velocity_angle {
                Some(prev) => {
                    let delta = wrap_angle(target - prev);
                    let blend = 1.0 - (-22.0 * dt.max(0.0)).exp();
                    wrap_angle(prev + delta * blend)
                }
                None => target,
            });
        }
        if overlay_visible {
            let sample = self.movement.step(snap, dt);
            frame.apply_sample(sample, self.movement.pivot());
            if let Some(motion) = self.movement.motion() {
                if !motion.overlay_paths.is_empty() || !motion.emitters.is_empty() {
                    let p = self.movement.progress();
                    if p > 0.001 || sample.overlay_opacity > 0.001 {
                        let is_loop =
                            motion.effective_playback().repeat == cursor_core::PlaybackRepeat::Loop;
                        let (prog, loop_time) = if is_loop {
                            let c = self.movement.cycle_time();
                            (c.fract(), Some(c))
                        } else {
                            (p, None)
                        };
                        let intensity = if motion
                            .channels
                            .contains_key(&cursor_core::MotionChannel::OverlayOpacity)
                        {
                            1.0
                        } else {
                            p
                        };
                        push_motion_effects(
                            overlays,
                            emitters,
                            motion,
                            sample,
                            glam::Vec2::ZERO,
                            prog,
                            intensity,
                            1.0,
                            loop_time,
                        );
                    }
                }
            }
            if config.custom_comet_trail
                && config.effective_motion_id("move") == Some("extra-comet")
            {
                frame.trail_color = Some(config.comet_trail_color);
            }
        } else {
            self.movement.reset();
        }
        {
            let (omega_scale, damping) = config.inertia.curve.spring_tuning();
            let vel = if config.inertia.enabled
                && config.inertia.style != MotionStyle::Off
                && !self.movement.is_bound()
            {
                snap.velocity
            } else {
                Default::default()
            };
            self.inertia.step_tuned(
                vel,
                dt,
                config.inertia.response_speed * omega_scale,
                damping,
            );
        }
        let drag_offset = self
            .inertia
            .resolve_drag_offset(config.inertia.strength, config.inertia.max_drag_px);

        // Base pose (`self.heading_angle`): owned exclusively by `MotionStyle::FollowHeading`.
        let is_radial = renderer.cursor_is_radial(snap.kind);
        let force_upright = is_radial
            || (snap.kind.is_resize() && config.resize_auto_upright)
            || (snap.kind == CursorKind::Text && config.text_auto_upright);
        let kind_changed = snap.kind != self.last_kind;
        self.last_kind = snap.kind;
        let mouse_moved = snap.velocity.length() > 28.0;
        let move_motion = config
            .effective_motion_id("move")
            .and_then(|id| registry.get(id));
        let move_operator = move_motion.and_then(|m| m.operator.as_deref());
        let effective_move_style = match move_operator {
            _ if self.movement.is_bound() || !config.inertia.enabled => MotionStyle::Off,
            Some("anchored_drag") => MotionStyle::AnchoredDrag,
            Some("elastic_bend") => MotionStyle::ElasticBend,
            Some("glide_tilt") => MotionStyle::GlideTilt,
            Some("follow_heading") => MotionStyle::FollowHeading,
            _ => config.inertia.style,
        };
        let follow_enabled = config.inertia.enabled && move_operator == Some("follow_heading");
        if follow_enabled {
            let speed = snap.velocity.length();
            let target_angle = if force_upright {
                0.0
            } else if speed > 28.0 && !is_radial {
                let rig = renderer.cursor_rig(snap.kind);
                let front = -rig.axis;
                let rest_ang = front.y.atan2(front.x);
                let move_ang = snap.velocity.y.atan2(snap.velocity.x);
                wrap_angle(move_ang - rest_ang)
            } else if config.inertia.heading_hold {
                self.heading_angle
            } else {
                0.0
            };
            let delta_ang = wrap_angle(target_angle - self.heading_angle);
            let (omega_scale, damping) = config.inertia.curve.spring_tuning();
            let omega = (config.inertia.response_speed * omega_scale).clamp(4.0, 32.0);
            let mut heading = Spring1D {
                value: 0.0,
                velocity: self.heading_vel,
            };
            let offset = heading.step(delta_ang, dt, omega, damping);
            self.heading_vel = heading.velocity;
            self.heading_angle = wrap_angle(self.heading_angle + offset);
        } else {
            self.heading_angle = 0.0;
            self.heading_vel = 0.0;
        }

        frame.drag_offset = drag_offset;
        frame.motion_style = effective_move_style;
        frame.heading_angle = self.heading_angle;
        frame.velocity_angle = self.movement.velocity_angle().or(self.last_velocity_angle);
        self.part_samples.clear();
        let scroll_motion = config
            .effective_motion_id("scroll")
            .and_then(|id| registry.get(id));
        if config.scroll.enabled
            && scroll_motion.is_some_and(|m| m.operator.as_deref() == Some("scroll_spinner"))
        {
            self.scroll_player.cancel();
            if snap.wheel_delta != 0 && !force_upright {
                self.scroll_return_pending = false;
                self.scroll_spinner
                    .impulse(snap.wheel_delta, &config.scroll);
            } else if config.scroll.auto_return && (kind_changed || mouse_moved) {
                self.scroll_return_pending = true;
            }
            frame.scroll_angle = self.scroll_spinner.step_with_return(
                dt,
                &config.scroll,
                self.scroll_return_pending || force_upright,
            );
            if self.scroll_spinner.is_settled() {
                self.scroll_return_pending = false;
            }
        } else {
            self.scroll_return_pending = false;
            self.scroll_spinner.reset();
            if let Some(motion) = scroll_motion.filter(|m| {
                config.scroll.enabled
                    && m.operator.is_none()
                    && (!m.channels.is_empty()
                        || !m.overlay_paths.is_empty()
                        || !m.emitters.is_empty()
                        || !m.part_tracks.is_empty())
            }) {
                if snap.wheel_delta != 0 {
                    self.scroll_origin = snap.position;
                    let params = config.effective_motion_params(motion);
                    let mut pb = motion.resolve_playback(&params, 360);
                    let duration_ms = pb.duration_ms.unwrap_or(360);
                    pb.hold = cursor_core::PlaybackHold::None;
                    pb.repeat = cursor_core::PlaybackRepeat::Once;
                    self.scroll_player.trigger_with_playback(
                        duration_ms,
                        snap.wheel_delta.signum() as f32,
                        pb,
                    );
                }
                if let Some((u, sign)) = self.scroll_player.step(dt) {
                    let mut sample = motion.sample(u, &config.effective_motion_params(motion));
                    if force_upright {
                        sample.rotate_deg = 0.0;
                        sample.bend_tail = 0.0;
                    } else {
                        sample.rotate_deg *= sign;
                        sample.bend_tail *= sign;
                    }
                    push_motion_effects(
                        overlays,
                        emitters,
                        motion,
                        sample,
                        self.scroll_origin - snap.position,
                        u,
                        1.0,
                        sign,
                        None,
                    );
                    if !motion.part_tracks.is_empty() {
                        self.part_samples.extend(motion.sample_all_parts(u));
                    }
                    frame.apply_sample(sample, motion.pivot);
                }
            } else {
                self.scroll_player.cancel();
            }
        }
        frame.angle_rad = self.heading_angle + frame.scroll_angle;
        self.step_buttons(snap, dt, config, registry, &mut frame, overlays, emitters);
        let context = self.context.step_detailed(
            snap,
            self.gestures.dragging(),
            config.context_idle_after_ms(),
        );
        let context_active = context.is_some();
        if let Some(ctx) = context {
            push_motion_effects(
                overlays,
                emitters,
                ctx.motion,
                ctx.sample,
                glam::Vec2::ZERO,
                ctx.progress,
                1.0,
                1.0,
                ctx.loop_time,
            );
            if !ctx.motion.part_tracks.is_empty() {
                self.part_samples
                    .extend(ctx.motion.sample_all_parts(ctx.progress));
            }
            frame.apply_sample(ctx.sample, ctx.pivot);
        }
        let active = context_active
            || self.movement.is_active()
            || !overlays.is_empty()
            || !emitters.is_empty()
            || self.scroll_spinner.is_moving()
            || self.scroll_player.is_active()
            || self.buttons.iter().any(|button| {
                button.click.is_active()
                    || button.double.is_active()
                    || button.long.is_active()
                    || !button.spring.is_settled(0.0, 0.005)
            })
            || snap.velocity.length_squared() > 1.0
            || !self.inertia.is_settled(0.003)
            || (follow_enabled && !config.inertia.heading_hold && self.heading_angle.abs() > 0.008)
            || self.heading_vel.abs() > 0.02;
        frame.trail = self.movement.trail();
        frame.clicks = &self.clicks;
        frame.part_samples = &self.part_samples;
        (frame, active)
    }

    #[allow(clippy::too_many_arguments)]
    fn step_buttons(
        &mut self,
        snap: &CursorSnapshot,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        frame: &mut FrameTransform,
        overlays: &mut Vec<ActiveOverlay>,
        emitters: &mut Vec<ActiveEmitter>,
    ) {
        self.clicks.clear();
        let click = &config.click_feedback;
        let gesture = &config.gestures;
        let energy = click.rebound_energy.clamp(0.0, 4.0) * 0.1;
        let channels = |slot: &str| {
            config
                .effective_motion_id(slot)
                .and_then(|id| registry.get(id))
                .filter(|m| {
                    m.operator.is_none()
                        && (!m.channels.is_empty()
                            || !m.overlay_paths.is_empty()
                            || !m.emitters.is_empty()
                            || !m.part_tracks.is_empty())
                })
        };
        for (
            players,
            (
                button,
                down,
                action,
                curve,
                strength,
                click_slot,
                double_slot,
                long_slot,
                double_enabled,
                long_enabled,
            ),
        ) in self.buttons.iter_mut().zip([
            (
                GestureButton::Left,
                snap.buttons.left,
                click.left,
                click.left_curve,
                click.left_strength,
                "click_left",
                "double_click_left",
                "long_press_left",
                gesture.double_click_enabled_left,
                gesture.long_press_enabled_left,
            ),
            (
                GestureButton::Middle,
                snap.buttons.middle,
                click.middle,
                click.middle_curve,
                click.middle_strength,
                "click_middle",
                "double_click_middle",
                "long_press_middle",
                gesture.double_click_enabled_middle,
                gesture.long_press_enabled_middle,
            ),
            (
                GestureButton::Right,
                snap.buttons.right,
                click.right,
                click.right_curve,
                click.right_strength,
                "click_right",
                "double_click_right",
                "long_press_right",
                gesture.double_click_enabled_right,
                gesture.long_press_enabled_right,
            ),
        ]) {
            let events = self.gestures.update_button(
                button,
                down,
                snap.position.to_array(),
                snap.timestamp_sec,
                gesture,
                None,
            );
            let single = channels(click_slot).filter(|_| action != ButtonAction::None);
            let double = channels(double_slot).filter(|_| double_enabled);
            let long = channels(long_slot).filter(|_| long_enabled);
            if let Some(motion) = double.filter(|_| events.double_clicked) {
                players.origin = snap.position;
                players.click.cancel();
                players.long.cancel();
                let params = config.effective_motion_params(motion);
                let mut pb = motion.resolve_playback(&params, 220);
                let duration_ms = pb.duration_ms.unwrap_or(220);
                pb.hold = cursor_core::PlaybackHold::None;
                pb.repeat = cursor_core::PlaybackRepeat::Once;
                players.double.trigger_with_playback(duration_ms, 1.0, pb);
            } else if let Some(motion) = single.filter(|_| events.clicked) {
                players.origin = snap.position;
                let params = config.effective_motion_params(motion);
                let mut pb = motion.resolve_playback(&params, 180);
                let duration_ms = pb.duration_ms.unwrap_or(180);
                pb.hold = cursor_core::PlaybackHold::None;
                pb.repeat = cursor_core::PlaybackRepeat::Once;
                players.click.trigger_with_playback(duration_ms, 1.0, pb);
            }
            if let Some(motion) = long.filter(|_| events.long_press_triggered) {
                players.long_origin = snap.position;
                let params = config.effective_motion_params(motion);
                let mut pb = motion.resolve_playback(&params, 240);
                let duration_ms = pb.duration_ms.unwrap_or(240);
                if matches!(
                    pb.release.mode,
                    cursor_core::ReleaseMode::Rewind | cursor_core::ReleaseMode::RewindTimeline
                ) && pb.release.duration_ms.is_none()
                {
                    pb.release.duration_ms = Some(duration_ms);
                }
                players.long.trigger_with_playback(duration_ms, 1.0, pb);
            }
            if events.long_press_released {
                players.long.release_hold();
                if players.long.is_post_hold_release() {
                    players.long_origin = snap.position;
                }
            }
            for (motion, player, origin) in [
                (single, &mut players.click, players.origin),
                (double, &mut players.double, players.origin),
                (long, &mut players.long, players.long_origin),
            ] {
                let Some(motion) = motion else {
                    player.cancel();
                    continue;
                };
                if let Some((u, _)) = player.step(dt) {
                    let sample = motion.sample(u, &config.effective_motion_params(motion));
                    let offset = origin - snap.position;
                    if sample.ripple_opacity > 0.0 || sample.particle_opacity > 0.0 {
                        self.clicks.push(ClickEffect {
                            offset,
                            progress: u,
                            ripple: sample.ripple_opacity,
                            particles: sample.particle_opacity,
                        });
                    }
                    push_motion_effects(
                        overlays, emitters, motion, sample, offset, u, 1.0, 1.0, None,
                    );
                    if !motion.part_tracks.is_empty() {
                        self.part_samples.extend(motion.sample_all_parts(u));
                    }
                    frame.apply_sample(sample, motion.pivot);
                }
            }
            let (omega, damping) = curve.spring_tuning();
            let amount = players.spring.step(
                f32::from(down),
                dt,
                30.0 * omega,
                (damping - energy).clamp(0.32, 1.0),
            ) * strength.clamp(0.0, 2.0);
            if single.is_none() && !players.double.is_active() {
                match action {
                    ButtonAction::Primary => frame.primary_press += amount,
                    ButtonAction::Squeeze => frame.squeeze_press += amount,
                    ButtonAction::Secondary => frame.secondary_press += amount,
                    ButtonAction::RotateTap => frame.rotate_tap_press += amount,
                    ButtonAction::None => {}
                }
            }
        }
    }
}

fn wrap_angle(angle: f32) -> f32 {
    let pi = std::f32::consts::PI;
    let mut a = angle;
    while a > pi {
        a -= 2.0 * pi;
    }
    while a < -pi {
        a += 2.0 * pi;
    }
    a
}
