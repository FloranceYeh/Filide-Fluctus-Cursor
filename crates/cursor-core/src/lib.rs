#![forbid(unsafe_code)]

//! OS-agnostic simulation, policy, and configuration types for Filide-Fluctus-Cursor.

pub mod attachment;
pub mod config;
pub mod context;
pub mod coordinates;
pub mod finder;
pub mod i18n;
pub mod inertia;
pub mod motion_pack;
pub mod move_player;
pub mod pacer;
pub mod pack;
pub mod policy;
pub mod presentation;
pub mod rig;
pub mod scroll;
pub mod signals;
pub mod snapshot;
pub mod spring;
pub mod state;
pub mod transition;

pub use attachment::{
    cursor_kind_assignment_key, fingerprint_assignment_key, load_raw_attachment_packs,
    resolve_attachment_mount, resolve_attachment_profile, resolve_attachments_for_cursor,
    AttachmentAnchor, AttachmentDef, AttachmentEntry, AttachmentLayer, AttachmentMount,
    AttachmentOffsetSpace, AttachmentPack, AttachmentProfile, ResolvedAttachment,
    ResolvedAttachmentMount, ATTACHMENT_PACK_FORMAT_VERSION,
};
pub use config::{
    ButtonAction, ClickFeedbackConfig, Config, FinderConfig, GestureConfig, HotkeyConfig,
    InertiaConfig, Language, MotionCurve, MotionStyle, RemoteControlCompat, ScrollAnimConfig,
    ThemeVariant, TransitionCenterMode, TransitionConfig, TransitionStyle,
};
pub use context::{ContextPlayer, ContextStep};
pub use coordinates::{CoordinateScale, MotionCoordinates};
pub use finder::PointerFinder;
pub use inertia::VisualInertia;
pub use motion_pack::{
    window_progress, window_progress_with_outside, ButtonGestureEvents, ChannelTrack,
    EmitterChannel, EmitterShape, EmitterSpec, EventBinding, GestureButton, Interpolation,
    LayerTransform, MotionChannel, MotionDef, MotionEventKind, MotionInput, MotionPack,
    MotionPackCapabilities, MotionPivot, MotionPreset, MotionRegistry, MotionSample, MoveDriver,
    OverlayBlendMode, OverlayCap, OverlayChannel, OverlayLayer, OverlayPathSpec, OverlayShape,
    OverlaySpace, ParamKind, ParamOption, ParamSchema, ParamValue, PartSample, PlaybackDirection,
    PlaybackHold, PlaybackRepeat, PlaybackSpec, PointerGestureDetector, ReleaseMode, ReleaseSpec,
    SlotPlayer, WaveKind, WaveSpec, WindowOutside, MAX_EMITTERS_PER_MOTION,
    MAX_EMITTER_PARTICLES_PER_MOTION, MAX_OVERLAY_PATHS_PER_MOTION, MOTION_PACK_FORMAT_VERSION,
};
pub use move_player::{MovePlayer, TrailPoint};
pub use pacer::{FramePacer, PaceMode};
pub use pack::{
    ColorRef, CursorPack, InvertTarget, MaterialRole, PackBitmap, PackBitmapFrame,
    PackCapabilities, PackCmd, PackColorToken, PackCursor, PackDash, PackPalette, PackShape,
    PackThemes,
};
pub use policy::{resolve_display_mode, CursorDisplayMode, VisibilityContext};
pub use presentation::PresentationGate;
pub use rig::{
    AnimationTrack, CursorPose, CursorRig, EasingFn, MotionPrimitive, Pivot, RigAnchor, RigOffsets,
    SecondaryRig,
};
pub use scroll::ScrollSpinner;
pub use signals::{
    AttachmentSignalConfig, BatterySignal, ImeMode, ImeSignal, MountSignalDelta, PartSignalRule,
    PerfSignal, SignalBinding, SignalCondition, SignalInterest, SignalKey, SignalOverlayBinding,
    SignalOverlaySpec, SignalStateVariant, SignalTarget, SignalTextOverlay, SignalValue,
    SystemSignalSnapshot, TimeSignal,
};
pub use snapshot::{ButtonMask, CursorSnapshot};
pub use spring::Spring1D;
pub use state::CursorKind;
pub use transition::{TransitionAnimator, TransitionFrame};

#[cfg(test)]
#[path = "tests/replay.rs"]
mod replay;
