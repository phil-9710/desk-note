//! SHAppBarMessage docking. Call these functions on the UI thread.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use desklist_core::{effective_width, physical_px, Edge, Settings};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, SHAppBarMessage, ABE_LEFT, ABE_RIGHT,
    ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP,
    ABN_POSCHANGED, ABN_STATECHANGE, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, RegisterWindowMessageW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST, MONITORINFOF_PRIMARY,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOW, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_POWERBROADCAST, WM_SETTINGCHANGE,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::model::{DockEvent, DockMode, DockOutcome, MonitorChoice};

const SUBCLASS_ID: usize = 0xD571_5701;

struct MonitorGeom {
    id: String,
    label: String,
    primary: bool,
    dpi: u32,
    rect: RECT,
}

struct State {
    hwnd: isize,
    callback: u32,
    registered: bool,
    subclassed: bool,
    hidden_for_fullscreen: bool,
    settings: Settings,
    monitor: Option<MonitorGeom>,
    last: Option<DockOutcome>,
    events: VecDeque<DockEvent>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn install(hwnd: isize) -> Result<(), String> {
    if hwnd == 0 {
        return Err("missing window handle".into());
    }
    let mut guard = STATE.lock().expect("dock lock");
    if guard.as_ref().map(|s| s.subclassed).unwrap_or(false) {
        if let Some(state) = guard.as_mut() {
            state.hwnd = hwnd;
        }
        return Ok(());
    }
    let name: Vec<u16> = "DeskList.AppBar.Callback\0".encode_utf16().collect();
    let callback = unsafe { RegisterWindowMessageW(name.as_ptr()) };
    if callback == 0 {
        return Err("RegisterWindowMessage failed".into());
    }
    let raw = hwnd as HWND;
    let ok = unsafe { SetWindowSubclass(raw, Some(subclass_proc), SUBCLASS_ID, 0) };
    if ok == 0 {
        return Err("SetWindowSubclass failed".into());
    }
    unsafe {
        let ex = GetWindowLongPtrW(raw, GWL_EXSTYLE);
        let updated = (ex as u32 | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(raw, GWL_EXSTYLE, updated as isize);
    }
    *guard = Some(State {
        hwnd,
        callback,
        registered: false,
        subclassed: true,
        hidden_for_fullscreen: false,
        settings: Settings::default(),
        monitor: None,
        last: None,
        events: VecDeque::new(),
    });
    Ok(())
}

pub fn apply(settings: &Settings) -> Result<DockOutcome, String> {
    {
        let mut guard = STATE.lock().expect("dock lock");
        let state = guard.as_mut().ok_or("AppBar is not installed")?;
        state.settings = settings.clone();
    }
    reapply();
    let guard = STATE.lock().expect("dock lock");
    guard
        .as_ref()
        .and_then(|s| s.last.clone())
        .ok_or_else(|| "dock did not produce a result".into())
}

pub fn remove() -> Result<(), String> {
    let hwnd = {
        let guard = STATE.lock().expect("dock lock");
        guard.as_ref().map(|s| s.hwnd).unwrap_or(0)
    };
    if hwnd != 0 {
        unregister(hwnd as HWND);
        unsafe { ShowWindow(hwnd as HWND, SW_HIDE) };
    }
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.registered = false;
        state.hidden_for_fullscreen = false;
    }
    Ok(())
}

pub fn poll_fullscreen() -> Result<(), String> {
    let (hwnd, monitor, hidden) = {
        let guard = STATE.lock().expect("dock lock");
        let Some(state) = guard.as_ref() else {
            return Ok(());
        };
        (state.hwnd, state.monitor.as_ref().map(|m| m.rect), state.hidden_for_fullscreen)
    };
    let Some(rect) = monitor else {
        return Ok(());
    };
    let fullscreen = foreground_covers(hwnd as HWND, rect);
    if fullscreen && !hidden {
        hide_for_fullscreen();
    } else if !fullscreen && hidden {
        restore_from_fullscreen();
    }
    Ok(())
}

pub fn drain_events() -> Vec<DockEvent> {
    let mut guard = STATE.lock().expect("dock lock");
    match guard.as_mut() {
        Some(state) => state.events.drain(..).collect(),
        None => Vec::new(),
    }
}

pub fn list_monitors() -> Vec<MonitorChoice> {
    enumerate()
        .into_iter()
        .map(|m| MonitorChoice {
            id: m.id,
            label: m.label,
            primary: m.primary,
        })
        .collect()
}

fn reapply() {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let outcome = do_reapply();
    BUSY.store(false, Ordering::SeqCst);
    if let Some(outcome) = outcome {
        if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
            state.events.push_back(DockEvent::Redocked(outcome));
        }
    }
}

