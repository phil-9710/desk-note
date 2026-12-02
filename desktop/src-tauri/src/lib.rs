mod dock;
mod state;
mod store;
mod sync;

use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, SecondsFormat, Utc};
use desklist_core::{normalize_settings, Edge, Settings};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;
use win_dock::DockEvent;

use state::{view, AppState, Desk};
use store::{
    delete_key, hint_of, load_cache, load_settings, persist_settings, read_key, save_cache, write_key,
};
use sync::{publish, sync_once, SYNC_REQUESTED};

#[tauri::command]
fn bootstrap(app: AppHandle) -> Result<state::ViewState, String> {
    publish(&app);
    current(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<state::ViewState, String> {
    let settings = normalize_settings(settings)?;
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.settings = settings.clone();
    }
    persist_settings(&app, &settings)?;
    apply_autostart(&app, settings.autostart);
    dock::refresh(&app);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn save_widget_key(app: AppHandle, key: String) -> Result<state::ViewState, String> {
    let hint = write_key(&key)?;
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.key_hint = Some(hint);
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn clear_widget_key(app: AppHandle) -> Result<state::ViewState, String> {
    delete_key()?;
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.key_hint = None;
    }
    publish(&app);
    current(&app)
}

#[tauri::command]
fn refresh(app: AppHandle) -> Result<state::ViewState, String> {
    sync_once(&app);
    current(&app)
}

#[tauri::command]
fn set_edge(app: AppHandle, edge: String) -> Result<state::ViewState, String> {
    let edge = match edge.as_str() {
        "left" => Edge::Left,
        "right" => Edge::Right,
        _ => return Err("Edge is left or right.".into()),
    };
    update_settings(&app, |settings| settings.edge = edge)?;
    current(&app)
}

#[tauri::command]
fn set_width(app: AppHandle, width: u32) -> Result<state::ViewState, String> {
    update_settings(&app, |settings| settings.width_logical = width)?;
    current(&app)
}

#[tauri::command]
fn set_collapsed(app: AppHandle, collapsed: bool) -> Result<state::ViewState, String> {
    update_settings(&app, |settings| settings.collapsed = collapsed)?;
    current(&app)
}

#[tauri::command]
fn set_monitor(app: AppHandle, monitor_id: String) -> Result<state::ViewState, String> {
    update_settings(&app, |settings| {
        settings.monitor_id = if monitor_id.trim().is_empty() { None } else { Some(monitor_id) };
    })?;
    current(&app)
}

#[tauri::command]
fn set_force_overlay(app: AppHandle, force_overlay: bool) -> Result<state::ViewState, String> {
    update_settings(&app, |settings| settings.force_overlay = force_overlay)?;
    current(&app)
}

#[tauri::command]
fn set_toasts_paused(app: AppHandle, paused: bool) -> Result<state::ViewState, String> {
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.settings.toasts_paused = paused;
        persist_settings(&app, &desk.settings)?;
    }
    publish(&app);
    current(&app)
}

#[tauri::command]
fn add_item(
    app: AppHandle,
    title: String,
    notes: Option<String>,
    due_at: Option<String>,
    remind_at: Option<String>,
    priority: String,
) -> Result<state::ViewState, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Title is required.".into());
    }
    let priority = clean_priority(&priority)?;
    let now = iso(Utc::now());
    let key = new_key();
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        let item = desk.cache.add_manual(title.clone(), &now, key);
        desk.cache
            .edit(&item.id, title, blank_to_none(notes), blank_to_none(due_at), blank_to_none(remind_at), priority, &now)?;
        save_cache(&app, &desk.cache)?;
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn update_item(
    app: AppHandle,
    id: String,
    title: String,
    notes: Option<String>,
    due_at: Option<String>,
    remind_at: Option<String>,
    priority: String,
) -> Result<state::ViewState, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Title is required.".into());
    }
    let priority = clean_priority(&priority)?;
    let now = iso(Utc::now());
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.cache
            .edit(&id, title, blank_to_none(notes), blank_to_none(due_at), blank_to_none(remind_at), priority, &now)?;
        save_cache(&app, &desk.cache)?;
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn snooze_item(app: AppHandle, id: String, preset: String) -> Result<state::ViewState, String> {
    let now = Utc::now();
    let until = {
        let state = app.state::<AppState>();
        let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        match preset.as_str() {
            "15m" => now + ChronoDuration::minutes(15),
            "1h" => now + ChronoDuration::hours(1),
            "tomorrow" => desklist_core::tomorrow_at_myt(now, desk.settings.tomorrow_hour as u32),
            _ => return Err("Snooze is 15m, 1h, or tomorrow.".into()),
        }
    };
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.cache.snooze(&id, &iso(until), &iso(now))?;
        save_cache(&app, &desk.cache)?;
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn complete_item(app: AppHandle, id: String) -> Result<state::ViewState, String> {
    let now = iso(Utc::now());
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.cache.complete(&id, &now)?;
        save_cache(&app, &desk.cache)?;
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

#[tauri::command]
fn cancel_item(app: AppHandle, id: String) -> Result<state::ViewState, String> {
    {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.cache.cancel(&id)?;
        save_cache(&app, &desk.cache)?;
    }
    SYNC_REQUESTED.store(true, Ordering::SeqCst);
    publish(&app);
    current(&app)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let settings = load_settings(app.handle());
            let cache = load_cache(app.handle());
            let key_hint = match read_key() {
                Ok(Some(key)) => Some(hint_of(&key)),
                _ => None,
            };
            let mut desk = Desk::new();
            desk.settings = settings.clone();
            desk.cache = cache;
            desk.key_hint = key_hint;
            app.manage(AppState { desk: Mutex::new(desk) });
            apply_autostart(app.handle(), settings.autostart);
            build_tray(app.handle())?;
            dock::refresh(app.handle());
            publish(app.handle());
            spawn_loops(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            save_settings,
            save_widget_key,
            clear_widget_key,
            refresh,
            set_edge,
            set_width,
            set_collapsed,
            set_monitor,
            set_force_overlay,
            set_toasts_paused,
            add_item,
            update_item,
            snooze_item,
            complete_item,
            cancel_item
        ])
        .build(tauri::generate_context!())
        .expect("error while starting DeskList")
        .run(|app, event| {
            if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
                dock::remove_on_exit();
                let _ = app;
            }
        });
}

