use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::item::{new_manual, Item, Op};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Queued {
    pub id: String,
    pub op: Op,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub give_up: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Cache {
    pub items: Vec<Item>,
    pub queue: Vec<Queued>,
    pub last_sync_at: Option<String>,
    pub notified: Vec<String>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            queue: Vec::new(),
            last_sync_at: None,
            notified: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outbound {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
}

impl Cache {
    pub fn add_manual(&mut self, title: String, now: &str, idempotency_key: String) -> Item {
        let id = format!("local-{idempotency_key}");
        let item = new_manual(id.clone(), title, now, idempotency_key);
        self.items.push(item.clone());
        self.queue.push(Queued {
            id,
            op: Op::Create,
            last_error: None,
            give_up: false,
        });
        item
    }

    pub fn edit(
        &mut self,
        id: &str,
        title: String,
        notes: Option<String>,
        due_at: Option<String>,
        remind_at: Option<String>,
        priority: String,
        now: &str,
    ) -> Result<(), String> {
        let item = self.item_mut(id)?;
        item.title = title;
        item.notes = notes;
        item.due_at = due_at;
        item.remind_at = remind_at;
        item.priority = priority;
        item.updated_at = now.into();
        item.pending = true;
        item.pending_error = None;
        self.touch(id, Op::Patch);
        Ok(())
    }

    pub fn complete(&mut self, id: &str, now: &str) -> Result<(), String> {
        let item = self.item_mut(id)?;
        item.status = "done".into();
        item.done_at = Some(now.into());
        item.updated_at = now.into();
        item.pending = true;
        item.pending_error = None;
        self.touch(id, Op::Patch);
        Ok(())
    }

    pub fn snooze(&mut self, id: &str, until_iso: &str, now: &str) -> Result<(), String> {
        let item = self.item_mut(id)?;
        if item.status != "open" {
            return Err("Only open items can be snoozed".into());
        }
        item.remind_at = Some(until_iso.into());
        item.updated_at = now.into();
        item.pending = true;
        item.pending_error = None;
        self.touch(id, Op::Patch);
        Ok(())
    }

    pub fn cancel(&mut self, id: &str) -> Result<(), String> {
        let creating = self
            .queue
            .iter()
            .any(|q| q.id == id && q.op == Op::Create && !q.give_up);
        if creating {
            self.items.retain(|item| item.id != id);
            self.queue.retain(|q| q.id != id);
            return Ok(());
        }
        self.item_mut(id)?.status = "cancelled".into();
        self.item_mut(id)?.pending = true;
        self.item_mut(id)?.pending_error = None;
        self.touch(id, Op::Delete);
        Ok(())
    }

    pub fn next_actionable(&self) -> Option<&Queued> {
        self.queue.iter().find(|q| !q.give_up)
    }

    fn item_mut(&mut self, id: &str) -> Result<&mut Item, String> {
        self.items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| "Item is not on this PC".into())
    }

    fn touch(&mut self, id: &str, op: Op) {
        if let Some(existing) = self.queue.iter_mut().find(|q| q.id == id) {
            existing.op = match (&existing.op, &op) {
                (Op::Create, Op::Delete) => Op::Delete,
                (Op::Create, _) => Op::Create,
                (Op::Delete, _) => Op::Delete,
                (Op::Patch, Op::Delete) => Op::Delete,
                (Op::Patch, _) => Op::Patch,
            };
            existing.last_error = None;
            existing.give_up = false;
            if existing.op == Op::Delete {
                // A create that was cancelled is removed by cancel() before touch.
            }
        } else {
            self.queue.push(Queued {
                id: id.into(),
                op,
                last_error: None,
                give_up: false,
            });
        }
    }
}

pub fn apply_upserts(cache: &mut Cache, incoming: &[Item]) {
    let pending = pending_ids(cache);
    for item in incoming {
        if pending.contains(&item.id) {
            continue;
        }
        if let Some(slot) = cache.items.iter_mut().find(|local| local.id == item.id) {
            *slot = item.clone();
        } else {
            cache.items.push(item.clone());
        }
    }
}

pub fn apply_replace(cache: &mut Cache, incoming: Vec<Item>) {
    let pending = pending_ids(cache);
    let kept: Vec<Item> = cache
        .items
        .iter()
        .filter(|item| pending.contains(&item.id))
        .cloned()
        .collect();
    cache.items = incoming
        .into_iter()
        .filter(|item| !pending.contains(&item.id))
        .collect();
    cache.items.extend(kept);
}

pub fn ack_head(cache: &mut Cache, server: Option<Item>) -> Result<(), String> {
    let Some(head) = cache.queue.first().cloned() else {
        return Ok(());
    };
    if head.give_up {
        return Err("queue head is not actionable".into());
    }
    match head.op {
        Op::Create => {
            let server = server.ok_or("create response had no item")?;
            let Some(idx) = cache.items.iter().position(|item| item.id == head.id) else {
                cache.queue.remove(0);
                return Ok(());
            };
            let local = cache.items[idx].clone();
            rewrite_notified(cache, &head.id, &server.id);
            if local.status == "open" {
                let mut stored = server.clone();
                stored.pending = false;
                stored.pending_error = None;
                cache.items[idx] = stored;
                cache.queue.remove(0);
            } else {
                let follow = if local.status == "cancelled" { Op::Delete } else { Op::Patch };
                let mut stored = local;
                stored.id = server.id.clone();
                stored.created_at = server.created_at.clone();
                stored.pending = true;
                cache.items[idx] = stored;
                cache.queue.remove(0);
                cache.queue.insert(
                    0,
                    Queued {
                        id: server.id,
                        op: follow,
                        last_error: None,
                        give_up: false,
                    },
                );
            }
        }
        Op::Patch => {
            cache.queue.remove(0);
            if let Some(server) = server {
                if let Some(slot) = cache.items.iter_mut().find(|item| item.id == head.id) {
                    *slot = server;
                    slot.pending = cache.queue.iter().any(|q| q.id == head.id);
                    slot.pending_error = None;
                }
            }
        }
        Op::Delete => {
            cache.queue.remove(0);
            cache.items.retain(|item| item.id != head.id);
        }
    }
    Ok(())
}

pub fn fail_head(cache: &mut Cache, message: String, give_up: bool) {
    let Some(head) = cache.queue.first_mut() else {
        return;
    };
    let id = head.id.clone();
    head.last_error = Some(message.clone());
    head.give_up = give_up;
    if let Some(item) = cache.items.iter_mut().find(|item| item.id == id) {
        item.pending_error = Some(message);
        item.pending = true;
    }
}

pub fn outbound(op: &Op, item: &Item) -> Result<Outbound, String> {
    match op {
        Op::Create => Ok(Outbound {
            method: "POST",
            path: "/items".into(),
            body: Some(json!({
                "title": item.title,
                "notes": item.notes,
                "due_at": item.due_at,
                "remind_at": item.remind_at,
                "priority": item.priority,
                "asked_in_chat": item.asked_in_chat,
                "requested_by": "Bro",
                "idempotency_key": item.idempotency_key,
            })),
        }),
        Op::Patch => Ok(Outbound {
            method: "PATCH",
            path: format!("/items/{}", item.id),
            body: Some(json!({
                "title": item.title,
                "notes": item.notes,
                "due_at": item.due_at,
                "remind_at": item.remind_at,
                "priority": item.priority,
                "status": item.status,
            })),
        }),
        Op::Delete => Ok(Outbound {
            method: "DELETE",
            path: format!("/items/{}", item.id),
            body: None,
        }),
    }
}

fn pending_ids(cache: &Cache) -> std::collections::HashSet<String> {
    cache
        .queue
        .iter()
        .filter(|q| !q.give_up)
        .map(|q| q.id.clone())
        .collect()
}

fn rewrite_notified(cache: &mut Cache, old_id: &str, new_id: &str) {
    let prefix = format!("{old_id}|");
    for key in &mut cache.notified {
        if let Some(rest) = key.strip_prefix(&prefix) {
            *key = format!("{new_id}|{rest}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_with(item: Item, op: Op) -> Cache {
        let id = item.id.clone();
        Cache {
            items: vec![item],
            queue: vec![Queued {
                id,
                op,
                last_error: None,
                give_up: false,
            }],
            last_sync_at: None,
            notified: Vec::new(),
        }
    }

    #[test]
    fn two_edits_collapse_to_one_patch() {
        let mut cache = Cache::default();
        let item = cache.add_manual("First".into(), "2026-12-03T00:00:00.000Z", "k1".into());
        // Finish the create so further edits are patches.
        let server = Item {
            pending: false,
            pending_error: None,
            ..item.clone()
        };
        let mut server = server;
        server.id = "server-1".into();
        ack_head(&mut cache, Some(server)).unwrap();
        let id = "server-1";
        cache
            .edit(id, "Second".into(), None, None, None, "normal".into(), "2026-12-03T01:00:00.000Z")
            .unwrap();
        cache
            .edit(id, "Third".into(), Some("note".into()), None, None, "high".into(), "2026-12-03T02:00:00.000Z")
            .unwrap();
        assert_eq!(cache.queue.len(), 1);
        assert_eq!(cache.queue[0].op, Op::Patch);
        assert_eq!(cache.items[0].title, "Third");
        let body = outbound(&cache.queue[0].op, &cache.items[0]).unwrap().body.unwrap();
        assert_eq!(body["title"], "Third");
        assert_eq!(body["priority"], "high");
    }

    #[test]
    fn offline_complete_queues_done_and_remote_does_not_clobber_it() {
        let mut cache = Cache::default();
        let item = cache.add_manual("Task".into(), "2026-12-03T00:00:00.000Z", "k".into());
        let mut server = item.clone();
        server.id = "server".into();
        server.pending = false;
        ack_head(&mut cache, Some(server)).unwrap();
        cache.complete("server", "2026-12-03T03:00:00.000Z").unwrap();
        assert_eq!(cache.items[0].status, "done");
        assert_eq!(cache.queue[0].op, Op::Patch);
        let remote = Item {
            title: "Server title".into(),
            status: "open".into(),
            ..cache.items[0].clone()
        };
        apply_upserts(&mut cache, &[remote]);
        assert_eq!(cache.items[0].title, "Task");
        assert_eq!(cache.items[0].status, "done");
    }

    #[test]
    fn create_then_done_keeps_a_follow_up_patch() {
        let mut cache = Cache::default();
        let item = cache.add_manual("Task".into(), "2026-12-03T00:00:00.000Z", "k".into());
        cache.complete(&item.id, "2026-12-03T03:00:00.000Z").unwrap();
        assert_eq!(cache.queue.len(), 1);
        assert_eq!(cache.queue[0].op, Op::Create);
        let body = outbound(&Op::Create, &cache.items[0]).unwrap().body.unwrap();
        assert_eq!(body["requested_by"], "Bro");
        assert!(body.get("status").is_none());
        assert_eq!(body["idempotency_key"], "k");
        let mut server = cache.items[0].clone();
        server.id = "server".into();
        server.status = "open".into();
        server.done_at = None;
        server.pending = false;
        ack_head(&mut cache, Some(server)).unwrap();
        assert_eq!(cache.items[0].id, "server");
        assert_eq!(cache.items[0].status, "done");
        assert_eq!(cache.queue[0].op, Op::Patch);
        assert_eq!(cache.queue[0].id, "server");
    }

    #[test]
    fn cancelling_an_unsent_create_drops_it() {
        let mut cache = Cache::default();
        let item = cache.add_manual("Nope".into(), "2026-12-03T00:00:00.000Z", "k".into());
        cache.cancel(&item.id).unwrap();
        assert!(cache.items.is_empty());
        assert!(cache.queue.is_empty());
    }

    #[test]
    fn replace_all_keeps_pending_local_edits() {
        let mut cache = Cache::default();
        let item = cache.add_manual("Local".into(), "2026-12-03T00:00:00.000Z", "k".into());
        let mut server = item.clone();
        server.id = "server".into();
        ack_head(&mut cache, Some(server.clone())).unwrap();
        cache
            .edit("server", "Edited".into(), None, None, None, "low".into(), "2026-12-03T04:00:00.000Z")
            .unwrap();
        let mut other = server.clone();
        other.id = "other".into();
        other.title = "From mailbox".into();
        let mut stale = server.clone();
        stale.title = "Old server title".into();
        apply_replace(&mut cache, vec![stale, other]);
        let edited = cache.items.iter().find(|i| i.id == "server").unwrap();
        assert_eq!(edited.title, "Edited");
        assert!(cache.items.iter().any(|i| i.id == "other"));
    }

    #[test]
    fn snooze_sets_remind_at_on_the_patch() {
        let item = new_manual("server".into(), "Task".into(), "2026-12-03T00:00:00.000Z", "k".into());
        let mut item = item;
        item.pending = false;
        let mut cache = cache_with(item, Op::Patch);
        cache.queue.clear();
        cache
            .snooze("server", "2026-12-04T01:00:00.000Z", "2026-12-03T02:00:00.000Z")
            .unwrap();
        let body = outbound(&cache.queue[0].op, &cache.items[0]).unwrap().body.unwrap();
        assert_eq!(body["remind_at"], "2026-12-04T01:00:00.000Z");
        assert_eq!(body["status"], "open");
    }
}
