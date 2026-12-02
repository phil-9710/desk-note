import { describe, expect, it } from "vitest";
import { parseDateTime, tomorrowAtMyt } from "../src/time";

describe("MYT edge parsing", () => {
  it("rejects impossible calendar dates", () => {
    expect(parseDateTime("2026-02-31 10:00")).toBeNull();
    expect(parseDateTime("not a date")).toBeNull();
  });

  it("treats tomorrow as the next MYT calendar day at 09:00 even around midnight", () => {
    expect(tomorrowAtMyt(new Date("2026-12-03T00:30:00.000Z"), 9)).toBe("2026-12-04T01:00:00.000Z");
    expect(tomorrowAtMyt(new Date("2026-12-03T01:00:00.000Z"), 9)).toBe("2026-12-04T01:00:00.000Z");
    expect(tomorrowAtMyt(new Date("2026-12-03T16:30:00.000Z"), 9)).toBe("2026-12-05T01:00:00.000Z");
    expect(tomorrowAtMyt(new Date("2026-12-02T16:00:00.000Z"), 9)).toBe("2026-12-04T01:00:00.000Z");
  });
});
