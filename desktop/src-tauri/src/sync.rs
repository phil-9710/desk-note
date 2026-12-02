use std::sync::atomic::{AtomicBool, Ordering};

use chrono::Utc;
use desklist_core::{ack_head, apply_replace, apply_upserts, due_notifications, fail_head, outbound, remember_notification, Cache, Item, Op};
use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{view, AppState};
use crate::store::{read_key, save_cache};

static SYNCING: AtomicBool = AtomicBool::new(false);
pub static SYNC_REQUESTED: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
struct Listed {
    items: Vec<Item>,
    server_time: Option<String>,
}

#[derive(Deserialize)]
struct One {
    item: Item,
}

#[derive(Deserialize)]
struct ApiErr {
    error: Option<String>,
}

pub fn sync_once(app: &AppHandle) {
    if SYNCING.swap(true, Ordering::SeqCst) {
        SYNC_REQUESTED.store(true, Ordering::SeqCst);
        return;
    }
    let result = sync_body(app);
    SYNCING.store(false, Ordering::SeqCst);
    if let Err(err) = result {
        if let Some(state) = app.try_state::<AppState>() {
            let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
            desk.online = false;
            desk.sync_error = Some(err);
        }
    }
    publish(app);
    if SYNC_REQUESTED.swap(false, Ordering::SeqCst) {
        sync_once(app);
    }
}

fn sync_body(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (settings, mut cache) = {
        let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        if desk.settings.api_url.is_empty() {
            return Err("Set the mailbox URL in settings.".into());
        }
        (desk.settings.clone(), desk.cache.clone())
    };
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .build();
    let key = read_key()?.ok_or("Save the widget key in settings. It stays in the OS credential store.")?;
    let base = settings.api_url.trim_end_matches('/').to_string();

    let _ = request(&agent, "GET", &format!("{base}/health"), &key, None).map_err(|err| err.scrub(&key))?;

    if let Some(since) = cache.last_sync_at.clone() {
        let url = format!("{base}/items/changes?since={}", encode(&since));
        match request(&agent, "GET", &url, &key, None) {
            Ok((_, body)) => {
                let listed: Listed = serde_json::from_str(&body).map_err(|e| e.to_string())?;
                apply_upserts(&mut cache, &listed.items);
                cache.last_sync_at = listed.server_time.or(cache.last_sync_at);
            }
            Err(SyncFail::Api { status: 400, body, .. }) if is_full_sync(&body) => {
                full_sync(&agent, &base, &key, &mut cache)?;
            }
            Err(err) => return Err(err.scrub(&key)),
        }
    } else {
        full_sync(&agent, &base, &key, &mut cache)?;
    }

    replay(&agent, &base, &key, &mut cache)?;

    let now = Utc::now();
    let paused = settings.toasts_paused;
    let due = due_notifications(&cache.items, &cache.notified, now, paused);
    let titles: Vec<(String, String)> = due.iter().map(|(k, item)| (k.clone(), item.title.clone())).collect();
    for (key_id, _) in &titles {
        remember_notification(&mut cache.notified, key_id.clone());
    }

    {
        let mut desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
        desk.cache = cache.clone();
        desk.online = true;
        desk.sync_error = None;
    }
    let _ = save_cache(app, &cache);
    if !titles.is_empty() {
        let app = app.clone();
        let _ = app.clone().run_on_main_thread(move || {
            for (_, title) in titles {
                notify(&app, &title);
            }
        });
    }
    Ok(())
}

fn full_sync(agent: &ureq::Agent, base: &str, key: &str, cache: &mut Cache) -> Result<(), String> {
    let (_, body) = request(agent, "GET", &format!("{base}/items?status=all"), key, None).map_err(|e| e.scrub(key))?;
    let listed: Listed = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    apply_replace(cache, listed.items);
    cache.last_sync_at = listed.server_time;
    Ok(())
}

fn replay(agent: &ureq::Agent, base: &str, key: &str, cache: &mut Cache) -> Result<(), String> {
    for _ in 0..20 {
        let Some(head) = cache.next_actionable().cloned() else {
            break;
        };
        let Some(item) = cache.items.iter().find(|item| item.id == head.id).cloned() else {
            cache.queue.retain(|q| q.id != head.id);
            continue;
        };
        let call = match outbound(&head.op, &item) {
            Ok(call) => call,
            Err(err) => {
                fail_head(cache, err, true);
                continue;
            }
        };
        let url = format!("{base}{}", call.path);
        match request(agent, call.method, &url, key, call.body) {
            Ok((_status, body)) => {
                let server = if head.op == Op::Delete {
                    None
                } else {
                    serde_json::from_str::<One>(&body).ok().map(|one| one.item)
                };
                let _ = ack_head(cache, server);
            }
            Err(SyncFail::Api { status, .. }) if status == 401 => {
                return Err("The widget key was rejected.".into());
            }
            Err(SyncFail::Api { status, body, .. }) if status == 409 => {
                if let Some(item) = serde_json::from_str::<One>(&body).ok().map(|one| one.item) {
                    let _ = ack_head(cache, Some(item));
                } else {
                    fail_head(cache, "The mailbox rejected this change.".into(), true);
                }
            }
            Err(SyncFail::Api { status, .. }) if (400..500).contains(&status) => {
                fail_head(cache, format!("Mailbox rejected this change ({status})."), true);
            }
            Err(err) => return Err(err.scrub(key)),
        }
    }
    Ok(())
}

enum SyncFail {
    Api { status: u16, body: String },
    Transport(String),
}

impl SyncFail {
    fn scrub(self, key: &str) -> String {
        let text = match self {
            SyncFail::Api { status, body } => format!("Mailbox returned {status}. {body}"),
            SyncFail::Transport(message) => message,
        };
        if key.is_empty() {
            text
        } else {
            text.replace(key, "[redacted]")
        }
    }
}

fn request(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    key: &str,
    body: Option<Value>,
) -> Result<(u16, String), SyncFail> {
    let auth = format!("Bearer {key}");
    let built = agent.request(method, url).set("Authorization", &auth).set("Accept", "application/json");
    let result = if let Some(body) = body {
        built.set("Content-Type", "application/json").send_json(body)
    } else {
        built.call()
    };
    match result {
        Ok(response) => {
            let status = response.status();
            let text = response.into_string().unwrap_or_default();
            Ok((status, text))
        }
        Err(ureq::Error::Status(status, response)) => {
            let text = response.into_string().unwrap_or_default();
            Err(SyncFail::Api { status, body: text })
        }
        Err(ureq::Error::Transport(err)) => Err(SyncFail::Transport(format!("Mailbox unreachable ({err})."))),
    }
}

fn is_full_sync(body: &str) -> bool {
    serde_json::from_str::<ApiErr>(body)
        .ok()
        .and_then(|err| err.error)
        .map(|code| code == "since_too_old" || code == "since_required" || code == "since_invalid")
        .unwrap_or(false)
}

fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn notify(app: &AppHandle, title: &str) {
    use tauri_plugin_notification::NotificationExt;
    let _ = app.notification().builder().title("DeskList").body(title).show();
}

pub fn publish(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let desk = state.desk.lock().unwrap_or_else(|e| e.into_inner());
    let payload = view(&desk, Utc::now());
    let badge = payload.badge;
    drop(desk);
    let _ = app.emit("desklist-state", &payload);
    let tooltip = if badge == 0 {
        "DeskList".to_string()
    } else {
        format!("DeskList — {badge} due")
    };
    if let Some(tray) = app.tray_by_id("desklist") {
        let _ = tray.set_tooltip(Some(tooltip));
    }
}
