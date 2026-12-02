use desklist_core::{effective_width, Settings};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use win_dock::{DockMode, DockOutcome, MonitorChoice};

use crate::state::AppState;

pub fn refresh(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let settings = {
        let state = app.state::<AppState>();
        let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.settings.clone()
    };
    let monitors = monitor_list(&window);
    let outcome = apply_platform(&window, &settings);
    let state = app.state::<AppState>();
    let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
    desk.monitors = monitors;
    desk.dock = outcome;
    let _ = window.show();
}

fn monitor_list(window: &WebviewWindow) -> Vec<MonitorChoice> {
    #[cfg(windows)]
    {
        let _ = window;
        return win_dock::list_monitors();
    }
    #[cfg(not(windows))]
    {
        let Ok(monitors) = window.available_monitors() else {
            return Vec::new();
        };
        let primary = window.primary_monitor().ok().flatten();
        let primary_key = primary.as_ref().map(monitor_key);
        monitors
            .iter()
            .map(|monitor| {
                let id = monitor_key(monitor);
                MonitorChoice {
                    primary: primary_key.as_deref() == Some(id.as_str()),
                    label: monitor.name().map(|n| n.to_string()).unwrap_or_else(|| id.clone()),
                    id,
                }
            })
            .collect()
    }
}

fn apply_platform(window: &WebviewWindow, settings: &Settings) -> DockOutcome {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            let raw = hwnd.0 as isize;
            if win_dock::install(raw).is_ok() {
                if let Ok(outcome) = win_dock::apply(settings) {
                    if outcome.mode == DockMode::Reserved {
                        let _ = window.set_always_on_top(false);
                    }
                    return outcome;
                }
            }
        }
        position_overlay(window, settings);
        return DockOutcome {
            mode: DockMode::Overlay,
            edge: edge_name(settings),
            width_logical: settings.width_logical,
            collapsed: settings.collapsed,
            monitor_id: settings.monitor_id.clone().unwrap_or_default(),
            monitor_label: String::new(),
            message: Some("AppBar registration failed. Overlay (windows may go underneath).".into()),
        };
    }
    #[cfg(not(windows))]
    {
        position_overlay(window, settings);
        let _ = win_dock::apply(settings);
        DockOutcome {
            mode: DockMode::Overlay,
            edge: edge_name(settings),
            width_logical: settings.width_logical,
            collapsed: settings.collapsed,
            monitor_id: settings.monitor_id.clone().unwrap_or_default(),
            monitor_label: "this display".into(),
            message: Some("Overlay on this machine. Work-area reservation runs on Windows.".into()),
        }
    }
}

fn position_overlay(window: &WebviewWindow, settings: &Settings) {
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let primary = window.primary_monitor().ok().flatten();
    let chosen = settings
        .monitor_id
        .as_ref()
        .and_then(|id| monitors.iter().find(|monitor| monitor_key(monitor) == *id))
        .or(primary.as_ref())
        .or(monitors.first());
    let Some(monitor) = chosen else {
        return;
    };
    let scale = monitor.scale_factor();
    let logical = effective_width(settings.width_logical, settings.collapsed) as f64;
    let width = (logical * scale).round().max(1.0) as u32;
    let work = monitor.work_area();
    let x = match settings.edge {
        desklist_core::Edge::Left => work.position.x,
        desklist_core::Edge::Right => work.position.x + work.size.width as i32 - width as i32,
    };
    let _ = window.set_position(PhysicalPosition::new(x, work.position.y));
    let _ = window.set_size(PhysicalSize::new(width, work.size.height));
    let _ = window.set_always_on_top(true);
}

fn monitor_key(monitor: &tauri::Monitor) -> String {
    monitor.name().map(|name| name.to_string()).unwrap_or_else(|| {
        let pos = monitor.position();
        format!("display-{}-{}", pos.x, pos.y)
    })
}

fn edge_name(settings: &Settings) -> String {
    match settings.edge {
        desklist_core::Edge::Left => "left".into(),
        desklist_core::Edge::Right => "right".into(),
    }
}

pub fn remove_on_exit() {
    let _ = win_dock::remove();
}
