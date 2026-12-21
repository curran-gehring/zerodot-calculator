//! Calendar dates: parsing, day counts, and calendar spans ("1 year, 8 months, 1 day").

/// A calendar date in the proleptic Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn month_length(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `Some(date)` only when the date exists and the year is 1..=9999.
fn valid(year: i32, month: u8, day: u8) -> Option<Date> {
    ((1..=9999).contains(&year)
        && (1..=12).contains(&month)
        && day >= 1
        && day <= month_length(year, month))
    .then_some(Date { year, month, day })
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn to_days(d: Date) -> i64 {
    let y = i64::from(d.year) - i64::from(d.month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(d.month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d.day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of `to_days` (Howard Hinnant's `civil_from_days`).
fn from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400) as i32 + i32::from(month <= 2);
    Date { year, month, day }
}

/// Adds whole calendar months, keeping the day of month but clamping it to the target month.
fn add_months(a: Date, months: u32) -> Date {
    let index = i64::from(a.year) * 12 + i64::from(a.month) - 1 + i64::from(months);
    let year = index.div_euclid(12) as i32;
    let month = index.rem_euclid(12) as u8 + 1;
    Date {
        year,
        month,
        day: a.day.min(month_length(year, month)),
    }
}

/// A month's name or abbreviation (`dec`, `august`, `sept`), lowercase.
pub(crate) fn is_month_name(word: &str) -> bool {
    parse_month_name(word).is_some()
}

fn parse_month_name(word: &str) -> Option<u8> {
    let idx = if word == "sept" {
        8
    } else {
        MONTH_NAMES
            .iter()
            .position(|full| *full == word || (word.len() == 3 && full.starts_with(word)))?
    };
    Some(idx as u8 + 1)
}

/// One to two ASCII digits.
fn parse_day_or_month(s: &str) -> Option<u8> {
    if (1..=2).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

/// Exactly four ASCII digits.
fn parse_year(s: &str) -> Option<i32> {
    if s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

fn parse_numeric(text: &str) -> Option<Date> {
    let parts: Vec<&str> = text
        .split(['/', '\u{f7}', '-', '\u{2212}'])
        .map(str::trim)
        .collect();
    let [month, day, year] = parts[..] else {
        return None;
    };
    valid(
        parse_year(year)?,
        parse_day_or_month(month)?,
        parse_day_or_month(day)?,
    )
}

fn parse_named(text: &str, today: Date) -> Option<Date> {
    let words: Vec<&str> = text
        .split([' ', ',', '.'])
        .filter(|w| !w.is_empty())
        .collect();
    let (month, day, year) = match words[..] {
        [month, day] => (month, day, today.year),
        [month, day, year] => (month, day, parse_year(year)?),
        _ => return None,
    };
    valid(year, parse_month_name(month)?, parse_day_or_month(day)?)
}

/// Reads one date. `today` resolves "today"/"tomorrow"/"yesterday" and a missing year.
pub fn parse_date(text: &str, today: Date) -> Option<Date> {
    let text = text.trim().to_lowercase();
    match text.as_str() {
        "today" => return Some(today),
        "tomorrow" => return Some(from_days(to_days(today) + 1)),
        "yesterday" => return Some(from_days(to_days(today) - 1)),
        _ => {}
    }
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        parse_numeric(&text)
    } else {
        parse_named(&text, today)
    }
}

/// Days from `a` to `b` (negative if `b` is earlier).
pub fn days_between(a: Date, b: Date) -> i64 {
    to_days(b) - to_days(a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateSpan {
    pub years: u32,
    pub months: u32,
    pub weeks: u32,
    pub days: u32,
}

/// The calendar span from `a` to `b`. Requires `a <= b` (debug_assert it).
pub fn span(a: Date, b: Date) -> DateSpan {
    debug_assert!(a <= b, "span needs a <= b");
    let mut total = (b.year - a.year) * 12 + i32::from(b.month) - i32::from(a.month);
    if add_months(a, total as u32) > b {
        total -= 1;
    }
    let total = total as u32;
    let rest = days_between(add_months(a, total), b);
    DateSpan {
        years: total / 12,
        months: total % 12,
        weeks: (rest / 7) as u32,
        days: (rest % 7) as u32,
    }
}

/// "1 year, 8 months, 1 day": parts joined with ", ", singular/plural, zero parts left off.
/// All zero gives "".
pub fn describe(s: DateSpan) -> String {
    [
        (s.years, "year"),
        (s.months, "month"),
        (s.weeks, "week"),
        (s.days, "day"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, unit)| format!("{n} {unit}{}", if n == 1 { "" } else { "s" }))
    .collect::<Vec<_>>()
    .join(", ")
}

/// "Dec 3, 2025" (three-letter month, no leading zero, comma, four-digit year).
pub fn format_date(d: Date) -> String {
    let name = MONTH_NAMES[usize::from(d.month) - 1];
    format!("{} {}, {:04}", capitalized(&name[..3]), d.day, d.year)
}

fn capitalized(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(year: i32, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    fn sp(years: u32, months: u32, weeks: u32, days: u32) -> DateSpan {
        DateSpan {
            years,
            months,
            weeks,
            days,
        }
    }

    const TODAY: Date = Date {
        year: 2026,
        month: 12,
        day: 21,
    };

    fn p(text: &str) -> Option<Date> {
        parse_date(text, TODAY)
    }

    #[test]
    fn days_between_known_span() {
        assert_eq!(days_between(d(2025, 12, 3), d(2027, 8, 4)), 609);
        assert_eq!(days_between(d(2027, 8, 4), d(2025, 12, 3)), -609);
        assert_eq!(days_between(d(2025, 12, 3), d(2025, 12, 3)), 0);
    }

    #[test]
    fn days_between_leap_years() {
        assert_eq!(days_between(d(2024, 2, 28), d(2024, 3, 1)), 2);
        assert_eq!(days_between(d(2025, 2, 28), d(2025, 3, 1)), 1);
        assert_eq!(days_between(d(1900, 2, 28), d(1900, 3, 1)), 1);
        assert_eq!(days_between(d(2000, 2, 28), d(2000, 3, 1)), 2);
    }

    #[test]
    fn days_between_across_centuries() {
        assert_eq!(days_between(d(1900, 1, 1), d(2000, 1, 1)), 36524);
        assert_eq!(days_between(d(1, 1, 1), d(9999, 12, 31)), 3_652_058);
    }

    #[test]
    fn span_years_months_days() {
        let s = span(d(2025, 12, 3), d(2027, 8, 4));
        assert_eq!(s, sp(1, 8, 0, 1));
        assert_eq!(describe(s), "1 year, 8 months, 1 day");
    }

    #[test]
    fn span_clamps_to_month_end() {
        assert_eq!(span(d(2024, 1, 31), d(2024, 2, 29)), sp(0, 1, 0, 0));
        assert_eq!(span(d(2025, 1, 31), d(2025, 2, 28)), sp(0, 1, 0, 0));
    }

    #[test]
    fn span_weeks_and_days() {
        assert_eq!(span(d(2025, 1, 1), d(2025, 1, 15)), sp(0, 0, 2, 0));
        assert_eq!(span(d(2025, 1, 1), d(2025, 1, 11)), sp(0, 0, 1, 3));
    }

    #[test]
    fn span_same_day_is_zero() {
        assert_eq!(span(d(2025, 5, 5), d(2025, 5, 5)), sp(0, 0, 0, 0));
    }

    #[test]
    fn span_leap_day_anniversary() {
        // Feb 29 2024 + 12 months clamps to Feb 28 2025.
        assert_eq!(span(d(2024, 2, 29), d(2025, 2, 28)), sp(1, 0, 0, 0));
        assert_eq!(span(d(2024, 2, 29), d(2025, 2, 27)), sp(0, 11, 4, 1));
    }

    #[test]
    fn describe_cases() {
        assert_eq!(describe(sp(2, 0, 3, 0)), "2 years, 3 weeks");
        assert_eq!(describe(sp(0, 0, 0, 0)), "");
        assert_eq!(describe(sp(1, 1, 1, 1)), "1 year, 1 month, 1 week, 1 day");
        assert_eq!(describe(sp(0, 0, 0, 5)), "5 days");
    }

    #[test]
    fn format_date_shape() {
        assert_eq!(format_date(d(2025, 12, 3)), "Dec 3, 2025");
        assert_eq!(format_date(d(2024, 2, 29)), "Feb 29, 2024");
        assert_eq!(format_date(d(7, 1, 1)), "Jan 1, 0007");
    }

    #[test]
    fn parse_month_name_forms() {
        let want = Some(d(2025, 12, 3));
        assert_eq!(p("dec 3, 2025"), want);
        assert_eq!(p("December 3 2025"), want);
        assert_eq!(p("Dec. 3, 2025"), want);
        assert_eq!(p("  DEC 3,2025  "), want);
        assert_eq!(p("december 3,2025"), want);
        assert_eq!(p("Sept 9 2025"), Some(d(2025, 9, 9)));
        assert_eq!(p("sep 9 2025"), Some(d(2025, 9, 9)));
    }

    #[test]
    fn parse_numeric_forms() {
        let want = Some(d(2025, 12, 3));
        assert_eq!(p("12/3/2025"), want);
        assert_eq!(p("12÷3÷2025"), want);
        assert_eq!(p("12-3-2025"), want);
        assert_eq!(p("12−3−2025"), want);
        assert_eq!(p("12/3-2025"), want);
        assert_eq!(p("12 / 3 / 2025"), want);
        assert_eq!(p("12/03/2025"), want);
        assert_eq!(p("01/02/2025"), Some(d(2025, 1, 2)));
    }

    #[test]
    fn parse_missing_year_uses_today() {
        assert_eq!(p("aug 4"), Some(d(2026, 8, 4)));
    }

    #[test]
    fn parse_relative_words() {
        assert_eq!(p("today"), Some(TODAY));
        assert_eq!(p("Tomorrow"), Some(d(2026, 12, 22)));
        assert_eq!(p(" yesterday "), Some(d(2026, 12, 20)));
        let ny = d(2026, 12, 31);
        assert_eq!(parse_date("tomorrow", ny), Some(d(2027, 1, 1)));
        assert_eq!(parse_date("yesterday", d(2027, 1, 1)), Some(ny));
    }

    #[test]
    fn parse_rejects_bad_input() {
        for bad in [
            "feb 29 2025",
            "feb 30 2024",
            "13/1/2025",
            "2025-12-03",
            "12/3/25",
            "dec 3 2025 x",
            "",
            "   ",
            "dec 0 2025",
            "0/5/2025",
            "12/0/2025",
            "dec 32 2025",
            "dec 3 25",
            "dec 3 20255",
            "12/3/0000",
            "12/3",
            "foo 3 2025",
            "today x",
            "dec",
        ] {
            assert_eq!(p(bad), None, "{bad:?} should be rejected");
        }
    }

    #[test]
    fn parse_leap_day_rules() {
        assert_eq!(p("feb 29 2024"), Some(d(2024, 2, 29)));
        assert_eq!(p("feb 29 2000"), Some(d(2000, 2, 29)));
        assert_eq!(p("feb 29 1900"), None);
        // Missing year resolves against today's year.
        assert_eq!(parse_date("feb 29", d(2024, 6, 1)), Some(d(2024, 2, 29)));
        assert_eq!(parse_date("feb 29", d(2025, 6, 1)), None);
    }
}
