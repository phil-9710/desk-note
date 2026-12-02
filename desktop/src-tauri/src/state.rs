use std::sync::Mutex;

use desklist_core::{Cache, Settings};
use serde::Serialize;
use win_dock::{DockMode, DockOutcome, MonitorChoice};

pub struct Desk {
    pub settings: Settings,
    pub cache: Cache,
    pub key_hint: Option<String>,
    pub online: bool,
    pub sync_error: Option<String>,
    pub dock: DockOutcome,
    pub monitors: Vec<MonitorChoice>,
}

impl Desk {
    pub fn new() -> Self {
        Self {
            settings: Settings::default(),
            cache: Cache::default(),
            key_hint: None,
            online: false,
            sync_error: None,
            dock: DockOutcome {
                mode: DockMode::Overlay,
                edge: "right".into(),
                width_logical: 280,
                collapsed: false,
                monitor_id: String::new(),
                monitor_label: String::new(),
                message: None,
            },
            monitors: Vec::new(),
        }
    }
}

pub struct AppState {
    pub desk: Mutex<Desk>,
}

#[derive(Serialize)]
pub struct ViewState {
    pub settings: Settings,
    pub key_hint: Option<String>,
    pub items: Vec<desklist_core::Item>,
    pub online: bool,
    pub sync_error: Option<String>,
    pub last_sync_at: Option<String>,
    pub dock: DockOutcome,
    pub badge: u32,
    pub monitors: Vec<MonitorChoice>,
}

pub fn view(desk: &Desk, now: chrono::DateTime<chrono::Utc>) -> ViewState {
    let items = desk
        .cache
        .items
        .iter()
        .filter(|item| item.status == "open")
        .cloned()
        .collect();
    ViewState {
        settings: desk.settings.clone(),
        key_hint: desk.key_hint.clone(),
        items,
        online: desk.online,
        sync_error: desk.sync_error.clone(),
        last_sync_at: desk.cache.last_sync_at.clone(),
        dock: desk.dock.clone(),
        badge: desklist_core::badge_count(&desk.cache.items, now),
        monitors: desk.monitors.clone(),
    }
}
