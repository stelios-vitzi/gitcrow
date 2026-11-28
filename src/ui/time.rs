//! Commit dates in the user's local time zone, phrased like the mockup.
use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

pub fn parse(iso: &str) -> i64 {
    iso.parse::<Timestamp>().map(|t| t.as_second()).unwrap_or(0)
}

fn local(ts: i64, now: &ZonedDateTime) -> Option<ZonedDateTime> {
    Timestamp::from_second(ts)
        .ok()
        .map(|t| t.to_zoned_datetime(now.time_zone().clone()))
}

fn days_between(at: &ZonedDateTime, now: &ZonedDateTime) -> i64 {
    at.date()
        .until(now.date())
        .map(|s| i64::from(s.get_days()))
        .unwrap_or(0)
}

/// History column form: the full local date and time, e.g. "Nov 26, 2026 14:30".
pub fn stamp(ts: i64, now: &ZonedDateTime) -> String {
    local(ts, now)
        .map(|at| at.strftime("%b %-d, %Y %H:%M").to_string())
        .unwrap_or_default()
}

/// Detail form: "Today at 13:30", "Yesterday at 17:20", "Monday at 16:12", "Nov 21 at 18:05".
pub fn detailed(ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = local(ts, now) else {
        return String::new();
    };
    let time = at.strftime("%H:%M");
    match days_between(&at, now) {
        0 => format!("Today at {time}"),
        1 => format!("Yesterday at {time}"),
        2..=6 => format!("{} at {time}", at.strftime("%A")),
        _ if at.year() == now.year() => format!("{} at {time}", at.strftime("%b %-d")),
        _ => format!("{} at {time}", at.strftime("%b %-d, %Y")),
    }
}

pub fn now() -> ZonedDateTime {
    Timestamp::now().to_zoned_datetime(TimeZone::system())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_dates_relative_to_now() {
        let tz = TimeZone::UTC;
        let now = parse("2026-11-26T15:00:00Z");
        let now_z = Timestamp::from_second(now).unwrap().to_zoned_datetime(tz);
        assert_eq!(parse("2026-11-26T17:00:00+02:00"), now);
        assert_eq!(stamp(now - 3 * 3600, &now_z), "Nov 26, 2026 12:00");
        assert_eq!(stamp(parse("2024-11-21T10:05:00Z"), &now_z), "Nov 21, 2024 10:05");
        assert_eq!(detailed(now - 3600, &now_z), "Today at 14:00");
        assert_eq!(detailed(parse("2026-11-23T16:12:00Z"), &now_z), "Monday at 16:12");
        assert_eq!(parse("not a date"), 0);
    }
}
