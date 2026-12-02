export const MYT = "Asia/Kuala_Lumpur";

export function mytParts(date: Date): { year: string; month: string; day: string; hour: string; minute: string } {
  const fmt = new Intl.DateTimeFormat("en-CA", {
    timeZone: MYT,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  });
  const bag: Record<string, string> = {};
  for (const part of fmt.formatToParts(date)) bag[part.type] = part.value;
  let hour = bag.hour ?? "00";
  if (hour === "24") hour = "00";
  return {
    year: bag.year ?? "0000",
    month: bag.month ?? "01",
    day: bag.day ?? "01",
    hour,
    minute: bag.minute ?? "00",
  };
}

/** `YYYY-MM-DDTHH:mm` is a wall clock in Malaysia, not the PC's zone. */
export function mytInputToUtc(value: string): string | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(value);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  if (month < 1 || month > 12 || day < 1 || hour > 23 || minute > 59) return null;
  const utc = new Date(Date.UTC(year, month - 1, day, hour - 8, minute, 0, 0));
  if (Number.isNaN(utc.getTime())) return null;
  if (utcToMytInput(utc.toISOString()) !== value) return null;
  return utc.toISOString();
}

export function utcToMytInput(iso: string): string {
  const parts = mytParts(new Date(iso));
  return `${parts.year}-${parts.month}-${parts.day}T${parts.hour}:${parts.minute}`;
}

export function formatMyt(iso: string): string {
  const formatted = new Intl.DateTimeFormat("en-GB", {
    timeZone: MYT,
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).format(new Date(iso));
  return `${formatted} MYT`;
}

export function mytDayKey(date: Date): string {
  const parts = mytParts(date);
  return `${parts.year}-${parts.month}-${parts.day}`;
}
