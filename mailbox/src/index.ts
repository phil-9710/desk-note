import { authenticate, bearerToken, loadKeys, tokenHash } from "./auth";
import { cancelItem, changesSince, createItem, getItem, insertMany, listItems, patchItem, snoozeItem } from "./db";
import { resetRateLimits, takeToken } from "./rate-limit";
import { ApiError } from "./types";
import type { Env, Principal } from "./types";
import { addMinutes, parseDateTime, tomorrowAtMyt } from "./time";
import { asRecord, normalizeCreate, parsePatch, parseStatusFilter } from "./validate";

const SINCE_MAX_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_BODY = 1_000_000;
const MAX_BATCH = 50;

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const url = new URL(request.url);
    const started = Date.now();
    let status = 500;
    try {
      const response = await route(request, env, url);
      status = response.status;
      return response;
    } catch (err) {
      const response = errorResponse(err);
      status = response.status;
      return response;
    } finally {
      // Path and status only. Never log Authorization or the bearer token.
      console.log(
        JSON.stringify({
          at: "desklist",
          method: request.method,
          path: url.pathname,
          status,
          ms: Date.now() - started,
        }),
      );
    }
  },
};

async function route(request: Request, env: Env, url: URL): Promise<Response> {
  if (request.method === "OPTIONS") {
    return json({ error: "not_found", message: "Not found" }, 404);
  }

  const testMode = env.DESKLIST_ALLOW_TEST_CLOCK === "1";
  if (testMode && url.pathname === "/__test/reset" && request.method === "POST") {
    const principal = await requirePrincipal(request, env);
    if (principal.kind !== "widget") {
      throw new ApiError(403, "widget_only", "Only the widget key can reset test state");
    }
    resetRateLimits();
    return json({ ok: true });
  }

  await enforceRateLimit(request, env);

  const principal = await requirePrincipal(request, env);
  const now = resolveNow(request, env);

  if (url.pathname === "/health" && request.method === "GET") {
    return json({ ok: true, service: "desklist", time: now.toISOString() });
  }

  if (url.pathname === "/items" && request.method === "GET") {
    const status = parseStatusFilter(url.searchParams.get("status"));
    const source = url.searchParams.get("source_bot");
    if (source !== null && !/^[a-z][a-z0-9_]{0,31}$/.test(source)) {
      throw new ApiError(400, "source_bot", "source_bot filter is invalid");
    }
    const items = await listItems(env, status, source);
    return json({ items, server_time: now.toISOString() });
  }

  if (url.pathname === "/items/changes" && request.method === "GET") {
    const sinceRaw = url.searchParams.get("since");
    if (!sinceRaw) throw new ApiError(400, "since_required", "since is required");
    const since = parseDateTime(sinceRaw);
    if (!since) throw new ApiError(400, "since_invalid", "since must be a UTC datetime");
    if (now.getTime() - new Date(since).getTime() > SINCE_MAX_MS) {
      throw new ApiError(400, "since_too_old", "since is older than 7 days; do a full sync");
    }
    const items = await changesSince(env, since);
    return json({ items, server_time: now.toISOString() });
  }

  if (url.pathname === "/items" && request.method === "POST") {
    const body = await readJson(request);
    const record = asRecord(body);
    if (!record) throw new ApiError(400, "body", "JSON object expected");
    if (Array.isArray(record.items)) return postBatch(env, principal, record, now);
    const input = normalizeCreate(record, principal, request.headers.get("Idempotency-Key"));
    const result = await createItem(env, input, now.toISOString());
    return json({ item: result.item, duplicate: result.duplicate }, result.status);
  }

  const itemMatch = /^\/items\/([^/]+)$/.exec(url.pathname);
  if (itemMatch) {
    const id = decodeURIComponent(itemMatch[1] ?? "");
    if (request.method === "GET") {
      const item = await getItem(env, id);
      if (!item) throw new ApiError(404, "not_found", "Item not found");
      return json({ item });
    }
    if (request.method === "PATCH") {
      const record = asRecord(await readJson(request));
      if (!record) throw new ApiError(400, "body", "JSON object expected");
      const patch = parsePatch(record);
      const item = await patchItem(env, id, patch, now.toISOString());
      return json({ item });
    }
    if (request.method === "DELETE") {
      if (principal.kind !== "widget") {
        throw new ApiError(403, "widget_only", "Only the widget key can delete; bots can PATCH status to cancelled");
      }
      const item = await cancelItem(env, id, now.toISOString());
      return json({ item });
    }
  }

  const snoozeMatch = /^\/items\/([^/]+)\/snooze$/.exec(url.pathname);
  if (snoozeMatch && request.method === "POST") {
    const id = decodeURIComponent(snoozeMatch[1] ?? "");
    const record = asRecord(await readJson(request));
    if (!record) throw new ApiError(400, "body", "JSON object expected");
    const remindAt = resolveSnooze(record, now, tomorrowHour(env));
    const item = await snoozeItem(env, id, remindAt, now.toISOString());
    return json({ item });
  }

  throw new ApiError(404, "not_found", "Not found");
}

