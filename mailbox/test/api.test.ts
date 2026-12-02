import { applyD1Migrations, env, SELF } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";

const WIDGET = "test-widget-key";
const YELLO = "test-yello-key";
const NED = "test-ned-key";
const FIN = "test-fin-key";
const NOW = "2026-12-03T00:30:00.000Z";

beforeEach(async () => {
  await applyD1Migrations(env.DB, env.TEST_MIGRATIONS);
  await env.DB.prepare("DELETE FROM items").run();
  const reset = await api("/__test/reset", { method: "POST", key: WIDGET });
  expect(reset.status).toBe(200);
});

describe("health and auth", () => {
  it("accepts a valid key and rejects missing or unknown keys", async () => {
    const ok = await api("/health", { key: WIDGET });
    expect(ok.status).toBe(200);
    expect(ok.json.ok).toBe(true);
    expect(ok.json.service).toBe("desklist");
    expect(ok.text).not.toContain(WIDGET);

    const bot = await api("/health", { key: YELLO });
    expect(bot.status).toBe(200);

    expect((await api("/health")).status).toBe(401);
    expect((await api("/health", { key: "revoked-yello-key" })).status).toBe(401);
    expect((await api("/health", { key: NED })).status).toBe(200);
  });

  it("does not offer CORS writes", async () => {
    const res = await api("/items", { method: "OPTIONS", key: WIDGET });
    expect(res.status).toBe(404);
    expect(res.headers.get("access-control-allow-origin")).toBeNull();
  });
});

describe("explicit ask", () => {
  it("rejects a bot post without asked_in_chat", async () => {
    const missing = await api("/items", { method: "POST", key: YELLO, body: { title: "Pay rent" }, now: NOW });
    expect(missing.status).toBe(400);
    expect(missing.json.error).toBe("asked_in_chat_required");

    const blank = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Pay rent", asked_in_chat: "   " },
      now: NOW,
    });
    expect(blank.status).toBe(400);

    const list = await api("/items", { key: WIDGET });
    expect(list.json.items).toEqual([]);
  });

  it("stores requested_by as Bro and binds source_bot to the key", async () => {
    const created = await api("/items", {
      method: "POST",
      key: YELLO,
      body: {
        title: "Pay rent",
        asked_in_chat: "Bro said add rent to the widget",
        requested_by: "Ned",
        source_bot: "yello",
      },
      now: NOW,
    });
    expect(created.status).toBe(201);
    expect(created.json.item.requested_by).toBe("Bro");
    expect(created.json.item.source_bot).toBe("yello");

    const omitted = await api("/items", {
      method: "POST",
      key: NED,
      body: { title: "Lease follow-up", asked_in_chat: "pin the lease on the PC" },
      now: NOW,
    });
    expect(omitted.status).toBe(201);
    expect(omitted.json.item.requested_by).toBe("Bro");
    expect(omitted.json.item.source_bot).toBe("ned");

    const pretend = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Nope", asked_in_chat: "add this", source_bot: "ned" },
      now: NOW,
    });
    expect(pretend.status).toBe(400);
    expect(pretend.json.error).toBe("source_bot_mismatch");
  });

  it("forces the widget key to source_bot manual", async () => {
    const created = await api("/items", {
      method: "POST",
      key: WIDGET,
      body: { title: "Buy milk", source_bot: "yello" },
      now: NOW,
    });
    expect(created.status).toBe(201);
    expect(created.json.item.source_bot).toBe("manual");
    expect(created.json.item.requested_by).toBe("Bro");
    expect(created.json.item.asked_in_chat).toBe("added in widget");
  });
});

