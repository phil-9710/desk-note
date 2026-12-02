import { describe, expect, it } from "vitest";
import { badgeCount, groupOf } from "./group";
import { formatMyt, mytInputToUtc, utcToMytInput } from "./time";
import type { Item } from "./types";

function item(partial: Partial<Item>): Item {
  return {
    id: "1",
    title: "Task",
    notes: null,
    due_at: null,
    remind_at: null,
    priority: "normal",
    source_bot: "yello",
    requested_by: "Bro",
    asked_in_chat: "add this",
    status: "open",
    created_at: "2026-12-03T00:00:00.000Z",
    updated_at: "2026-12-03T00:00:00.000Z",
    done_at: null,
    idempotency_key: null,
    ...partial,
  };
}

describe("MYT conversion", () => {
  it("shifts a Malaysia wall clock by eight hours", () => {
    expect(mytInputToUtc("2026-12-03T18:00")).toBe("2026-12-03T10:00:00.000Z");
    expect(utcToMytInput("2026-12-03T10:00:00.000Z")).toBe("2026-12-03T18:00");
    expect(formatMyt("2026-12-03T10:00:00.000Z")).toContain("18:00");
    expect(formatMyt("2026-12-03T10:00:00.000Z")).toContain("MYT");
    expect(mytInputToUtc("2026-02-31T10:00")).toBeNull();
  });
});

describe("groups", () => {
  const now = new Date("2026-12-03T02:00:00.000Z"); // 10:00 MYT

  it("sorts overdue, today, upcoming, and undated", () => {
    expect(groupOf(item({ due_at: "2026-12-02T10:00:00.000Z" }), now)).toBe("overdue");
    expect(groupOf(item({ due_at: "2026-12-03T01:00:00.000Z" }), now)).toBe("overdue");
    expect(groupOf(item({ due_at: "2026-12-03T08:00:00.000Z" }), now)).toBe("today");
    expect(groupOf(item({ due_at: "2026-12-04T01:00:00.000Z" }), now)).toBe("upcoming");
    expect(groupOf(item({}), now)).toBe("none");
    expect(groupOf(item({ remind_at: "2026-12-03T06:00:00.000Z" }), now)).toBe("today");
  });

  it("counts overdue and due today from due_at only", () => {
    const items = [
      item({ id: "a", due_at: "2026-12-02T10:00:00.000Z" }),
      item({ id: "b", due_at: "2026-12-03T08:00:00.000Z" }),
      item({ id: "c", due_at: "2026-12-04T01:00:00.000Z" }),
      item({ id: "d", status: "done", due_at: "2026-12-03T08:00:00.000Z" }),
      item({ id: "e", remind_at: "2026-12-03T01:00:00.000Z" }),
    ];
    expect(badgeCount(items, now)).toBe(2);
  });
});