fn do_reapply() -> Option<DockOutcome> {
    let (hwnd, settings) = {
        let guard = STATE.lock().expect("dock lock");
        let state = guard.as_ref()?;
        (state.hwnd as HWND, state.settings.clone())
    };
    if settings.force_overlay {
        unregister(hwnd);
        return Some(place_overlay(hwnd, &settings, "Overlay (windows may go underneath)."));
    }
    let monitors = enumerate();
    let monitor = choose_monitor(&monitors, settings.monitor_id.as_deref());
    let Some(monitor) = monitor else {
        unregister(hwnd);
        return Some(place_overlay(hwnd, &settings, "No display found; using overlay."));
    };
    if !ensure_registered(hwnd) {
        return Some(place_overlay(
            hwnd,
            &settings,
            "AppBar registration failed. Overlay (windows may go underneath).",
        ));
    }
    match reserve(hwnd, &settings, &monitor) {
        Ok(outcome) => {
            let mut guard = STATE.lock().expect("dock lock");
            if let Some(state) = guard.as_mut() {
                state.monitor = Some(monitor);
                state.registered = true;
                state.hidden_for_fullscreen = false;
                state.last = Some(outcome.clone());
            }
            Some(outcome)
        }
        Err(message) => {
            unregister(hwnd);
            Some(place_overlay(hwnd, &settings, &message))
        }
    }
}

fn ensure_registered(hwnd: HWND) -> bool {
    let already = STATE.lock().expect("dock lock").as_ref().map(|s| s.registered).unwrap_or(false);
    if already {
        return true;
    }
    let callback = STATE.lock().expect("dock lock").as_ref().map(|s| s.callback).unwrap_or(0);
    let mut data = appbar_data(hwnd, callback);
    let result = unsafe { SHAppBarMessage(ABM_NEW, &mut data) };
    if result == 0 {
        return false;
    }
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.registered = true;
    }
    true
}

fn reserve(hwnd: HWND, settings: &Settings, monitor: &MonitorGeom) -> Result<DockOutcome, String> {
    let logical = effective_width(settings.width_logical, settings.collapsed);
    let width = physical_px(logical, monitor.dpi);
    let mut data = appbar_data(hwnd, 0);
    data.uEdge = match settings.edge {
        Edge::Left => ABE_LEFT,
        Edge::Right => ABE_RIGHT,
    };
    data.rc = proposed_rect(monitor.rect, width, settings.edge);
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut data);
    }
    move_window(hwnd, data.rc, false)?;
    unsafe {
        SHAppBarMessage(ABM_SETPOS, &mut data);
    }
    move_window(hwnd, data.rc, false)?;
    unsafe {
        SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut data);
    }
    let label = if monitor.primary {
        format!("{} (primary)", monitor.label)
    } else {
        monitor.label.clone()
    };
    Ok(DockOutcome {
        mode: DockMode::Reserved,
        edge: edge_name(settings.edge),
        width_logical: settings.width_logical,
        collapsed: settings.collapsed,
        monitor_id: monitor.id.clone(),
        monitor_label: label,
        message: Some("Docked (work area reserved).".into()),
    })
}

fn place_overlay(hwnd: HWND, settings: &Settings, message: &str) -> DockOutcome {
    let monitors = enumerate();
    let monitor = choose_monitor(&monitors, settings.monitor_id.as_deref());
    if let Some(monitor) = monitor.as_ref() {
        let logical = effective_width(settings.width_logical, settings.collapsed);
        let width = physical_px(logical, monitor.dpi);
        let rect = proposed_rect(monitor.rect, width, settings.edge);
        let _ = move_window(hwnd, rect, true);
        unsafe { ShowWindow(hwnd, SW_SHOW) };
    }
    let outcome = DockOutcome {
        mode: DockMode::Overlay,
        edge: edge_name(settings.edge),
        width_logical: settings.width_logical,
        collapsed: settings.collapsed,
        monitor_id: monitor.as_ref().map(|m| m.id.clone()).unwrap_or_default(),
        monitor_label: monitor.as_ref().map(|m| m.label.clone()).unwrap_or_default(),
        message: Some(message.into()),
    };
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.monitor = monitor;
        state.registered = false;
        state.last = Some(outcome.clone());
    }
    outcome
}

fn hide_for_fullscreen() {
    let hwnd = STATE.lock().expect("dock lock").as_ref().map(|s| s.hwnd).unwrap_or(0);
    if hwnd == 0 {
        return;
    }
    unregister(hwnd as HWND);
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
        SetWindowPos(hwnd as HWND, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.hidden_for_fullscreen = true;
        state.registered = false;
        state.events.push_back(DockEvent::Fullscreen(true));
    }
}

fn restore_from_fullscreen() {
    let hwnd = STATE.lock().expect("dock lock").as_ref().map(|s| s.hwnd).unwrap_or(0);
    if hwnd == 0 {
        return;
    }
    unsafe { ShowWindow(hwnd as HWND, SW_SHOW) };
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.hidden_for_fullscreen = false;
        state.events.push_back(DockEvent::Fullscreen(false));
    }
    reapply();
}

