use desklist_core::Settings;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DockMode {
    Reserved,
    Overlay,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DockOutcome {
    pub mode: DockMode,
    pub edge: String,
    pub width_logical: u32,
    pub collapsed: bool,
    pub monitor_id: String,
    pub monitor_label: String,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonitorChoice {
    pub id: String,
    pub label: String,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockEvent {
    Fullscreen(bool),
    Wake,
    Redocked(DockOutcome),
}

#[cfg_attr(windows, allow(dead_code))]
pub fn outcome_from_settings(settings: &Settings, mode: DockMode, message: Option<String>) -> DockOutcome {
    DockOutcome {
        mode,
        edge: match settings.edge {
            desklist_core::Edge::Left => "left".into(),
            desklist_core::Edge::Right => "right".into(),
        },
        width_logical: settings.width_logical,
        collapsed: settings.collapsed,
        monitor_id: settings.monitor_id.clone().unwrap_or_default(),
        monitor_label: String::new(),
        message,
    }
}
