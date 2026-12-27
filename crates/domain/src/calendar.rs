//! Recurring NYSE holidays and scheduled early closes.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::America::New_York;

/// New York date of an instant. Session and event dates are exchange-local, so
/// a UTC instant late in the evening still belongs to the same trading day.
pub fn exchange_date(time: DateTime<Utc>) -> NaiveDate {
    time.with_timezone(&New_York).date_naive()
}

/// True on weekdays that are not recurring NYSE holidays.
pub fn is_trading_day(date: NaiveDate) -> bool {
    !matches!(date.weekday(), Weekday::Sat | Weekday::Sun) && !is_holiday(date)
}

/// True when the regular session closes at 13:00 ET.
pub fn is_early_close(date: NaiveDate) -> bool {
    if !is_trading_day(date) {
        return false;
    }
    let black_friday = thanksgiving(date.year()).map(|day| day + Duration::days(1));
    (date.month() == 7 && date.day() == 3)
        || Some(date) == black_friday
        || (date.month() == 12 && date.day() == 24)
}

/// New York local time of the regular-session close, when `date` trades.
pub fn regular_close_time(date: NaiveDate) -> Option<NaiveTime> {
    is_trading_day(date).then(|| {
        if is_early_close(date) {
            NaiveTime::from_hms_opt(13, 0, 0).expect("scheduled early close is valid")
        } else {
            NaiveTime::from_hms_opt(16, 0, 0).expect("regular close is valid")
        }
    })
}

/// New York local time of the extended-hours close, when `date` trades.
pub fn extended_close_time(date: NaiveDate) -> Option<NaiveTime> {
    is_trading_day(date).then(|| {
        if is_early_close(date) {
            NaiveTime::from_hms_opt(17, 0, 0).expect("early after-hours close is valid")
        } else {
            NaiveTime::from_hms_opt(20, 0, 0).expect("after-hours close is valid")
        }
    })
}

/// UTC instant of the regular-session close, if the exchange trades that day.
pub fn regular_close(date: NaiveDate) -> Option<DateTime<Utc>> {
    let time = regular_close_time(date)?;
    Some(
        New_York
            .from_local_datetime(&date.and_time(time))
            .earliest()?
            .with_timezone(&Utc),
    )
}

/// Close of the nth trading session after the New York date of `start`.
pub fn trading_close_after(start: DateTime<Utc>, sessions: u32) -> Option<DateTime<Utc>> {
    let mut date = start.with_timezone(&New_York).date_naive();
    let mut remaining = sessions;
    while remaining > 0 {
        date = date.succ_opt()?;
        if let Some(close) = regular_close(date) {
            remaining -= 1;
            if remaining == 0 {
                return Some(close);
            }
        }
    }
    None
}

/// The next regular-session close strictly after `now`.
///
/// Weekends, recurring holidays, and scheduled early closes are all skipped or
/// shortened, so a short day counts down to 13:00 and a holiday counts down to
/// the next trading day.
pub fn next_regular_close(now: DateTime<Utc>) -> DateTime<Utc> {
    let mut date = now.with_timezone(&New_York).date_naive();
    for _ in 0..14 {
        if let Some(close) = regular_close(date) {
            if close > now {
                return close;
            }
        }
        let Some(next) = date.succ_opt() else { break };
        date = next;
    }
    now + Duration::days(1)
}

fn is_holiday(date: NaiveDate) -> bool {
    let year = date.year();
    let good_friday = easter_sunday(year).and_then(|day| day.checked_sub_signed(Duration::days(2)));
    fixed_observed(year, 1, 1, false) == Some(date)
        || nth_weekday(year, 1, Weekday::Mon, 3) == Some(date)
        || nth_weekday(year, 2, Weekday::Mon, 3) == Some(date)
        || good_friday == Some(date)
        || last_weekday(year, 5, Weekday::Mon) == Some(date)
        || (year >= 2022 && fixed_observed(year, 6, 19, true) == Some(date))
        || fixed_observed(year, 7, 4, true) == Some(date)
        || nth_weekday(year, 9, Weekday::Mon, 1) == Some(date)
        || thanksgiving(year) == Some(date)
        || fixed_observed(year, 12, 25, true) == Some(date)
}

fn thanksgiving(year: i32) -> Option<NaiveDate> {
    nth_weekday(year, 11, Weekday::Thu, 4)
}

/// A fixed-date holiday, shifted to Friday or Monday for a weekend.
///
/// New Year's Day passes `false`: a Saturday January 1 does not close the
/// preceding Friday.
fn fixed_observed(year: i32, month: u32, day: u32, saturday_to_friday: bool) -> Option<NaiveDate> {
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(match date.weekday() {
        Weekday::Sat if saturday_to_friday => date - Duration::days(1),
        Weekday::Sun => date + Duration::days(1),
        _ => date,
    })
}

fn nth_weekday(year: i32, month: u32, weekday: Weekday, n: u32) -> Option<NaiveDate> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let offset = (weekday.num_days_from_monday() + 7 - first.weekday().num_days_from_monday()) % 7;
    NaiveDate::from_ymd_opt(year, month, 1 + offset + (n - 1) * 7)
}

