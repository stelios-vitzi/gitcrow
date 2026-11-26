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

/// Compact column form: "12 min ago", "3 h ago", "Yesterday", "Mon", "Nov 21", "Nov 21, 2024".
pub fn relative(ts: i64, now: &ZonedDateTime) -> String {
    let Some(at) = local(ts, now) else {
        return String::new();
    };
    let secs = now.timestamp().as_second() - ts;
    let days = days_between(&at, now);
    if (0..60).contains(&secs) {
        "now".into()
    } else if (60..3600).contains(&secs) {
        format!("{} min ago", secs / 60)
    } else if days == 0 && secs >= 0 {
        format!("{} h ago", secs / 3600)
    } else if days == 1 {
        "Yesterday".into()
    } else if (2..7).contains(&days) {
        at.strftime("%a").to_string()
    } else if at.year() == now.year() {
        at.strftime("%b %-d").to_string()
    } else {
        at.strftime("%b %-d, %Y").to_string()
    }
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
        assert_eq!(relative(now - 30, &now_z), "now");
        assert_eq!(relative(now - 12 * 60, &now_z), "12 min ago");
        assert_eq!(relative(now - 3 * 3600, &now_z), "3 h ago");
        assert_eq!(relative(now - 86_400, &now_z), "Yesterday");
        assert_eq!(relative(parse("2026-11-23T10:00:00Z"), &now_z), "Mon");
        assert_eq!(relative(parse("2026-03-05T10:00:00Z"), &now_z), "Mar 5");
        assert_eq!(relative(parse("2024-11-21T10:00:00Z"), &now_z), "Nov 21, 2024");
        assert_eq!(detailed(now - 3600, &now_z), "Today at 14:00");
        assert_eq!(detailed(parse("2026-11-23T16:12:00Z"), &now_z), "Monday at 16:12");
        assert_eq!(parse("not a date"), 0);
    }
}
