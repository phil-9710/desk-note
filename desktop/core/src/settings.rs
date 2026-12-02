use serde::{Deserialize, Serialize};

use crate::width::{WIDTH_DEFAULT, WIDTH_MAX, WIDTH_MIN};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Left,
    Right,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    pub api_url: String,
    pub poll_interval_secs: u64,
    pub edge: Edge,
    pub width_logical: u32,
    pub collapsed: bool,
    pub monitor_id: Option<String>,
    pub autostart: bool,
    pub tomorrow_hour: u8,
    pub force_overlay: bool,
    pub toasts_paused: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_url: String::new(),
            poll_interval_secs: 60,
            edge: Edge::Right,
            width_logical: WIDTH_DEFAULT,
            collapsed: false,
            monitor_id: None,
            autostart: false,
            tomorrow_hour: 9,
            force_overlay: false,
            toasts_paused: false,
        }
    }
}

pub fn acceptable_api_url(url: &str) -> bool {
    if url.is_empty() {
        return true;
    }
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
}

pub fn normalize_settings(mut settings: Settings) -> Result<Settings, String> {
    settings.api_url = settings.api_url.trim().trim_end_matches('/').to_string();
    if !acceptable_api_url(&settings.api_url) {
        return Err("Mailbox URL must be https, or http://127.0.0.1 / http://localhost for local wrangler.".into());
    }
    settings.poll_interval_secs = settings.poll_interval_secs.clamp(15, 3600);
    settings.width_logical = settings.width_logical.clamp(WIDTH_MIN, WIDTH_MAX);
    settings.tomorrow_hour = settings.tomorrow_hour.min(23);
    if settings.monitor_id.as_deref().map(str::trim).unwrap_or("").is_empty() {
        settings.monitor_id = None;
    } else if let Some(id) = settings.monitor_id.as_mut() {
        *id = id.trim().to_string();
    }
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_dock_right_and_nine_am() {
        let settings = Settings::default();
        assert_eq!(settings.edge, Edge::Right);
        assert_eq!(settings.tomorrow_hour, 9);
        assert_eq!(settings.width_logical, 280);
        assert!(!settings.force_overlay);
    }

    #[test]
    fn rejects_non_https_remote_urls() {
        let mut settings = Settings::default();
        settings.api_url = "http://example.com".into();
        assert!(normalize_settings(settings).is_err());
        let mut local = Settings::default();
        local.api_url = "http://127.0.0.1:8787/".into();
        let local = normalize_settings(local).unwrap();
        assert_eq!(local.api_url, "http://127.0.0.1:8787");
    }
}
