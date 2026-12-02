use std::fs;
use std::path::PathBuf;

use desklist_core::{normalize_settings, Cache, Settings};
use tauri::{AppHandle, Manager};

const SERVICE: &str = "DeskList";
const ACCOUNT: &str = "widget-key";

pub fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn load_settings(app: &AppHandle) -> Settings {
    let Ok(dir) = config_dir(app) else {
        return Settings::default();
    };
    let path = dir.join("settings.json");
    let Ok(text) = fs::read_to_string(path) else {
        return Settings::default();
    };
    serde_json::from_str::<Settings>(&text)
        .ok()
        .and_then(|settings| normalize_settings(settings).ok())
        .unwrap_or_default()
}

pub fn persist_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let path = config_dir(app)?.join("settings.json");
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn load_cache(app: &AppHandle) -> Cache {
    let Ok(dir) = data_dir(app) else {
        return Cache::default();
    };
    let Ok(text) = fs::read_to_string(dir.join("cache.json")) else {
        return Cache::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_cache(app: &AppHandle, cache: &Cache) -> Result<(), String> {
    let path = data_dir(app)?.join("cache.json");
    let text = serde_json::to_string(cache).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn hint_of(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 4 {
        return key.to_string();
    }
    chars[chars.len() - 4..].iter().collect()
}

pub fn read_key() -> Result<Option<String>, String> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())?;
    match entry.get_password() {
        Ok(value) if !value.is_empty() => Ok(Some(value)),
        Ok(_) => Ok(None),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

pub fn write_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.len() < 8 || key.chars().any(char::is_whitespace) {
        return Err("Paste the widget key from the mailbox. It is a long secret with no spaces.".into());
    }
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())?;
    entry.set_password(key).map_err(|e| e.to_string())?;
    Ok(hint_of(key))
}

pub fn delete_key() -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}
