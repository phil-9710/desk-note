import type { CreateInput, Env, Item } from "./types";
import { ApiError } from "./types";
import { sameCreate } from "./validate";

const COLUMNS =
  "id, title, notes, due_at, remind_at, priority, source_bot, requested_by, asked_in_chat, status, created_at, updated_at, done_at, idempotency_key";

export async function getItem(env: Env, id: string): Promise<Item | null> {
  const row = await env.DB.prepare(`SELECT ${COLUMNS} FROM items WHERE id = ?`).bind(id).first<Item>();
  return row ?? null;
}

export async function findByIdempotency(
  env: Env,
  sourceBot: string,
  key: string,
): Promise<Item | null> {
  const row = await env.DB.prepare(
    `SELECT ${COLUMNS} FROM items WHERE source_bot = ? AND idempotency_key = ?`,
  )
    .bind(sourceBot, key)
    .first<Item>();
  return row ?? null;
}

export async function listItems(
  env: Env,
  status: "open" | "done" | "cancelled" | "all",
  sourceBot: string | null,
): Promise<Item[]> {
  const { results } = await env.DB.prepare(
    `SELECT ${COLUMNS} FROM items
     WHERE (? = 'all' OR status = ?)
       AND (? IS NULL OR source_bot = ?)
     ORDER BY due_at IS NULL, due_at ASC, created_at ASC, id ASC`,
  )
    .bind(status, status, sourceBot, sourceBot)
    .all<Item>();
  return results ?? [];
}

export async function changesSince(env: Env, since: string): Promise<Item[]> {
  const { results } = await env.DB.prepare(
    `SELECT ${COLUMNS} FROM items WHERE updated_at >= ? ORDER BY updated_at ASC, id ASC`,
  )
    .bind(since)
    .all<Item>();
  return results ?? [];
}

export interface WriteResult {
  status: 200 | 201 | 409;
  duplicate: boolean;
  item: Item;
}

export async function createItem(env: Env, input: CreateInput, now: string): Promise<WriteResult> {
  if (input.idempotency_key) {
    const existing = await findByIdempotency(env, input.source_bot, input.idempotency_key);
    if (existing) return classifyExisting(existing, input);
  }
  const id = crypto.randomUUID();
  try {
    await env.DB.prepare(
      `INSERT INTO items (${COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, NULL, ?)`,
    )
      .bind(
        id,
        input.title,
        input.notes,
        input.due_at,
        input.remind_at,
        input.priority,
        input.source_bot,
        input.requested_by,
        input.asked_in_chat,
        now,
        now,
        input.idempotency_key,
      )
      .run();
  } catch (err) {
    if (input.idempotency_key && isUniqueError(err)) {
      const existing = await findByIdempotency(env, input.source_bot, input.idempotency_key);
      if (existing) return classifyExisting(existing, input);
    }
    throw err;
  }
  const item = await getItem(env, id);
  if (!item) throw new ApiError(500, "internal", "Insert did not return a row");
  return { status: 201, duplicate: false, item };
}

function classifyExisting(existing: Item, input: CreateInput): WriteResult {
  if (sameCreate(existing, input)) return { status: 200, duplicate: true, item: existing };
  throw new ApiError(409, "idempotency_conflict", "This idempotency key was already used with a different body", {
    item: existing,
  });
}

export interface BatchRow {
  kind: "created" | "duplicate" | "conflict" | "skipped";
  item?: Item;
}

/**
 * All-or-nothing. A conflict or a repeated key in the same batch writes nothing.
 * Duplicates of an already-stored matching body are fine and are returned with the existing row.
 */
