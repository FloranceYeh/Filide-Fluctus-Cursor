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
    inertia: VisualInertia,
    heading_angle: f32,
    heading_vel: f32,
    last_kind: CursorKind,
    scroll_spinner: ScrollSpinner,
    scroll_return_pending: bool,
    scroll_player: SlotPlayer,
    gestures: PointerGestureDetector,
    buttons: [ButtonPlayers; 3],
}

#[derive(Debug, Default)]
struct ButtonPlayers {
    spring: Spring1D,
    click: SlotPlayer,
    origin: glam::Vec2,
    double: SlotPlayer,
    long: SlotPlayer,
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
        let mut frame = FrameTransform {
            time_sec: snap.timestamp_sec,
            ..Default::default()
        };
        if overlay_visible {
            let sample = self.movement.step(snap, dt);
            frame.apply_sample(sample, self.movement.pivot());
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
            if let Some(motion) = scroll_motion
                .filter(|m| config.scroll.enabled && m.operator.is_none() && !m.channels.is_empty())
            {
                if snap.wheel_delta != 0 && !force_upright {
                    let mut pb = motion.effective_playback();
                    let params = config.effective_motion_params(motion);
                    let duration_ms = match params.get("duration_ms") {
                        Some(cursor_core::ParamValue::Float(v)) if v.is_finite() => {
                            v.round().clamp(40.0, 10000.0) as u32
                        }
                        _ => pb.duration_ms.unwrap_or(360).clamp(40, 10000),
                    };
                    pb.duration_ms = Some(duration_ms);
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
                    sample.rotate_deg *= sign;
                    sample.bend_tail *= sign;
                    frame.apply_sample(sample, motion.pivot);
                }
            } else {
                self.scroll_player.cancel();
            }
        }
        frame.angle_rad = self.heading_angle + frame.scroll_angle;
        self.step_buttons(snap, dt, config, registry, &mut frame);
        let context = self
            .context
            .step(snap, self.gestures.dragging(), config.idle_sleep_after_ms);
        if let Some((sample, pivot)) = context {
            frame.apply_sample(sample, pivot);
        }
        let active = context.is_some()
            || self.movement.is_active()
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
        frame.overlays = &self.overlays;
        frame.emitters = &self.emitters;
        (frame, active)
    }

    fn step_buttons(
        &mut self,
        snap: &CursorSnapshot,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        frame: &mut FrameTransform,
    ) {
        self.clicks.clear();
        self.overlays.clear();
        self.emitters.clear();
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
                            || !m.emitters.is_empty())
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
                hold,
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
                gesture.long_press_hold_left,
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
                gesture.long_press_hold_middle,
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
                gesture.long_press_hold_right,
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
            let resolve_duration_ms = |motion: &cursor_core::MotionDef, fallback: u32| {
                let params = config.effective_motion_params(motion);
                match params.get("duration_ms") {
                    Some(cursor_core::ParamValue::Float(v)) if v.is_finite() => {
                        v.round().clamp(40.0, 10000.0) as u32
                    }
                    _ => motion.duration_ms.unwrap_or(fallback).clamp(40, 10000),
                }
            };
            if let Some(motion) = double.filter(|_| events.double_clicked) {
                players.origin = snap.position;
                players.click.cancel();
                players.long.cancel();
                let mut pb = motion.effective_playback();
                pb.duration_ms = Some(resolve_duration_ms(motion, pb.duration_ms.unwrap_or(220)));
                pb.hold = cursor_core::PlaybackHold::None;
                pb.repeat = cursor_core::PlaybackRepeat::Once;
                players
                    .double
                    .trigger_with_playback(pb.duration_ms.unwrap_or(220), 1.0, pb);
            } else if let Some(motion) = single.filter(|_| events.clicked) {
                players.origin = snap.position;
                let mut pb = motion.effective_playback();
                pb.duration_ms = Some(resolve_duration_ms(motion, pb.duration_ms.unwrap_or(180)));
                pb.hold = cursor_core::PlaybackHold::None;
                pb.repeat = cursor_core::PlaybackRepeat::Once;
                players
                    .click
                    .trigger_with_playback(pb.duration_ms.unwrap_or(180), 1.0, pb);
            }
            if let Some(motion) = long.filter(|_| events.long_press_triggered) {
                players.origin = snap.position;
                let mut pb = motion.effective_playback();
                let duration_ms = resolve_duration_ms(motion, pb.duration_ms.unwrap_or(240));
                pb.duration_ms = Some(duration_ms);
                // When the motion pack explicitly defines `playback`, honor its hold/repeat policy.
                // Legacy packs without `playback` continue to defer hold to the app gesture toggle.
                if motion.playback.is_none() {
                    pb.hold = if hold {
                        cursor_core::PlaybackHold::End
                    } else {
                        cursor_core::PlaybackHold::None
                    };
                }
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
            }
            for (motion, player) in [
                (single, &mut players.click),
                (double, &mut players.double),
                (long, &mut players.long),
            ] {
                let Some(motion) = motion else {
                    player.cancel();
                    continue;
                };
                if let Some((u, _)) = player.step(dt) {
                    let sample = motion.sample(u, &config.effective_motion_params(motion));
                    let offset = players.origin - snap.position;
                    if sample.ripple_opacity > 0.0 || sample.particle_opacity > 0.0 {
                        self.clicks.push(ClickEffect {
                            offset,
                            progress: u,
                            ripple: sample.ripple_opacity,
                            particles: sample.particle_opacity,
                        });
                    }
                    if !motion.overlay_paths.is_empty() || !motion.emitters.is_empty() {
                        let has_overlay_progress = motion
                            .channels
                            .contains_key(&cursor_core::MotionChannel::OverlayProgress);
                        let has_overlay_opacity = motion
                            .channels
                            .contains_key(&cursor_core::MotionChannel::OverlayOpacity);
                        let overlay_progress = if has_overlay_progress {
                            sample.overlay_progress.clamp(0.0, 1.0)
                        } else {
                            u.clamp(0.0, 1.0)
                        };
                        let overlay_opacity = if has_overlay_opacity {
                            sample.overlay_opacity.clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        let emitter_opacity = if has_overlay_opacity {
                            sample.overlay_opacity.clamp(0.0, 1.0)
                        } else if sample.particle_opacity > 0.0 {
                            sample.particle_opacity.clamp(0.0, 1.0)
                        } else {
                            (1.0 - u).clamp(0.0, 1.0)
                        };
                        for spec in &motion.overlay_paths {
                            self.overlays.push(ActiveOverlay {
                                offset,
                                progress: u,
                                overlay_progress,
                                opacity: overlay_opacity,
                                spec: spec.clone(),
                            });
                        }
                        for spec in &motion.emitters {
                            self.emitters.push(ActiveEmitter {
                                offset,
                                progress: u,
                                opacity: emitter_opacity,
                                spec: spec.clone(),
                            });
                        }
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
