import type { CreateInput, Item, Principal } from "./types";
import { ApiError } from "./types";
import { parseDateTime } from "./time";

const PRIORITIES = new Set(["high", "normal", "low"]);
const STATUSES = new Set(["open", "done", "cancelled"]);
const CREATE_FIELDS = new Set([
  "title",
  "notes",
  "due_at",
  "remind_at",
  "priority",
  "source_bot",
  "requested_by",
  "asked_in_chat",
  "idempotency_key",
]);

export function unknownFields(body: Record<string, unknown>, allowed: Set<string>): string | null {
  for (const key of Object.keys(body)) {
    if (!allowed.has(key)) return key;
  }
  return null;
}

export function asRecord(value: unknown): Record<string, unknown> | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  return value as Record<string, unknown>;
}

export function normalizeCreate(
  body: Record<string, unknown>,
  principal: Principal,
  idempotencyHeader: string | null,
): CreateInput {
  const extra = unknownFields(body, CREATE_FIELDS);
  if (extra) throw new ApiError(400, "unknown_field", `Unknown field: ${extra}`);

  const title = requiredText(body.title, "title", 200);
  let asked = optionalText(body.asked_in_chat, "asked_in_chat", 2000);
  let sourceBot: string;

  if (principal.kind === "bot") {
    if (!asked) throw new ApiError(400, "asked_in_chat_required", "asked_in_chat is required");
    if (body.source_bot !== undefined && body.source_bot !== principal.sourceBot) {
      throw new ApiError(400, "source_bot_mismatch", "source_bot does not match this key");
    }
    sourceBot = principal.sourceBot;
  } else {
    sourceBot = "manual";
    if (!asked) asked = "added in widget";
  }

  if (body.requested_by !== undefined && typeof body.requested_by !== "string") {
    throw new ApiError(400, "requested_by", "requested_by must be a string");
  }

  const priority = body.priority === undefined ? "normal" : body.priority;
  if (typeof priority !== "string" || !PRIORITIES.has(priority)) {
    throw new ApiError(400, "priority", "priority must be high, normal, or low");
  }

  const headerKey = cleanIdempotency(idempotencyHeader);
  const bodyKey = body.idempotency_key === undefined ? null : cleanIdempotency(body.idempotency_key);
  if (body.idempotency_key !== undefined && bodyKey === null) {
    throw new ApiError(400, "idempotency_key", "idempotency_key must be a non-empty string up to 200 characters");
  }
  if (headerKey && bodyKey && headerKey !== bodyKey) {
    throw new ApiError(400, "idempotency_key", "Idempotency-Key header does not match idempotency_key");
  }

  return {
    title,
    notes: optionalText(body.notes, "notes", 4000),
    due_at: optionalTime(body.due_at, "due_at"),
    remind_at: optionalTime(body.remind_at, "remind_at"),
    priority: priority as CreateInput["priority"],
    source_bot: sourceBot,
    requested_by: "Bro",
    asked_in_chat: asked,
    idempotency_key: bodyKey ?? headerKey,
  };
}

export function sameCreate(existing: Item, next: CreateInput): boolean {
  return (
    existing.title === next.title &&
    emptyToNull(existing.notes) === emptyToNull(next.notes) &&
    existing.due_at === next.due_at &&
    existing.remind_at === next.remind_at &&
    existing.priority === next.priority &&
    existing.asked_in_chat === next.asked_in_chat &&
    existing.requested_by === next.requested_by &&
    existing.source_bot === next.source_bot
  );
}

function requiredText(value: unknown, field: string, max: number): string {
  if (typeof value !== "string" || value.trim().length === 0) {
    throw new ApiError(400, `${field}_required`, `${field} is required`);
  }
  const trimmed = value.trim();
  if (trimmed.length > max) throw new ApiError(400, field, `${field} is too long`);
  return trimmed;
}

function optionalText(value: unknown, field: string, max: number): string | null {
  if (value === undefined || value === null) return null;
  if (typeof value !== "string") throw new ApiError(400, field, `${field} must be a string`);
  const trimmed = value.trim();
  if (trimmed.length === 0) return null;
  if (trimmed.length > max) throw new ApiError(400, field, `${field} is too long`);
  return trimmed;
}

function optionalTime(value: unknown, field: string): string | null {
  if (value === undefined || value === null || value === "") return null;
  if (typeof value !== "string") throw new ApiError(400, field, `${field} must be a datetime string`);
  const parsed = parseDateTime(value);
  if (!parsed) {
    throw new ApiError(400, field, `${field} must be an ISO datetime or MYT local time (YYYY-MM-DD HH:mm)`);
  }
  return parsed;
}

function cleanIdempotency(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (trimmed.length === 0 || trimmed.length > 200) return null;
  return trimmed;
}

function emptyToNull(value: string | null): string | null {
  if (value === null) return null;
  const trimmed = value.trim();
  return trimmed.length === 0 ? null : trimmed;
}

export function parseStatusFilter(value: string | null): "open" | "done" | "cancelled" | "all" {
  if (value === null || value === "" || value === "open") return "open";
  if (value === "done" || value === "cancelled" || value === "all") return value;
  throw new ApiError(400, "status", "status must be open, done, cancelled, or all");
}

export function parsePatch(body: Record<string, unknown>): {
  title?: string;
  notes?: string | null;
  due_at?: string | null;
  remind_at?: string | null;
  priority?: "high" | "normal" | "low";
  status?: "open" | "done" | "cancelled";
} {
  const allowed = new Set(["title", "notes", "due_at", "remind_at", "priority", "status"]);
  const extra = unknownFields(body, allowed);
  if (extra) throw new ApiError(400, "unknown_field", `Unknown field: ${extra}`);
  if (Object.keys(body).length === 0) throw new ApiError(400, "empty_patch", "PATCH body is empty");
  const patch: ReturnType<typeof parsePatch> = {};
  if ("title" in body) patch.title = requiredText(body.title, "title", 200);
  if ("notes" in body) patch.notes = optionalText(body.notes, "notes", 4000);
  if ("due_at" in body) patch.due_at = optionalTime(body.due_at, "due_at");
  if ("remind_at" in body) patch.remind_at = optionalTime(body.remind_at, "remind_at");
  if ("priority" in body) {
    if (typeof body.priority !== "string" || !PRIORITIES.has(body.priority)) {
      throw new ApiError(400, "priority", "priority must be high, normal, or low");
    }
    patch.priority = body.priority as "high" | "normal" | "low";
  }
  if ("status" in body) {
    if (typeof body.status !== "string" || !STATUSES.has(body.status)) {
      throw new ApiError(400, "status", "status must be open, done, or cancelled");
    }
    patch.status = body.status as "open" | "done" | "cancelled";
  }
  return patch;
}

export { PRIORITIES, STATUSES };
