export interface Env {
  DB: D1Database;
  WIDGET_KEY?: string;
  RATE_LIMIT_PER_MINUTE?: string;
  TOMORROW_HOUR_MYT?: string;
  DESKLIST_ALLOW_TEST_CLOCK?: string;
  TEST_MIGRATIONS?: unknown;
  [key: string]: unknown;
}

export interface Item {
  id: string;
  title: string;
  notes: string | null;
  due_at: string | null;
  remind_at: string | null;
  priority: "high" | "normal" | "low";
  source_bot: string;
  requested_by: string;
  asked_in_chat: string;
  status: "open" | "done" | "cancelled";
  created_at: string;
  updated_at: string;
  done_at: string | null;
  idempotency_key: string | null;
}

export type Principal =
  | { kind: "widget" }
  | { kind: "bot"; sourceBot: string };

export interface CreateInput {
  title: string;
  notes: string | null;
  due_at: string | null;
  remind_at: string | null;
  priority: "high" | "normal" | "low";
  source_bot: string;
  requested_by: "Bro";
  asked_in_chat: string;
  idempotency_key: string | null;
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
    readonly extra?: Record<string, unknown>,
  ) {
    super(message);
  }
}