describe("time and idempotency", () => {
  it("stores MYT local datetimes as UTC", async () => {
    const created = await api("/items", {
      method: "POST",
      key: YELLO,
      body: {
        title: "Call the bank",
        asked_in_chat: "remind me on the PC at 6pm",
        due_at: "2026-12-03 18:00",
        remind_at: "2026-12-03T18:00:00+08:00",
      },
      now: NOW,
    });
    expect(created.status).toBe(201);
    expect(created.json.item.due_at).toBe("2026-12-03T10:00:00.000Z");
    expect(created.json.item.remind_at).toBe("2026-12-03T10:00:00.000Z");

    const fetched = await api(`/items/${created.json.item.id}`, { key: WIDGET });
    expect(fetched.json.item.due_at).toBe("2026-12-03T10:00:00.000Z");
  });

  it("creates a batch once and replays the same keys as duplicates", async () => {
    const items = [1, 2, 3].map((n) => ({
      title: `Task ${n}`,
      asked_in_chat: "compile my list into the widget",
      idempotency_key: `batch-${n}`,
      priority: n === 1 ? "high" : "normal",
    }));
    const first = await api("/items", { method: "POST", key: YELLO, body: { items }, now: NOW });
    expect(first.status).toBe(201);
    expect(first.json.results).toHaveLength(3);
    expect(first.json.results.every((r: { status: string }) => r.status === "created")).toBe(true);

    const again = await api("/items", { method: "POST", key: YELLO, body: { items }, now: NOW });
    expect(again.status).toBe(200);
    expect(again.json.results.every((r: { status: string }) => r.status === "duplicate")).toBe(true);
    const ids = new Set(again.json.results.map((r: { item: { id: string } }) => r.item.id));
    expect(ids.size).toBe(3);

    const list = await api("/items?status=all", { key: WIDGET });
    expect(list.json.items).toHaveLength(3);
  });

  it("returns 409 when the same idempotency key is reused with a different body", async () => {
    const first = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Original", asked_in_chat: "add this", idempotency_key: "same" },
      now: NOW,
      headers: { "Idempotency-Key": "same" },
    });
    expect(first.status).toBe(201);

    const conflict = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Changed", asked_in_chat: "add this", idempotency_key: "same" },
      now: NOW,
    });
    expect(conflict.status).toBe(409);
    expect(conflict.json.error).toBe("idempotency_conflict");
    expect(conflict.json.item.title).toBe("Original");

    const equivalent = await api("/items", {
      method: "POST",
      key: YELLO,
      body: {
        title: "Original",
        asked_in_chat: "add this",
        idempotency_key: "same-time",
        due_at: "2026-12-03T18:00:00+08:00",
      },
      now: NOW,
    });
    expect(equivalent.status).toBe(201);
    const replay = await api("/items", {
      method: "POST",
      key: YELLO,
      body: {
        title: "Original",
        asked_in_chat: "add this",
        idempotency_key: "same-time",
        due_at: "2026-12-03 18:00",
      },
      now: NOW,
    });
    expect(replay.status).toBe(200);
    expect(replay.json.duplicate).toBe(true);

    const before = await api("/items?status=all", { key: WIDGET });
    const batch = await api("/items", {
      method: "POST",
      key: YELLO,
      body: {
        items: [
          { title: "Keep me", asked_in_chat: "add this", idempotency_key: "new-ok" },
          { title: "Changed again", asked_in_chat: "add this", idempotency_key: "same" },
        ],
      },
      now: NOW,
    });
    expect(batch.status).toBe(409);
    const after = await api("/items?status=all", { key: WIDGET });
    expect(after.json.items).toHaveLength(before.json.items.length);
  });
});