async function postBatch(env: Env, principal: Principal, body: unknown, now: Date): Promise<Response> {
  const record = asRecord(body);
  const items = record?.items;
  if (!Array.isArray(items) || items.length === 0) {
    throw new ApiError(400, "items", "items must be a non-empty array");
  }
  if (items.length > MAX_BATCH) throw new ApiError(400, "items", `A batch can contain at most ${MAX_BATCH} items`);
  if (record && Object.keys(record).some((k) => k !== "items")) {
    throw new ApiError(400, "unknown_field", "Batch body only accepts items");
  }
  const normalized = [];
  const errors: Array<{ status: "error" | "ok"; error?: string; message?: string }> = [];
  let failed = false;
  for (const entry of items) {
    const itemRecord = asRecord(entry);
    if (!itemRecord) {
      failed = true;
      errors.push({ status: "error", error: "body", message: "Each item must be an object" });
      normalized.push(null);
      continue;
    }
    try {
      normalized.push(normalizeCreate(itemRecord, principal, null));
      errors.push({ status: "ok" });
    } catch (err) {
      failed = true;
      normalized.push(null);
      if (err instanceof ApiError) errors.push({ status: "error", error: err.code, message: err.message });
      else errors.push({ status: "error", error: "internal", message: "Could not read item" });
    }
  }
  if (failed) {
    return json(
      {
        error: "validation",
        message: "Batch was not saved",
        results: errors.map((e) => (e.status === "error" ? e : { status: "skipped" })),
      },
      400,
    );
  }
  const inputs = normalized.filter((x): x is NonNullable<typeof x> => x !== null);
  const rows = await insertMany(env, inputs, now.toISOString());
  const conflict = rows.some((r) => r.kind === "conflict");
  const results = rows.map((r) => {
    if (r.kind === "created") return { status: "created", item: r.item };
    if (r.kind === "duplicate") return { status: "duplicate", item: r.item };
    if (r.kind === "conflict") {
      return { status: "conflict", item: r.item, message: "Idempotency key was already used with a different body" };
    }
    return { status: "skipped" };
  });
  if (conflict) {
    return json({ error: "idempotency_conflict", message: "Batch was not saved", results }, 409);
  }
  const allCreated = rows.every((r) => r.kind === "created");
  return json({ results }, allCreated ? 201 : 200);
}

