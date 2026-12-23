//! Dates of the Gregorian calendar, without a library.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

pub fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        _ => 28,
    }
}

impl Date {
    /// None for a day that does not exist (30 February).
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month) && (1..=9999).contains(&year) {
            Some(Date { year, month, day })
        } else {
            None
        }
    }

    /// Days since 1970-01-01 (H. Hinnant's days_from_civil).
    pub fn days(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    pub fn from_days(z: i64) -> Date {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let y = (yoe + era * 400 + if m <= 2 { 1 } else { 0 }) as i32;
        Date { year: y, month: m, day: d }
    }

    /// Monday = 0 ... Sunday = 6.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday (3).
        ((self.days() + 3).rem_euclid(7)) as u32
    }

    pub fn add_days(self, n: i64) -> Date {
        Date::from_days(self.days() + n)
    }

    /// The same day in another month, or that month's last day.
    pub fn add_months(self, n: i32) -> Date {
        let m0 = self.year * 12 + self.month as i32 - 1 + n;
        let (year, month) = (m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1);
        Date { year, month, day: self.day.min(days_in_month(year, month)) }
    }

    pub fn first_of_month(self) -> Date {
        Date { day: 1, ..self }
    }

    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Reads `2026-12-24`, also `24.12.2026`.
    pub fn parse(s: &str) -> Option<Date> {
        let s = s.trim();
        let nums = |sep: char| -> Option<Vec<i64>> {
            let parts: Vec<&str> = s.split(sep).collect();
            if parts.len() != 3 {
                return None;
            }
            parts.iter().map(|p| p.trim().parse::<i64>().ok()).collect()
        };
        if let Some(v) = nums('-') {
            return Date::new(v[0] as i32, v[1] as u32, v[2] as u32);
        }
        if let Some(v) = nums('.') {
            return Date::new(v[2] as i32, v[1] as u32, v[0] as u32);
        }
        None
    }

    /// Today in the local time zone (/etc/localtime, as `date` shows it).
    pub fn today() -> Date {
        local_now().0
    }
}

/// The local date and the minutes since midnight. APPKIT_TODAY=2026-12-24
/// and APPKIT_TIME=10:15 fix them, for tests and pictures.
pub fn local_now() -> (Date, u32) {
    let (day, sec) = local_now_seconds();
    (day, sec / 60)
}

/// The local date and the seconds since midnight; APPKIT_TODAY and
/// APPKIT_TIME (`10:15` or `10:15:30`) fix them as for `local_now`.
pub fn local_now_seconds() -> (Date, u32) {
    let fixed_day = std::env::var("APPKIT_TODAY").ok().and_then(|s| Date::parse(&s));
    let fixed_time = std::env::var("APPKIT_TIME").ok().and_then(|s| parse_time_seconds(&s));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let t = now as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let utc = (Date::from_days(now.div_euclid(86400)), now.rem_euclid(86400) as u32);
    let (day, sec) = if !unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
        match Date::new(tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32) {
            Some(d) => (d, (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec.clamp(0, 59)) as u32),
            None => utc,
        }
    } else {
        utc
    };
    (fixed_day.unwrap_or(day), fixed_time.unwrap_or(sec))
}

/// `10:15:30` as seconds since midnight; without seconds as `parse_time`.
fn parse_time_seconds(s: &str) -> Option<u32> {
    let s = s.trim();
    let mut parts = s.split(':');
    if let (Some(h), Some(m), Some(sec), None) = (parts.next(), parts.next(), parts.next(), parts.next()) {
        let sec: u32 = sec.trim().parse().ok().filter(|v| *v < 60)?;
        return parse_time(&format!("{h}:{m}")).map(|min| min * 60 + sec);
    }
    parse_time(s).map(|min| min * 60)
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.iso())
    }
}

/// A time of day as minutes since midnight: reads `8:05`, `08:05`, `8.05`
/// and `805`; None for anything else.
pub fn parse_time(s: &str) -> Option<u32> {
    let s = s.trim();
    let (h, m) = if let Some((h, m)) = s.split_once([':', '.']) {
        (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?)
    } else if s.len() >= 3 && s.len() <= 4 && s.chars().all(|c| c.is_ascii_digit()) {
        let v: u32 = s.parse().ok()?;
        (v / 100, v % 100)
    } else if !s.is_empty() && s.len() <= 2 {
        (s.parse::<u32>().ok()?, 0)
    } else {
        return None;
    };
    if h < 24 && m < 60 {
        Some(h * 60 + m)
    } else {
        None
    }
}

pub fn format_time(min: u32) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_with_seconds() {
        assert_eq!(parse_time_seconds("10:15:30"), Some(36930));
        assert_eq!(parse_time_seconds("7:05"), Some(25500));
        assert_eq!(parse_time_seconds("7:05:60"), None);
    }

    #[test]
    fn round_trip() {
        for z in -800_000..800_000i64 {
            if z % 997 == 0 {
                assert_eq!(Date::from_days(z).days(), z);
            }
        }
        assert_eq!(Date::new(1970, 1, 1).unwrap().days(), 0);
        assert_eq!(Date::new(2026, 12, 23).unwrap().weekday(), 2); // Wednesday
        assert_eq!(Date::new(2024, 2, 29).unwrap().weekday(), 3);
    }

    #[test]
    fn months() {
        let d = Date::new(2026, 1, 31).unwrap();
        assert_eq!(d.add_months(1), Date::new(2026, 2, 28).unwrap());
        assert_eq!(d.add_months(-1), Date::new(2025, 12, 31).unwrap());
        assert_eq!(d.add_months(13), Date::new(2027, 2, 28).unwrap());
    }

    #[test]
    fn parsing() {
        assert_eq!(Date::parse("2026-12-24"), Date::new(2026, 12, 24));
        assert_eq!(Date::parse("24.12.2026"), Date::new(2026, 12, 24));
        assert_eq!(Date::parse("2026-02-30"), None);
        assert_eq!(parse_time("8:05"), Some(485));
        assert_eq!(parse_time("0805"), Some(485));
        assert_eq!(parse_time("14"), Some(840));
        assert_eq!(parse_time("25:00"), None);
        assert_eq!(parse_time(""), None);
        assert_eq!(format_time(485), "08:05");
    }
}
