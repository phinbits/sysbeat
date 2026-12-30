//! When a limit starts over, as the time left.

use std::time::{SystemTime, UNIX_EPOCH};

use sysbeat_core::format;

/// "resets in 3 d 4 h", for a time in seconds since 1970.
pub fn resets(at: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    resets_from(at, now.map_or(0, |now| now.as_secs() as i64))
}

fn resets_from(at: i64, now: i64) -> String {
    match u64::try_from(at.saturating_sub(now)) {
        Ok(left @ 60..) => format!("resets in {}", format::uptime(left)),
        _ => "resets now".to_owned(),
    }
}

/// Reads "2027-01-01T14:37:58Z", also with a fraction of a second or an offset from UTC.
pub fn parse(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let [year, month, day] = [number(0..4)?, number(5..7)?, number(8..10)?];
    let [hour, minute, second] = [number(11..13)?, number(14..16)?, number(17..19)?];
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let zone = text.get(19..)?;
    let zone = zone.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let seconds = days(year, month, day) * 86400 + hour * 3600 + minute * 60 + second;
    Some(seconds - offset(zone)?)
}

fn offset(zone: &str) -> Option<i64> {
    if zone == "Z" {
        return Some(0);
    }
    let sign = match zone.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let hours: i64 = zone.get(1..3)?.parse().ok()?;
    let minutes: i64 = zone.get(4..6)?.parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

/// Since 1970, by the calendar's cycle of 400 years, which starts in March here.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let of_cycle = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_cycle = of_cycle * 365 + of_cycle / 4 - of_cycle / 100 + of_year;
    year.div_euclid(400) * 146_097 + day_of_cycle - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_with_its_offset() {
        assert_eq!(parse("1970-01-02T00:00:00Z"), Some(86400));
        assert_eq!(parse("2026-11-21T15:00:00.000Z"), Some(1_795_273_200));
        assert_eq!(parse("2026-11-21T22:00:00+07:00"), Some(1_795_273_200));
        for bad in ["", "soon", "2026-13-01T00:00:00Z", "2026-11-21T15:00:00"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_left_is_told() {
        assert_eq!(resets_from(273_600, 0), "resets in 3 d 4 h");
        assert_eq!(resets_from(0, 100), "resets now");
    }
}