describe("mutations, snooze, and sync", () => {
  it("sets done_at when finished and clears it when reopened", async () => {
    const created = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "File the form", asked_in_chat: "add this to the widget" },
      now: NOW,
    });
    const id = created.json.item.id as string;
    const done = await api(`/items/${id}`, {
      method: "PATCH",
      key: WIDGET,
      body: { status: "done" },
      now: "2026-12-03T02:00:00.000Z",
    });
    expect(done.status).toBe(200);
    expect(done.json.item.status).toBe("done");
    expect(done.json.item.done_at).toBe("2026-12-03T02:00:00.000Z");

    const open = await api("/items?status=open", { key: YELLO });
    expect(open.json.items.find((item: { id: string }) => item.id === id)).toBeUndefined();

    const changes = await api("/items/changes?since=2026-12-03T00:30:00.000Z", { key: YELLO });
    expect(changes.status).toBe(200);
    expect(changes.json.items.find((item: { id: string }) => item.id === id)?.status).toBe("done");

    const reopened = await api(`/items/${id}`, {
      method: "PATCH",
      key: WIDGET,
      body: { status: "open" },
      now: "2026-12-03T03:00:00.000Z",
    });
    expect(reopened.json.item.status).toBe("open");
    expect(reopened.json.item.done_at).toBeNull();
  });

  it("snoozes 15m, 1h, and tomorrow 09:00 MYT", async () => {
    const created = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Standup notes", asked_in_chat: "remind me on the PC" },
      now: NOW,
    });
    const id = created.json.item.id as string;

    const quarter = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: WIDGET,
      body: { for: "15m" },
      now: NOW,
    });
    expect(quarter.json.item.remind_at).toBe("2026-12-03T00:45:00.000Z");
    expect(quarter.json.item.status).toBe("open");

    const hour = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: NED,
      body: { for: "1h" },
      now: NOW,
    });
    expect(hour.json.item.remind_at).toBe("2026-12-03T01:30:00.000Z");

    const tomorrow = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: WIDGET,
      body: { for: "tomorrow" },
      now: NOW,
    });
    // 2026-12-03T00:30:00Z is 08:30 MYT, so tomorrow is 4 Dec 09:00 MYT.
    expect(tomorrow.json.item.remind_at).toBe("2026-12-04T01:00:00.000Z");

    const afterMidnight = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: WIDGET,
      body: { for: "tomorrow" },
      now: "2026-12-03T16:30:00.000Z",
    });
    // 16:30Z is 00:30 MYT on 4 Dec, so tomorrow is 5 Dec 09:00 MYT.
    expect(afterMidnight.json.item.remind_at).toBe("2026-12-05T01:00:00.000Z");

    const atNine = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: WIDGET,
      body: { for: "tomorrow" },
      now: "2026-12-03T01:00:00.000Z",
    });
    expect(atNine.json.item.remind_at).toBe("2026-12-04T01:00:00.000Z");

    const bad = await api(`/items/${id}/snooze`, {
      method: "POST",
      key: WIDGET,
      body: { for: "2h" },
      now: NOW,
    });
    expect(bad.status).toBe(400);
  });

  it("lets the widget cancel and refuses bot DELETE", async () => {
    const created = await api("/items", {
      method: "POST",
      key: YELLO,
      body: { title: "Scratch", asked_in_chat: "add this" },
      now: NOW,
    });
    const id = created.json.item.id as string;
    const denied = await api(`/items/${id}`, { method: "DELETE", key: YELLO });
    expect(denied.status).toBe(403);

    const cancelled = await api(`/items/${id}`, { method: "PATCH", key: YELLO, body: { status: "cancelled" }, now: NOW });
    expect(cancelled.json.item.status).toBe("cancelled");

    const open = await api("/items?status=open", { key: WIDGET });
    expect(open.json.items).toEqual([]);

    const removed = await api(`/items/${id}`, { method: "DELETE", key: WIDGET, now: NOW });
    expect(removed.status).toBe(200);
    expect(removed.json.item.status).toBe("cancelled");
  });

  it("rejects a changes cursor that is missing or too old", async () => {
    expect((await api("/items/changes", { key: WIDGET })).status).toBe(400);
    const old = await api("/items/changes?since=2020-01-01T00:00:00.000Z", { key: WIDGET, now: NOW });
    expect(old.status).toBe(400);
    expect(old.json.error).toBe("since_too_old");
  });
});

describe("rate limit", () => {
  it("returns 429 after the per-key burst", async () => {
    let last = 0;
    for (let i = 0; i < 12; i++) {
      last = (await api("/health", { key: FIN })).status;
      expect(last).toBe(200);
    }
    const blocked = await api("/health", { key: FIN });
    expect(blocked.status).toBe(429);
    expect(blocked.json.error).toBe("rate_limited");
    expect(blocked.headers.get("retry-after")).toBeTruthy();
    expect((await api("/health", { key: WIDGET })).status).toBe(200);
  });
});

async function api(
  path: string,
  opts: {
    method?: string;
    key?: string;
    body?: unknown;
    now?: string;
    headers?: Record<string, string>;
  } = {},
) {
  const headers = new Headers(opts.headers);
  if (opts.key) headers.set("Authorization", `Bearer ${opts.key}`);
  if (opts.now) headers.set("x-desklist-now", opts.now);
  let body: string | undefined;
  if (opts.body !== undefined) {
    headers.set("content-type", "application/json");
    body = JSON.stringify(opts.body);
  }
  const res = await SELF.fetch(`http://desklist.test${path}`, {
    method: opts.method ?? "GET",
    headers,
    body,
  });
  const text = await res.text();
  let json: Record<string, any> = {};
  if (text) {
    try {
      json = JSON.parse(text);
    } catch {
      json = { raw: text };
    }
  }
  return { status: res.status, json, text, headers: res.headers };
}
