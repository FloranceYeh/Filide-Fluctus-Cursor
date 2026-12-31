//! Shared live cursor scene. Input sampling, visibility policy, pacing and
//! presentation belong to native runtimes. This module only advances animation.
use crate::pointer::push_motion_effects;
use crate::transform::{ActiveEmitter, ActiveOverlay, AttachmentMotionFrame};
use crate::{FrameTransform, PointerAnimator, RigVectorRenderer};
use cursor_core::{
    Config, CursorKind, CursorSnapshot, MotionRegistry, PointerFinder, TransitionAnimator,
};
use glam::Vec2;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct SceneFrame<'a> {
    pub kind: CursorKind,
    pub transform: FrameTransform<'a>,
    pub active: bool,
}

#[derive(Debug, Default)]
struct AttachmentAnimator {
    pointer: PointerAnimator,
    secondary: cursor_core::SecondaryRig,
    overlays: Vec<ActiveOverlay>,
    emitters: Vec<ActiveEmitter>,
    configured_bindings: BTreeMap<String, String>,
    cached_config: Option<Config>,
}

#[derive(Debug)]
pub struct SceneAnimator {
    pointer: PointerAnimator,
    finder: PointerFinder,
    transition: TransitionAnimator,
    last_input: CursorSnapshot,
    overlays: Vec<ActiveOverlay>,
    emitters: Vec<ActiveEmitter>,
    switch_origin: Vec2,
    finder_cycle: f32,
    secondary: cursor_core::SecondaryRig,
    rig_key: Option<(CursorKind, u64, cursor_core::ThemeVariant)>,
    last_offsets: cursor_core::RigOffsets,
    source_offsets: cursor_core::RigOffsets,
    was_active: bool,
    attachment_animators: BTreeMap<String, AttachmentAnimator>,
    attachment_frames: Vec<AttachmentMotionFrame>,
}

impl SceneAnimator {
    pub fn new(config: &Config, registry: &MotionRegistry) -> Self {
        let mut scene = Self {
            pointer: PointerAnimator::default(),
            finder: PointerFinder::new(
                config.finder.window_ms as f64 / 1000.0,
                config.finder.required_reversals,
            ),
            transition: TransitionAnimator::new(CursorKind::Normal),
            last_input: CursorSnapshot::default(),
            overlays: Vec::new(),
            emitters: Vec::new(),
            switch_origin: Vec2::ZERO,
            finder_cycle: 0.0,
            secondary: Default::default(),
            rig_key: None,
            last_offsets: Default::default(),
            source_offsets: Default::default(),
            was_active: false,
            attachment_animators: BTreeMap::new(),
            attachment_frames: Vec::new(),
        };
        scene.configure(config, registry);
        scene
    }
    pub fn configure(&mut self, config: &Config, registry: &MotionRegistry) {
        self.finder = PointerFinder::new(
            config.finder.window_ms as f64 / 1000.0,
            config.finder.required_reversals,
        );
        self.pointer.movement.configure(config, registry);
        self.pointer.context.configure(config, registry);
        for anim in self.attachment_animators.values_mut() {
            anim.cached_config = None;
        }
    }
    /// One delayed wake-up for event-driven previews while an idle binding is pending.
    pub fn idle_delay(&self) -> Option<std::time::Duration> {
        self.pointer.context.idle_delay()
    }

    pub fn reset_finder(&mut self, config: &Config) {
        self.finder = PointerFinder::new(
            config.finder.window_ms as f64 / 1000.0,
            config.finder.required_reversals,
        );
        self.finder_cycle = 0.0;
    }
    pub fn reset_pointer(&mut self) {
        self.pointer.reset();
        self.overlays.clear();
        self.emitters.clear();
        self.finder_cycle = 0.0;
        self.rig_key = None;
        self.was_active = false;
        for anim in self.attachment_animators.values_mut() {
            anim.pointer.reset();
            anim.overlays.clear();
            anim.emitters.clear();
        }
        self.attachment_frames.clear();
        self.last_input.buttons = Default::default();
    }
    pub fn reset_transition(&mut self, kind: CursorKind) {
        self.transition = TransitionAnimator::new(kind);
        self.last_input.kind = kind;
        self.rig_key = None;
    }

