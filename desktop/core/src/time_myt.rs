use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};

/// Parse an RFC3339 / ISO-8601 instant. Naive strings are rejected.
pub fn parse_utc(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value).ok().map(|d| d.with_timezone(&Utc))
}

/// Next Asia/Kuala_Lumpur calendar day at `hour`:00. Always tomorrow, even
/// when that hour has not happened yet today. Malaysia has no DST (UTC+8).
pub fn tomorrow_at_myt(now: DateTime<Utc>, hour: u32) -> DateTime<Utc> {
    let hour = hour.min(23);
    let shifted = now + Duration::hours(8);
    let next = shifted.date_naive().succ_opt().expect("tomorrow exists");
    let naive = next.and_time(NaiveTime::from_hms_opt(hour, 0, 0).expect("hour"));
    Utc.from_utc_datetime(&naive) - Duration::hours(8)
}

/// Start of the next MYT calendar day, as UTC. Due times strictly before this
/// are overdue or due today.
pub fn start_of_next_myt_day(now: DateTime<Utc>) -> DateTime<Utc> {
    let shifted = now + Duration::hours(8);
    let midnight = shifted.date_naive().and_hms_opt(0, 0, 0).expect("midnight");
    Utc.from_utc_datetime(&midnight) - Duration::hours(8) + Duration::days(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(iso: &str) -> DateTime<Utc> {
        parse_utc(iso).unwrap()
    }

    #[test]
    fn tomorrow_is_09_00_myt_across_midnight() {
        // 00:30Z is 08:30 MYT on 3 Dec. Tomorrow is 4 Dec 09:00 MYT.
        assert_eq!(
            tomorrow_at_myt(at("2026-12-03T00:30:00.000Z"), 9),
            at("2026-12-04T01:00:00.000Z")
        );
        // Exactly 09:00 MYT is still "tomorrow", not later today.
        assert_eq!(
            tomorrow_at_myt(at("2026-12-03T01:00:00.000Z"), 9),
            at("2026-12-04T01:00:00.000Z")
        );
        // 16:30Z is 00:30 MYT on 4 Dec. Tomorrow is 5 Dec 09:00 MYT.
        assert_eq!(
            tomorrow_at_myt(at("2026-12-03T16:30:00.000Z"), 9),
            at("2026-12-05T01:00:00.000Z")
        );
        // MYT midnight (16:00Z the previous UTC day) is the start of 3 Dec.
        assert_eq!(
            tomorrow_at_myt(at("2026-12-02T16:00:00.000Z"), 9),
            at("2026-12-04T01:00:00.000Z")
        );
    }

    #[test]
    fn next_myt_midnight() {
        let now = at("2026-12-03T02:00:00.000Z"); // 10:00 MYT 3 Dec
        assert_eq!(start_of_next_myt_day(now), at("2026-12-03T16:00:00.000Z"));
    }
}
