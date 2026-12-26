//! The video-cable side shared by `flash-read` and `ddc-record`.

pub mod isp;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod nvapi;
pub mod sim;