fn spawn_loops(app: AppHandle) {
    std::thread::spawn(move || {
        let mut waited = u64::MAX;
        loop {
            let interval = {
                let state = app.state::<AppState>();
                let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
                desk.settings.poll_interval_secs.max(15)
            };
            if waited >= interval || SYNC_REQUESTED.swap(false, Ordering::SeqCst) {
                sync_once(&app);
                waited = 0;
            }
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                let _ = win_dock::poll_fullscreen();
                for event in win_dock::drain_events() {
                    match event {
                        DockEvent::Wake => SYNC_REQUESTED.store(true, Ordering::SeqCst),
                        DockEvent::Fullscreen(hidden) => {
                            if let Some(window) = app2.get_webview_window("main") {
                                if hidden {
                                    let _ = window.hide();
                                } else {
                                    let _ = window.show();
                                }
                            }
                        }
                        DockEvent::Redocked(outcome) => {
                            if let Some(state) = app2.try_state::<AppState>() {
                                let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
                                desk.dock = outcome;
                            }
                            publish(&app2);
                        }
                    }
                }
            });
            std::thread::sleep(Duration::from_secs(1));
            waited = waited.saturating_add(1);
        }
    });
}

fn build_tray(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "show", "Show sidebar", true, None::<&str>)?;
    let collapse = MenuItem::with_id(app, "collapse", "Collapse", true, None::<&str>)?;
    let left = MenuItem::with_id(app, "left", "Dock left", true, None::<&str>)?;
    let right = MenuItem::with_id(app, "right", "Dock right", true, None::<&str>)?;
    let add = MenuItem::with_id(app, "add", "Add", true, None::<&str>)?;
    let refresh_item = MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause toasts", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &collapse, &left, &right, &add, &refresh_item, &pause, &quit])?;
    let icon = tauri::include_image!("icons/32x32.png");
    TrayIconBuilder::with_id("desklist")
        .icon(icon)
        .menu(&menu)
        .tooltip("DeskList")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                let _ = set_collapsed_inner(app, false);
                focus(app);
            }
            "collapse" => {
                let _ = set_collapsed_inner(app, true);
            }
            "left" => {
                let _ = set_edge_inner(app, Edge::Left);
            }
            "right" => {
                let _ = set_edge_inner(app, Edge::Right);
            }
            "add" => {
                let _ = set_collapsed_inner(app, false);
                focus(app);
                let _ = app.emit("desklist-add", ());
            }
            "refresh" => sync_once(app),
            "pause" => {
                let state = app.state::<AppState>();
                let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
                desk.settings.toasts_paused = !desk.settings.toasts_paused;
                let _ = persist_settings(app, &desk.settings);
                drop(desk);
                publish(app);
            }
            "quit" => {
                dock::remove_on_exit();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                let collapsed = {
                    let state = app.state::<AppState>();
                    let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
                    desk.settings.collapsed
                };
                let _ = set_collapsed_inner(app, !collapsed);
                if collapsed {
                    focus(app);
                }
            }
        })
        .build(app)?;
    Ok(())
}

fn focus(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn update_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    let settings = {
        let state = app.state::<AppState>();
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        change(&mut desk.settings);
        let settings = normalize_settings(desk.settings.clone())?;
        desk.settings = settings.clone();
        settings
    };
    persist_settings(app, &settings)?;
    dock::refresh(app);
    publish(app);
    Ok(())
}

fn set_collapsed_inner(app: &AppHandle, collapsed: bool) -> Result<(), String> {
    update_settings(app, |settings| settings.collapsed = collapsed)
}

fn set_edge_inner(app: &AppHandle, edge: Edge) -> Result<(), String> {
    update_settings(app, |settings| settings.edge = edge)
}

fn apply_autostart(app: &AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    let auto = app.autolaunch();
    if enabled {
        let _ = auto.enable();
    } else {
        let _ = auto.disable();
    }
}

fn current(app: &AppHandle) -> Result<state::ViewState, String> {
    let state = app.state::<AppState>();
    let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
    Ok(view(&desk, Utc::now()))
}

fn clean_priority(priority: &str) -> Result<String, String> {
    match priority {
        "high" | "normal" | "low" => Ok(priority.to_string()),
        _ => Err("Priority is high, normal, or low.".into()),
    }
}

fn blank_to_none(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() { None } else { Some(trimmed) }
    })
}

fn iso(time: chrono::DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn new_key() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = N.fetch_add(1, Ordering::Relaxed);
    format!("manual-{}-{n}", Utc::now().timestamp_millis())
}
