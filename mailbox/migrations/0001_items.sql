CREATE TABLE items (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  notes TEXT,
  due_at TEXT,
  remind_at TEXT,
  priority TEXT NOT NULL DEFAULT 'normal',
  source_bot TEXT NOT NULL,
  requested_by TEXT NOT NULL DEFAULT 'Bro',
  asked_in_chat TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'open',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  done_at TEXT,
  idempotency_key TEXT
);

CREATE UNIQUE INDEX items_idempotency
  ON items(source_bot, idempotency_key)
  WHERE idempotency_key IS NOT NULL;

CREATE INDEX items_status_updated ON items(status, updated_at);
CREATE INDEX items_remind ON items(status, remind_at);
