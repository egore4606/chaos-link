//! Isolated Win32 native modules.
//!
//! All `unsafe` FFI calls are confined to these focused modules and documented
//! with explicit soundness comments.

#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod dpapi;
#[cfg(windows)]
pub mod fullscreen;
#[cfg(windows)]
pub mod hooks;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod job;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod roach;
#[cfg(windows)]
pub mod system;

#[cfg(not(windows))]
pub mod stub;
