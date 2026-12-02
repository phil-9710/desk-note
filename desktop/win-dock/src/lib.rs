//! Windows AppBar integration. On other targets this is a stub so the crate
//! still builds; the Tauri app only calls it on Windows.
//!
//! The Win32 sequence is SHAppBarMessage: ABM_NEW, ABM_QUERYPOS, size the
//! HWND, ABM_SETPOS, ABM_WINDOWPOSCHANGED. ABM_REMOVE runs on quit, fullscreen
//! hide, overlay fallback, and WM_DESTROY. This code does not call
//! SPI_SETWORKAREA.

mod model;

pub use model::{DockEvent, DockMode, DockOutcome, MonitorChoice};

#[cfg(windows)]
mod platform;

#[cfg(not(windows))]
mod stub;

#[cfg(windows)]
pub use platform::{apply, drain_events, install, list_monitors, poll_fullscreen, remove};

#[cfg(not(windows))]
pub use stub::{apply, drain_events, install, list_monitors, poll_fullscreen, remove};