    /// Input position and velocity must use logical animation units.
    pub fn step<'a>(
        &'a mut self,
        snap: &CursorSnapshot,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        renderer: &RigVectorRenderer,
    ) -> SceneFrame<'a> {
        // A waking event was just observed. Age the previous pose first so the idle
        // interval cannot consume a fresh click, wheel impulse or cursor switch.
        let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
        let fresh_input = snap.buttons != self.last_input.buttons
            || snap.wheel_delta != 0
            || snap.kind != self.last_input.kind
            || snap.position != self.last_input.position;
        let dt = if dt > 0.05 && fresh_input {
            let first_frame = 1.0 / 60.0;
            let idle = dt - first_frame;
            let previous = CursorSnapshot {
                velocity: Default::default(),
                wheel_delta: 0,
                timestamp_sec: snap.timestamp_sec - f64::from(first_frame),
                ..self.last_input
            };
            let (pose, _) = self.pointer.step_into_buffers(
                &previous,
                idle,
                config,
                registry,
                renderer,
                true,
                &mut self.overlays,
                &mut self.emitters,
            );
            self.transition
                .update_bound(previous.kind, idle, config, registry, |kind| {
                    renderer.center_offset(kind, pose.angle_rad)
                });
            self.pointer.movement.reset_velocity();
            self.last_offsets =
                self.secondary
                    .step(renderer.anchors(previous.kind), Default::default(), idle);
            first_frame
        } else {
            dt
        };
        if snap.kind != self.last_input.kind {
            self.switch_origin = snap.position;
        }
        self.last_input = *snap;
        let now_sec = snap.timestamp_sec;
        let (mut transform, pointer_active) = self.pointer.step_into_buffers(
            snap,
            dt,
            config,
            registry,
            renderer,
            true,
            &mut self.overlays,
            &mut self.emitters,
        );

        let finder_motion = config
            .effective_motion_id("finder")
            .and_then(|id| registry.get(id));
        let finder_uses_decl = config.finder.enabled
            && finder_motion.is_some_and(|m| {
                m.operator.is_none()
                    && (!m.channels.is_empty()
                        || !m.overlay_paths.is_empty()
                        || !m.emitters.is_empty())
            });
        let (finder_max_scale, finder_sensitivity) = if let Some(m) = finder_motion {
            if m.operator.as_deref() == Some("magnify_focus") {
                let params = config.effective_motion_params(m);
                let ms = match params.get("max_scale") {
                    Some(cursor_core::ParamValue::Float(v)) => *v,
                    _ => config.finder.max_scale,
                };
                let sv = match params.get("sensitivity") {
                    Some(cursor_core::ParamValue::Float(v)) => *v,
                    _ => config.finder.sensitivity,
                };
                (ms, sv)
            } else {
                (config.finder.max_scale, config.finder.sensitivity)
            }
        } else {
            (config.finder.max_scale, config.finder.sensitivity)
        };
        let raw_finder_scale = self.finder.update_with_sensitivity(
            snap.position,
            now_sec,
            finder_max_scale,
            finder_sensitivity,
            config.finder.enabled,
        );
        let finder_scale = if finder_uses_decl {
            1.0
        } else {
            raw_finder_scale
        };

        let tr = self
            .transition
            .update_bound(snap.kind, dt, config, registry, |kind| {
                renderer.center_offset(kind, transform.angle_rad)
            });
        if config.transition.enabled && tr.active {
            let u = self.transition.progress(&config.transition);
            if u < 1.0 {
                if let Some(motion) = config
                    .effective_motion_id("switch")
                    .and_then(|id| registry.get(id))
                    .filter(|m| {
                        m.operator.is_none()
                            && (!m.overlay_paths.is_empty() || !m.emitters.is_empty())
                    })
                {
                    push_motion_effects(
                        &mut self.overlays,
                        &mut self.emitters,
                        motion,
                        tr.sample,
                        self.switch_origin - snap.position,
                        u,
                        1.0,
                        1.0,
                        None,
                    );
                }
            }
        }
        // Freeze the outgoing local pose for path interpolation. A new pack or theme
        // may reuse a shape index for a completely different component.
        let key = (tr.kind, renderer.pack_revision(), renderer.theme());
        if self.rig_key != Some(key) || !config.inertia.enabled {
            self.source_offsets = if config.inertia.enabled
                && self.rig_key.is_some_and(|(kind, rev, theme)| {
                    Some(kind) == tr.morph_from && rev == key.1 && theme == key.2
                }) {
                self.last_offsets
            } else {
                Default::default()
            };
            self.secondary = Default::default();
            self.rig_key = Some(key);
        }
        if tr.morph_from.is_some() {
            transform.source_offsets = self.source_offsets;
        }
        if config.inertia.enabled {
            transform.rig_offsets =
                self.secondary
                    .step(renderer.anchors(tr.kind), snap.velocity, dt);
        }
        self.last_offsets = transform.rig_offsets;

        if let Some(motion) = finder_motion.filter(|_| finder_uses_decl && raw_finder_scale > 1.01)
        {
            let span = (finder_max_scale - 1.0).max(0.1);
            let u = ((raw_finder_scale - 1.0) / span).clamp(0.0, 1.0);
            let params = config.effective_motion_params(motion);
            let sample = motion.sample(u, &params);
            // Restore the magnified cursor if a move threshold dot-morph was active while shaking.
            transform.motion_sample.dot_morph *= (1.0 - u).clamp(0.0, 1.0);
            let pb = motion.resolve_playback(&params, 750);
            let dur_sec = (pb.duration_ms.unwrap_or(750).max(40) as f32) / 1000.0;
            self.finder_cycle += dt / dur_sec;
            let (fx_prog, loop_time) = if pb.repeat == cursor_core::PlaybackRepeat::Loop {
                (self.finder_cycle.fract(), Some(self.finder_cycle))
            } else {
                (u, None)
            };
            push_motion_effects(
                &mut self.overlays,
                &mut self.emitters,
                motion,
                sample,
                Vec2::ZERO,
                fx_prog,
                u,
                1.0,
                loop_time,
            );
            transform.apply_sample(sample, motion.pivot);
        } else {
            self.finder_cycle = 0.0;
        }
        self.attachment_frames.clear();
        let mut any_att_active = false;
        for att in renderer.active_attachments() {
            if att.motion_bindings.is_empty() && att.cursor.rig_anchors.is_empty() {
                continue;
            }
            let anim = self
                .attachment_animators
                .entry(att.instance_id.clone())
                .or_default();
            let params_changed = anim.cached_config.as_ref().map_or(true, |c| {
                c.motion_param_overrides != config.motion_param_overrides
            });
            if anim.cached_config.is_none()
                || anim.configured_bindings != att.motion_bindings
                || params_changed
            {
                let mut att_cfg = config.clone();
                att_cfg.motion_bindings = att.motion_bindings.clone();
                let has = |slot: &str| {
                    att.motion_bindings
                        .get(slot)
                        .is_some_and(|s| !s.trim().is_empty())
                };
                let move_id = att.motion_bindings.get("move").map(String::as_str);
                att_cfg.inertia.enabled = has("move");
                att_cfg.inertia.style = match move_id {
                    Some("anchored-drag") => cursor_core::MotionStyle::AnchoredDrag,
                    Some("elastic-bend") => cursor_core::MotionStyle::ElasticBend,
                    Some("glide-tilt") => cursor_core::MotionStyle::GlideTilt,
                    Some("follow-heading") => cursor_core::MotionStyle::FollowHeading,
                    _ => cursor_core::MotionStyle::Off,
                };
                let button_action = |slot: &str, fallback: cursor_core::ButtonAction| {
                    if !has(slot) {
                        return cursor_core::ButtonAction::None;
                    }
                    match att.motion_bindings.get(slot).map(String::as_str) {
                        Some("primary-press") => cursor_core::ButtonAction::Primary,
                        Some("squeeze") => cursor_core::ButtonAction::Squeeze,
                        Some("secondary-wing") => cursor_core::ButtonAction::Secondary,
                        Some("rotate-tap") => cursor_core::ButtonAction::RotateTap,
                        _ => fallback,
                    }
                };
                att_cfg.click_feedback.left =
                    button_action("click_left", cursor_core::ButtonAction::Primary);
                att_cfg.click_feedback.right =
                    button_action("click_right", cursor_core::ButtonAction::Secondary);
                att_cfg.click_feedback.middle =
                    button_action("click_middle", cursor_core::ButtonAction::Squeeze);
                att_cfg.gestures.double_click_enabled_left = has("double_click_left");
                att_cfg.gestures.double_click_enabled_right = has("double_click_right");
                att_cfg.gestures.double_click_enabled_middle = has("double_click_middle");
                att_cfg.gestures.long_press_enabled_left = has("long_press_left");
                att_cfg.gestures.long_press_enabled_right = has("long_press_right");
                att_cfg.gestures.long_press_enabled_middle = has("long_press_middle");
                att_cfg.scroll.enabled = has("scroll");
                att_cfg.finder.enabled = false;
                anim.pointer.movement.configure(&att_cfg, registry);
                anim.pointer.context.configure(&att_cfg, registry);
                anim.configured_bindings = att.motion_bindings.clone();
                anim.cached_config = Some(att_cfg);
            }
            if let Some(att_cfg) = anim.cached_config.as_ref() {
                let (att_xf, att_pointer_active) = anim.pointer.step_into_buffers(
                    snap,
                    dt,
                    att_cfg,
                    registry,
                    renderer,
                    true,
                    &mut anim.overlays,
                    &mut anim.emitters,
                );
                let rig_offsets = if att.cursor.rig_anchors.is_empty() {
                    cursor_core::RigOffsets::default()
                } else {
                    anim.secondary
                        .step(&att.cursor.rig_anchors, snap.velocity, dt)
                };
                let att_active = att_pointer_active
                    || !att_xf.clicks.is_empty()
                    || !anim.overlays.is_empty()
                    || !anim.emitters.is_empty()
                    || rig_offsets != cursor_core::RigOffsets::default()
                    || !att_xf.part_samples.is_empty()
                    || att_xf.primary_press > 0.001
                    || att_xf.squeeze_press > 0.001
                    || att_xf.secondary_press > 0.001
                    || att_xf.rotate_tap_press > 0.001
                    || att_xf.drag_offset.length_squared() > 0.0001;
                any_att_active |= att_active;
                self.attachment_frames.push(AttachmentMotionFrame {
                    instance_id: att.instance_id.clone(),
                    sample: att_xf.motion_sample,
                    center_sample: att_xf.center_sample,
                    part_samples: att_xf.part_samples.to_vec(),
                    rig_offsets,
                    clicks: att_xf.clicks.to_vec(),
                    overlays: anim.overlays.clone(),
                    emitters: anim.emitters.clone(),
                    drag_offset: att_xf.drag_offset,
                    motion_style: att_xf.motion_style,
                    motion_pivot: att_xf.motion_pivot,
                    primary_press: att_xf.primary_press,
                    squeeze_press: att_xf.squeeze_press,
                    secondary_press: att_xf.secondary_press,
                    rotate_tap_press: att_xf.rotate_tap_press,
                    angle_rad: att_xf.angle_rad,
                    opacity: att_xf.opacity,
                    active: att_active,
                });
            }
        }
        let active = pointer_active
            || any_att_active
            || !self.overlays.is_empty()
            || !self.emitters.is_empty()
            || self.last_offsets != Default::default()
            || tr.active
            || matches!(tr.kind, CursorKind::Wait | CursorKind::Progress)
            || raw_finder_scale > 1.01;
        transform.overlays = &self.overlays;
        transform.emitters = &self.emitters;
        transform.attachment_frames = &self.attachment_frames;
        transform.scale = finder_scale;
        // Publish a clean frame even when the next tick arrives after the idle timeout.
        let was_active = std::mem::replace(&mut self.was_active, active);
        SceneFrame {
            kind: tr.kind,
            transform: transform.with_transition(tr),
            active: active || was_active,
        }
    }
}

#[cfg(test)]
#[path = "tests/scene.rs"]
mod tests;
