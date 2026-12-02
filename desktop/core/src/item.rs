use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub due_at: Option<String>,
    pub remind_at: Option<String>,
    pub priority: String,
    pub source_bot: String,
    pub requested_by: String,
    pub asked_in_chat: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub done_at: Option<String>,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub pending_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Create,
    Patch,
    Delete,
}

pub fn new_manual(id: String, title: String, now: &str, idempotency_key: String) -> Item {
    Item {
        id,
        title,
        notes: None,
        due_at: None,
        remind_at: None,
        priority: "normal".into(),
        source_bot: "manual".into(),
        requested_by: "Bro".into(),
        asked_in_chat: "added in widget".into(),
        status: "open".into(),
        created_at: now.into(),
        updated_at: now.into(),
        done_at: None,
        idempotency_key: Some(idempotency_key),
        pending: true,
        pending_error: None,
    }
}