function resolveSnooze(body: Record<string, unknown>, now: Date, hour: number): string {
  const extra = Object.keys(body).filter((k) => k !== "for" && k !== "until");
  if (extra.length > 0) throw new ApiError(400, "unknown_field", `Unknown field: ${extra[0]}`);
  const hasFor = body.for !== undefined;
  const hasUntil = body.until !== undefined;
  if (hasFor === hasUntil) {
    throw new ApiError(400, "snooze", "Send either for (15m, 1h, tomorrow) or until");
  }
  if (hasFor) {
    if (body.for === "15m") return addMinutes(now, 15);
    if (body.for === "1h") return addMinutes(now, 60);
    if (body.for === "tomorrow") return tomorrowAtMyt(now, hour);
    throw new ApiError(400, "snooze", "for must be 15m, 1h, or tomorrow");
  }
  if (typeof body.until !== "string") throw new ApiError(400, "until", "until must be a datetime");
  const parsed = parseDateTime(body.until);
  if (!parsed) throw new ApiError(400, "until", "until must be an ISO datetime or MYT local time");
  return parsed;
}

async function requirePrincipal(request: Request, env: Env): Promise<Principal> {
  const loaded = loadKeys(env);
  if (loaded.misconfigured || loaded.keys.length === 0) {
    console.log(JSON.stringify({ at: "desklist", error: "misconfigured" }));
    throw new ApiError(503, "misconfigured", "Mailbox keys are not configured");
  }
  const token = bearerToken(request);
  if (!token) throw new ApiError(401, "unauthorized", "Missing bearer token");
  const principal = authenticate(token, loaded.keys);
  if (!principal) throw new ApiError(401, "unauthorized", "Unknown key");
  return principal;
}

async function enforceRateLimit(request: Request, env: Env): Promise<void> {
  const token = bearerToken(request) ?? "anonymous";
  const id = token === "anonymous" ? "anonymous" : await tokenHash(token);
  const decision = takeToken(id, rateLimitPerMinute(env), Date.now());
  if (!decision.ok) {
    throw new ApiError(429, "rate_limited", "Too many requests", { retryAfter: decision.retryAfter });
  }
}

function resolveNow(request: Request, env: Env): Date {
  if (env.DESKLIST_ALLOW_TEST_CLOCK === "1") {
    const header = request.headers.get("x-desklist-now");
    if (header) {
      const parsed = parseDateTime(header);
      if (!parsed) throw new ApiError(400, "clock", "x-desklist-now is not a valid datetime");
      return new Date(parsed);
    }
  }
  return new Date();
}

function rateLimitPerMinute(env: Env): number {
  const raw = env.RATE_LIMIT_PER_MINUTE;
  if (typeof raw !== "string") return 60;
  const n = Number(raw);
  if (!Number.isFinite(n) || n < 1) return 60;
  return Math.floor(n);
}

function tomorrowHour(env: Env): number {
  const raw = env.TOMORROW_HOUR_MYT;
  if (typeof raw !== "string" || raw.trim() === "") return 9;
  const n = Number(raw);
  if (!Number.isInteger(n) || n < 0 || n > 23) return 9;
  return n;
}

async function readJson(request: Request): Promise<unknown> {
  const length = Number(request.headers.get("content-length") ?? "0");
  if (Number.isFinite(length) && length > MAX_BODY) throw new ApiError(413, "body", "Body is too large");
  const type = request.headers.get("content-type") ?? "";
  if (!type.toLowerCase().includes("application/json")) {
    throw new ApiError(415, "content_type", "Content-Type must be application/json");
  }
  const text = await request.text();
  if (text.length > MAX_BODY) throw new ApiError(413, "body", "Body is too large");
  try {
    return JSON.parse(text);
  } catch {
    throw new ApiError(400, "json", "Body is not valid JSON");
  }
}

function errorResponse(err: unknown): Response {
  if (err instanceof ApiError) {
    const headers: Record<string, string> = {};
    const retry = err.extra?.retryAfter;
    if (typeof retry === "number") headers["retry-after"] = String(retry);
    return json({ error: err.code, message: err.message, ...(err.extra ?? {}) }, err.status, headers);
  }
  console.log(JSON.stringify({ at: "desklist", error: "internal" }));
  return json({ error: "internal", message: "Internal error" }, 500);
}

function json(data: unknown, status = 200, extraHeaders: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
      ...extraHeaders,
    },
  });
}
