use crate::PlatformError;

/// Named mutex guard ensuring only one instance modifies the OS cursor scheme.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _name: String,
}

impl SingleInstanceGuard {
    /// TODO(win32): Acquire named mutex via `CreateMutexW`.
    pub fn acquire(name: &str) -> Result<Self, PlatformError> {
        Ok(Self {
            _name: name.to_owned(),
        })
    }
}
