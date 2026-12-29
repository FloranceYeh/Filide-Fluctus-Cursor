//! Library form of the KWin effect engine so tests and tools can reuse the
//! protocol definitions while the binary runs the event loop.

#[cfg(target_os = "linux")]
pub mod engine;
pub mod protocol;
#[cfg(target_os = "linux")]
pub mod shm;
