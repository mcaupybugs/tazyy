#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Pressed,
    Released,
    Cancelled,
}

/// The gap a notch leaves in the menu bar, or just the bar's height without one. In points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Notch {
    pub width: f64,
    pub height: f64,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "macos"))]
mod shared;
