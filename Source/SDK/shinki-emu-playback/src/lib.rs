//! ABI-independent workers and optional Kira playback for native cores.
#![forbid(unsafe_code)]
#[cfg(feature = "audio")]
pub mod audio;
pub mod worker;
#[cfg(any(windows,target_os="linux",target_os="macos"))]
pub mod ffmpeg;
