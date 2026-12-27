//! Stable identity and rollout state for native desktop backends.
//!
//! The descriptor is intentionally smaller than a runtime trait. Native event-loop,
//! ownership and recovery rules remain in each backend, while shared code only needs
//! to know which desktop target it is running against and what is currently usable.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendId {
    Windows,
    MacOs,
    LinuxX11,
    LinuxWayland,
    LinuxUnknown,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendStage {
    SharedOnly,
    NativeRuntimePlanned,
    NativeRuntimeExperimental,
    NativeRuntimeAvailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackendDescriptor {
    pub id: BackendId,
    pub stage: BackendStage,
}

impl BackendDescriptor {
    pub const fn shared_only(id: BackendId) -> Self {
        Self {
            id,
            stage: BackendStage::SharedOnly,
        }
    }

    pub const fn native_runtime_planned(id: BackendId) -> Self {
        Self {
            id,
            stage: BackendStage::NativeRuntimePlanned,
        }
    }

    pub const fn native_runtime_experimental(id: BackendId) -> Self {
        Self {
            id,
            stage: BackendStage::NativeRuntimeExperimental,
        }
    }

    pub const fn native_runtime_available(id: BackendId) -> Self {
        Self {
            id,
            stage: BackendStage::NativeRuntimeAvailable,
        }
    }
}
