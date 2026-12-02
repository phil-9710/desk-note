import type { GroupName, Item } from "./types";
import { mytDayKey } from "./time";

export function anchorOf(item: Item): string | null {
  return item.due_at ?? item.remind_at ?? null;
}

/**
 * Overdue: the anchor instant has passed.
 * Today: later today in Malaysia.
 * Upcoming: a later MYT calendar day.
 * No date: neither due nor remind.
 */
export function groupOf(item: Item, now: Date): GroupName {
  const anchor = anchorOf(item);
  if (!anchor) return "none";
  const when = new Date(anchor);
  if (Number.isNaN(when.getTime())) return "none";
  if (when.getTime() <= now.getTime()) return "overdue";
  if (mytDayKey(when) === mytDayKey(now)) return "today";
  return "upcoming";
}

export function badgeCount(items: Item[], now: Date): number {
  const tomorrowKey = nextMytDayKey(now);
  return items.filter((item) => {
    if (item.status !== "open" || !item.due_at) return false;
    const due = new Date(item.due_at);
    return !Number.isNaN(due.getTime()) && mytDayKey(due) < tomorrowKey;
  }).length;
}

function nextMytDayKey(now: Date): string {
  const today = mytDayKey(now);
  const [year, month, day] = today.split("-").map(Number);
  const utcMidnight = Date.UTC(year ?? 0, (month ?? 1) - 1, day ?? 1) - 8 * 60 * 60 * 1000;
  return mytDayKey(new Date(utcMidnight + 24 * 60 * 60 * 1000));
}

export const GROUP_ORDER: { id: GroupName; label: string }[] = [
  { id: "overdue", label: "Overdue" },
  { id: "today", label: "Today" },
  { id: "upcoming", label: "Upcoming" },
  { id: "none", label: "No date" },
];
