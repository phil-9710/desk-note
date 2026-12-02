use chrono::{DateTime, Utc};

use crate::item::Item;
use crate::time_myt::{parse_utc, start_of_next_myt_day};

pub fn notification_key(id: &str, remind_at: &str) -> String {
    format!("{id}|{remind_at}")
}

/// Open items whose remind_at is due and not yet toasted for this exact remind_at.
pub fn due_notifications<'a>(
    items: &'a [Item],
    notified: &[String],
    now: DateTime<Utc>,
    paused: bool,
) -> Vec<(String, &'a Item)> {
    if paused {
        return Vec::new();
    }
    let mut out = Vec::new();
    for item in items {
        if item.status != "open" {
            continue;
        }
        let Some(remind) = item.remind_at.as_deref() else {
            continue;
        };
        let Some(when) = parse_utc(remind) else {
            continue;
        };
        if when > now {
            continue;
        }
        let key = notification_key(&item.id, remind);
        if notified.iter().any(|seen| seen == &key) {
            continue;
        }
        out.push((key, item));
    }
    out
}

pub fn remember_notification(notified: &mut Vec<String>, key: String) {
    if !notified.iter().any(|seen| seen == &key) {
        notified.push(key);
    }
    if notified.len() > 500 {
        let extra = notified.len() - 500;
        notified.drain(0..extra);
    }
}

/// Overdue + due today, counting due_at only (not remind-only, not done).
pub fn badge_count(items: &[Item], now: DateTime<Utc>) -> u32 {
    let end = start_of_next_myt_day(now);
    items
        .iter()
        .filter(|item| {
            item.status == "open"
                && item
                    .due_at
                    .as_deref()
                    .and_then(parse_utc)
                    .map(|due| due < end)
                    .unwrap_or(false)
        })
        .count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Item;

    fn item(id: &str, status: &str, due: Option<&str>, remind: Option<&str>) -> Item {
        Item {
            id: id.into(),
            title: id.into(),
            notes: None,
            due_at: due.map(str::to_string),
            remind_at: remind.map(str::to_string),
            priority: "normal".into(),
            source_bot: "yello".into(),
            requested_by: "Bro".into(),
            asked_in_chat: "add this".into(),
            status: status.into(),
            created_at: "2026-12-03T00:00:00.000Z".into(),
            updated_at: "2026-12-03T00:00:00.000Z".into(),
            done_at: None,
            idempotency_key: None,
            pending: false,
            pending_error: None,
        }
    }

    fn now() -> DateTime<Utc> {
        parse_utc("2026-12-03T02:00:00.000Z").unwrap() // 10:00 MYT 3 Dec
    }

    #[test]
    fn toasts_once_and_skips_done_paused_and_future() {
        let items = vec![
            item("past", "open", None, Some("2026-12-03T01:00:00.000Z")),
            item("future", "open", None, Some("2026-12-03T05:00:00.000Z")),
            item("done", "done", None, Some("2026-12-03T01:00:00.000Z")),
        ];
        let mut notified = Vec::new();
        let due = due_notifications(&items, &notified, now(), false);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].1.id, "past");
        remember_notification(&mut notified, due[0].0.clone());
        assert!(due_notifications(&items, &notified, now(), false).is_empty());
        let again = item("past", "open", None, Some("2026-12-03T01:00:00.000Z"));
        assert!(due_notifications(&[again], &notified, now(), true).is_empty());
    }

    #[test]
    fn badge_is_overdue_plus_due_today() {
        let items = vec![
            item("yesterday", "open", Some("2026-12-02T10:00:00.000Z"), None),
            item("later-today", "open", Some("2026-12-03T08:00:00.000Z"), None),
            item("tomorrow", "open", Some("2026-12-04T01:00:00.000Z"), None),
            item("done-today", "done", Some("2026-12-03T08:00:00.000Z"), None),
            item("remind-only", "open", None, Some("2026-12-03T01:00:00.000Z")),
        ];
        assert_eq!(badge_count(&items, now()), 2);
    }
}