fn unregister(hwnd: HWND) {
    let registered = STATE
        .lock()
        .expect("dock lock")
        .as_ref()
        .map(|s| s.registered)
        .unwrap_or(false);
    if !registered {
        return;
    }
    let mut data = appbar_data(hwnd, 0);
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) };
    if let Some(state) = STATE.lock().expect("dock lock").as_mut() {
        state.registered = false;
    }
}

fn foreground_covers(ours: HWND, monitor: RECT) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.is_null() || fg == ours {
        return false;
    }
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(fg, &mut rect) } == 0 {
        return false;
    }
    let tol = 2;
    rect.left <= monitor.left + tol
        && rect.top <= monitor.top + tol
        && rect.right >= monitor.right - tol
        && rect.bottom >= monitor.bottom - tol
}

fn move_window(hwnd: HWND, rect: RECT, topmost: bool) -> Result<(), String> {
    let after = if topmost { HWND_TOPMOST } else { std::ptr::null_mut() };
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | if topmost { 0 } else { SWP_NOZORDER };
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            after,
            rect.left,
            rect.top,
            (rect.right - rect.left).max(1),
            (rect.bottom - rect.top).max(1),
            flags,
        )
    };
    if ok == 0 {
        Err("SetWindowPos failed".into())
    } else {
        Ok(())
    }
}

fn proposed_rect(monitor: RECT, width: i32, edge: Edge) -> RECT {
    match edge {
        Edge::Left => RECT {
            left: monitor.left,
            top: monitor.top,
            right: monitor.left + width,
            bottom: monitor.bottom,
        },
        Edge::Right => RECT {
            left: monitor.right - width,
            top: monitor.top,
            right: monitor.right,
            bottom: monitor.bottom,
        },
    }
}

fn appbar_data(hwnd: HWND, callback: u32) -> APPBARDATA {
    APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: callback,
        uEdge: ABE_RIGHT,
        rc: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        lParam: 0,
    }
}

fn edge_name(edge: Edge) -> String {
    match edge {
        Edge::Left => "left".into(),
        Edge::Right => "right".into(),
    }
}

fn choose_monitor(monitors: &[MonitorGeom], wanted: Option<&str>) -> Option<MonitorGeom> {
    if let Some(id) = wanted {
        if let Some(found) = monitors.iter().find(|m| m.id == id) {
            return Some(clone_monitor(found));
        }
    }
    monitors.iter().find(|m| m.primary).map(clone_monitor).or_else(|| monitors.first().map(clone_monitor))
}

fn clone_monitor(monitor: &MonitorGeom) -> MonitorGeom {
    MonitorGeom {
        id: monitor.id.clone(),
        label: monitor.label.clone(),
        primary: monitor.primary,
        dpi: monitor.dpi,
        rect: monitor.rect,
    }
}

fn enumerate() -> Vec<MonitorGeom> {
    let mut found = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_proc),
            &mut found as *mut Vec<MonitorGeom> as isize,
        );
    }
    found
}

unsafe extern "system" fn enum_proc(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data as *mut Vec<MonitorGeom>);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) == 0 {
        return 1;
    }
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) != 0 {
        dpi_x = 96;
    }
    let id = utf16_string(&info.szDevice);
    let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
    let label = if id.is_empty() { "Display".into() } else { id.clone() };
    list.push(MonitorGeom {
        id,
        label,
        primary,
        dpi: dpi_x,
        rect: info.monitorInfo.rcMonitor,
    });
    1
}

fn utf16_string(chars: &[u16]) -> String {
    let end = chars.iter().position(|c| *c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..end])
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let callback = STATE.lock().ok().and_then(|g| g.as_ref().map(|s| s.callback)).unwrap_or(0);
    if callback != 0 && msg == callback {
        match wparam as u32 {
            ABN_POSCHANGED | ABN_STATECHANGE => reapply(),
            ABN_FULLSCREENAPP => {
                if lparam != 0 {
                    let rect = STATE.lock().ok().and_then(|g| g.as_ref().and_then(|s| s.monitor.as_ref().map(|m| m.rect)));
                    let covers = rect.map(|r| foreground_covers(hwnd, r)).unwrap_or(true);
                    if covers {
                        hide_for_fullscreen();
                    }
                } else {
                    restore_from_fullscreen();
                }
            }
            _ => {}
        }
        return 0;
    }
    match msg {
        WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => reapply(),
        WM_POWERBROADCAST
            if wparam as u32 == PBT_APMRESUMEAUTOMATIC || wparam as u32 == PBT_APMRESUMESUSPEND =>
        {
            reapply();
            if let Some(state) = STATE.lock().ok().and_then(|mut g| g.as_mut().map(|s| s.events.push_back(DockEvent::Wake))) {
                let _ = state;
            }
        }
        WM_DESTROY => {
            unregister(hwnd);
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
            if let Some(state) = STATE.lock().ok().and_then(|mut g| {
                if let Some(state) = g.as_mut() {
                    state.subclassed = false;
                    state.registered = false;
                }
                Some(())
            }) {
                let _ = state;
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOSIZE: u32 = 0x0001;
