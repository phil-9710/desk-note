/** Malaysia Time. No daylight-saving; fixed UTC+8. */
export const MYT = "Asia/Kuala_Lumpur";
const MYT_OFFSET_MS = 8 * 60 * 60 * 1000;

const NAIVE =
  /^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?$/;

/**
 * Accept ISO-8601 with Z or a numeric offset, or a zone-less datetime
 * interpreted as Asia/Kuala_Lumpur. Returns canonical UTC with milliseconds.
 */
export function parseDateTime(input: string): string | null {
  const s = input.trim();
  if (!s) return null;
  if (/[zZ]$/.test(s) || /[+-]\d{2}:\d{2}$/.test(s)) {
    const d = new Date(s);
    if (Number.isNaN(d.getTime())) return null;
    return d.toISOString();
  }
  const m = NAIVE.exec(s);
  if (!m) return null;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  const hour = Number(m[4]);
  const minute = Number(m[5]);
  const second = Number(m[6] ?? "0");
  const frac = (m[7] ?? "0").padEnd(3, "0");
  if (
    month < 1 ||
    month > 12 ||
    day < 1 ||
    day > 31 ||
    hour > 23 ||
    minute > 59 ||
    second > 59
  ) {
    return null;
  }
  const ms = Date.UTC(year, month - 1, day, hour - 8, minute, second, Number(frac));
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return null;
  const parts = mytParts(d);
  if (parts.year !== year || parts.month !== month || parts.day !== day) return null;
  if (parts.hour !== hour || parts.minute !== minute) return null;
  return d.toISOString();
}

export function mytParts(date: Date): {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
} {
  const fmt = new Intl.DateTimeFormat("en-US", {
    timeZone: MYT,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  });
  const bag: Record<string, string> = {};
  for (const p of fmt.formatToParts(date)) bag[p.type] = p.value;
  let hour = Number(bag.hour);
  if (hour === 24) hour = 0;
  return {
    year: Number(bag.year),
    month: Number(bag.month),
    day: Number(bag.day),
    hour,
    minute: Number(bag.minute),
  };
}

/**
 * Tomorrow at `hour`:00 Asia/Kuala_Lumpur, always the next MYT calendar day
 * (not "later today" when the hour has not happened yet). Default hour is 9.
 */
export function tomorrowAtMyt(now: Date, hour = 9): string {
  const h = Math.min(23, Math.max(0, Math.floor(hour)));
  const parts = mytParts(now);
  const todayMytMidnightUtc = Date.UTC(parts.year, parts.month - 1, parts.day, 0, 0, 0, 0) - MYT_OFFSET_MS;
  const target = todayMytMidnightUtc + 24 * 60 * 60 * 1000 + h * 60 * 60 * 1000;
  return new Date(target).toISOString();
}

export function addMinutes(now: Date, minutes: number): string {
  return new Date(now.getTime() + minutes * 60 * 1000).toISOString();
}

export function isCanonicalUtc(value: string): boolean {
  return parseDateTime(value) === new Date(value).toISOString() && /Z$/.test(value.trim());
}