fn last_weekday(year: i32, month: u32, weekday: Weekday) -> Option<NaiveDate> {
    let first_next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    let last = first_next - Duration::days(1);
    let offset = (last.weekday().num_days_from_monday() + 7 - weekday.num_days_from_monday()) % 7;
    Some(last - Duration::days(offset as i64))
}

/// Gregorian Easter Sunday (Anonymous Gregorian algorithm).
fn easter_sunday(year: i32) -> Option<NaiveDate> {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn recurring_holidays_cover_2026() {
        for day in [
            date(2026, 1, 1),
            date(2026, 1, 19),
            date(2026, 2, 16),
            date(2026, 4, 3),
            date(2026, 5, 25),
            date(2026, 6, 19),
            date(2026, 7, 3),
            date(2026, 9, 7),
            date(2026, 11, 26),
            date(2026, 12, 25),
        ] {
            assert!(!is_trading_day(day), "{day} should be a holiday");
        }
        assert!(is_trading_day(date(2026, 7, 2)));
        assert!(is_trading_day(date(2026, 12, 24)));
    }

    #[test]
    fn weekend_holidays_shift_to_weekdays() {
        assert!(!is_trading_day(date(2020, 7, 3)));
        assert!(!is_trading_day(date(2021, 7, 5)));
        assert!(!is_trading_day(date(2021, 12, 24)));
        assert!(!is_trading_day(date(2022, 6, 20)));
        assert!(!is_trading_day(date(2022, 12, 26)));
        assert!(!is_trading_day(date(2023, 1, 2)));
    }

    #[test]
    fn new_years_saturday_keeps_friday_open() {
        assert!(is_trading_day(date(2021, 12, 31)));
        assert!(!is_trading_day(date(2022, 1, 1)));
    }

    #[test]
    fn good_friday_follows_easter() {
        for day in [
            date(2023, 4, 7),
            date(2024, 3, 29),
            date(2025, 4, 18),
            date(2026, 4, 3),
        ] {
            assert!(!is_trading_day(day), "{day} should be Good Friday");
        }
    }

    #[test]
    fn juneteenth_starts_in_2022() {
        assert!(is_trading_day(date(2021, 6, 18)));
        assert!(!is_trading_day(date(2023, 6, 19)));
        assert!(!is_trading_day(date(2024, 6, 19)));
    }

    #[test]
    fn session_close_times_follow_the_calendar() {
        assert_eq!(
            regular_close_time(date(2026, 12, 24)),
            NaiveTime::from_hms_opt(13, 0, 0)
        );
        assert_eq!(
            extended_close_time(date(2026, 12, 24)),
            NaiveTime::from_hms_opt(17, 0, 0)
        );
        assert_eq!(
            regular_close_time(date(2026, 12, 1)),
            NaiveTime::from_hms_opt(16, 0, 0)
        );
        assert_eq!(
            extended_close_time(date(2026, 12, 1)),
            NaiveTime::from_hms_opt(20, 0, 0)
        );
        assert_eq!(regular_close_time(date(2026, 12, 25)), None);
        assert_eq!(
            regular_close(date(2026, 12, 24)),
            Some(
                Utc.with_ymd_and_hms(2026, 12, 24, 18, 0, 0)
                    .single()
                    .unwrap()
            )
        );
        assert_eq!(regular_close(date(2026, 12, 25)), None);
    }

    #[test]
    fn next_close_uses_early_closes_and_skips_holidays() {
        // 12:00 ET on Christmas Eve counts down to the 13:00 close.
        let before = Utc
            .with_ymd_and_hms(2026, 12, 24, 17, 0, 0)
            .single()
            .unwrap();
        assert_eq!(
            next_regular_close(before),
            Utc.with_ymd_and_hms(2026, 12, 24, 18, 0, 0)
                .single()
                .unwrap()
        );
        // After the early close, Christmas and the weekend are skipped.
        let after = Utc
            .with_ymd_and_hms(2026, 12, 24, 19, 0, 0)
            .single()
            .unwrap();
        assert_eq!(
            next_regular_close(after),
            Utc.with_ymd_and_hms(2026, 12, 28, 21, 0, 0)
                .single()
                .unwrap()
        );
    }

    #[test]
    fn an_evening_utc_instant_still_belongs_to_the_trading_day() {
        let late = Utc.with_ymd_and_hms(2026, 12, 28, 2, 30, 0).unwrap();
        assert_eq!(exchange_date(late), date(2026, 12, 27));
        let session = Utc.with_ymd_and_hms(2026, 12, 28, 15, 0, 0).unwrap();
        assert_eq!(exchange_date(session), date(2026, 12, 28));
    }

    #[test]
    fn scheduled_early_closes_are_detected() {
        assert!(is_early_close(date(2024, 7, 3)));
        assert!(is_early_close(date(2024, 11, 29)));
        assert!(is_early_close(date(2024, 12, 24)));
        assert!(is_early_close(date(2025, 11, 28)));
        assert!(!is_early_close(date(2024, 7, 5)));
        assert!(!is_early_close(date(2026, 7, 3)));
        assert!(!is_early_close(date(2021, 12, 24)));
        assert!(!is_early_close(date(2024, 11, 27)));
    }
}