export async function insertMany(env: Env, inputs: CreateInput[], now: string): Promise<BatchRow[]> {
  const seen = new Set<string>();
  const planned: Array<{ input: CreateInput; existing: Item | null; conflict: boolean; id: string }> = [];
  let blocked = false;
  for (const input of inputs) {
    const dedupe = input.idempotency_key ? `${input.source_bot}\0${input.idempotency_key}` : null;
    if (dedupe && seen.has(dedupe)) {
      blocked = true;
      planned.push({ input, existing: null, conflict: true, id: "" });
      continue;
    }
    if (dedupe) seen.add(dedupe);
    const existing = input.idempotency_key
      ? await findByIdempotency(env, input.source_bot, input.idempotency_key)
      : null;
    const conflict = Boolean(existing && !sameCreate(existing, input));
    if (conflict) blocked = true;
    planned.push({ input, existing, conflict, id: crypto.randomUUID() });
  }
  if (blocked) {
    return planned.map((p) =>
      p.conflict
        ? { kind: "conflict", item: p.existing ?? undefined }
        : { kind: "skipped" },
    );
  }
  const statements = planned
    .filter((p) => !p.existing)
    .map((p) =>
      env.DB.prepare(
        `INSERT INTO items (${COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, NULL, ?)`,
      ).bind(
        p.id,
        p.input.title,
        p.input.notes,
        p.input.due_at,
        p.input.remind_at,
        p.input.priority,
        p.input.source_bot,
        p.input.requested_by,
        p.input.asked_in_chat,
        now,
        now,
        p.input.idempotency_key,
      ),
    );
  if (statements.length > 0) {
    try {
      await env.DB.batch(statements);
    } catch (err) {
      if (!isUniqueError(err)) throw err;
      throw new ApiError(409, "idempotency_conflict", "Idempotency key raced with another write; retry the batch");
    }
  }
  const results: BatchRow[] = [];
  for (const p of planned) {
    if (p.existing) {
      results.push({ kind: "duplicate", item: p.existing });
      continue;
    }
    const item = await getItem(env, p.id);
    if (!item) throw new ApiError(500, "internal", "Insert did not return a row");
    results.push({ kind: "created", item });
  }
  return results;
}

export async function patchItem(
  env: Env,
  id: string,
  patch: {
    title?: string;
    notes?: string | null;
    due_at?: string | null;
    remind_at?: string | null;
    priority?: Item["priority"];
    status?: Item["status"];
  },
  now: string,
): Promise<Item> {
  const existing = await getItem(env, id);
  if (!existing) throw new ApiError(404, "not_found", "Item not found");
  const sets: string[] = [];
  const binds: Array<string | null> = [];
  const assign = (column: string, value: string | null) => {
    sets.push(`${column} = ?`);
    binds.push(value);
  };
  if (patch.title !== undefined) assign("title", patch.title);
  if (patch.notes !== undefined) assign("notes", patch.notes);
  if (patch.due_at !== undefined) assign("due_at", patch.due_at);
  if (patch.remind_at !== undefined) assign("remind_at", patch.remind_at);
  if (patch.priority !== undefined) assign("priority", patch.priority);
  if (patch.status !== undefined) {
    assign("status", patch.status);
    if (patch.status === "done") assign("done_at", now);
    else if (patch.status === "open") assign("done_at", null);
  }
  assign("updated_at", now);
  binds.push(id);
  await env.DB.prepare(`UPDATE items SET ${sets.join(", ")} WHERE id = ?`).bind(...binds).run();
  const item = await getItem(env, id);
  if (!item) throw new ApiError(404, "not_found", "Item not found");
  return item;
}

export async function snoozeItem(env: Env, id: string, remindAt: string, now: string): Promise<Item> {
  const existing = await getItem(env, id);
  if (!existing) throw new ApiError(404, "not_found", "Item not found");
  if (existing.status !== "open") throw new ApiError(400, "not_open", "Only open items can be snoozed");
  await env.DB.prepare(`UPDATE items SET remind_at = ?, updated_at = ? WHERE id = ?`)
    .bind(remindAt, now, id)
    .run();
  const item = await getItem(env, id);
  if (!item) throw new ApiError(404, "not_found", "Item not found");
  return item;
}

export async function cancelItem(env: Env, id: string, now: string): Promise<Item> {
  const existing = await getItem(env, id);
  if (!existing) throw new ApiError(404, "not_found", "Item not found");
  await env.DB.prepare(`UPDATE items SET status = 'cancelled', updated_at = ? WHERE id = ?`)
    .bind(now, id)
    .run();
  const item = await getItem(env, id);
  if (!item) throw new ApiError(404, "not_found", "Item not found");
  return item;
}

function isUniqueError(err: unknown): boolean {
  const msg = err instanceof Error ? err.message : String(err);
  return msg.includes("UNIQUE") || msg.includes("unique");
}
