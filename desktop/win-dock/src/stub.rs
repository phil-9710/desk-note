use desklist_core::Settings;

use crate::model::{outcome_from_settings, DockEvent, DockMode, DockOutcome, MonitorChoice};

pub fn install(_hwnd: isize) -> Result<(), String> {
    Ok(())
}

pub fn apply(settings: &Settings) -> Result<DockOutcome, String> {
    Ok(outcome_from_settings(
        settings,
        DockMode::Overlay,
        Some("AppBar reservation is only available on Windows.".into()),
    ))
}

pub fn remove() -> Result<(), String> {
    Ok(())
}

pub fn poll_fullscreen() -> Result<(), String> {
    Ok(())
}

pub fn drain_events() -> Vec<DockEvent> {
    Vec::new()
}

pub fn list_monitors() -> Vec<MonitorChoice> {
    Vec::new()
}
