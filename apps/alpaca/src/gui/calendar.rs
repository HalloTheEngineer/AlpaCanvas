//! The watchlist calendar: earnings and ex-dividend dates in one date order.
//!
//! It reads the calendar data the watchlist already refreshes, adds nothing new
//! from the network, and never changes prices, alerts, or valuation. Every row
//! names its source and how old that observation is.

use super::watch_dividends::DividendState;
use super::watch_earnings::EarningsState;
use chrono::{DateTime, NaiveDate, Utc};

/// How old a calendar observation may be before it is marked stale. The
/// reminder path uses the same window, so a date too old to act on is also a
/// date the calendar will not present as current.
pub(crate) const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(48 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CalendarKind {
    Earnings,
    Dividend,
    Split,
}

impl CalendarKind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Earnings => "Earnings",
            Self::Dividend => "Ex-dividend",
            Self::Split => "Split",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CalendarEntry {
    pub symbol: String,
    /// The provider that supplied this date, shown with the row.
    pub source: &'static str,
    pub date: NaiveDate,
    pub kind: CalendarKind,
    /// Quarter label for earnings, cash amount for a dividend.
    pub detail: String,
    pub fetched_at: DateTime<Utc>,
    pub stale: bool,
}

impl CalendarEntry {
    pub(crate) fn source(&self) -> &'static str {
        self.source
    }
}

fn age_stale(fetched_at: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    now.signed_duration_since(fetched_at)
        .to_std()
        .map_or(true, |age| age >= STALE_AFTER)
}

/// Every dated event at or after `today`, oldest first, then by symbol.
///
/// Exchange-local dates come straight from the feeds: the earnings feed reports
/// the release date and the dividend feed the ex-date, and neither is shifted
/// into the viewer's timezone here.
pub(crate) fn entries(
    today: NaiveDate,
    now: DateTime<Utc>,
    earnings: &EarningsState,
    dividends: &DividendState,
) -> Vec<CalendarEntry> {
    let mut rows = Vec::new();
    for (symbol, info) in &earnings.next {
        if info.release_date < today {
            continue;
        }
        rows.push(CalendarEntry {
            symbol: symbol.clone(),
            source: info.source,
            date: info.release_date,
            kind: CalendarKind::Earnings,
            detail: if info.label.is_empty() {
                "scheduled".to_string()
            } else {
                info.label.clone()
            },
            fetched_at: info.fetched_at,
            stale: age_stale(info.fetched_at, now),
        });
    }
    for (symbol, info) in &dividends.next {
        if info.ex_date < today {
            continue;
        }
        rows.push(CalendarEntry {
            symbol: symbol.clone(),
            source: info.source,
            date: info.ex_date,
            kind: CalendarKind::Dividend,
            detail: info.cash_label(),
            fetched_at: info.fetched_at,
            stale: age_stale(info.fetched_at, now),
        });
    }
    for (symbol, info) in &dividends.splits {
        if info.effective_date < today {
            continue;
        }
        rows.push(CalendarEntry {
            symbol: symbol.clone(),
            source: info.source,
            date: info.effective_date,
            kind: CalendarKind::Split,
            detail: info.ratio_label(),
            fetched_at: info.fetched_at,
            stale: age_stale(info.fetched_at, now),
        });
    }
    rows.sort_by(|left, right| {
        left.date
            .cmp(&right.date)
            .then_with(|| left.symbol.cmp(&right.symbol))
            .then_with(|| left.kind.cmp(&right.kind))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::watch_dividends::{DividendInfo, SplitInfo};
    use crate::gui::watch_earnings::EarningsInfo;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 20, 15, 0, 0).unwrap()
    }

    fn earnings(date: &str, label: &str, fetched: DateTime<Utc>) -> EarningsInfo {
        EarningsInfo {
            source: "Webull guest calendar",
            label: label.to_string(),
            release_date: date.parse().unwrap(),
            release_at: None,
            eps_estimate: None,
            revenue_estimate: None,
            estimate_date: None,
            fetched_at: fetched,
        }
    }

    fn dividend(date: &str, amount: f64, fetched: DateTime<Utc>) -> DividendInfo {
        DividendInfo {
            symbol: "AAPL".to_string(),
            source: "Webull guest calendar",
            ticker_id: 913_256_135,
            id: "1".to_string(),
            ex_date: date.parse().unwrap(),
            amount: Some(amount),
            currency: Some("USD".to_string()),
            fetched_at: fetched,
        }
    }

    #[test]
    fn events_from_both_feeds_are_ordered_by_date_then_symbol() {
        let mut earnings_state = EarningsState::default();
        earnings_state.next.insert(
            "NVDA".to_string(),
            earnings("2027-02-24", "FY2026 Q4", now()),
        );
        earnings_state.next.insert(
            "AAPL".to_string(),
            earnings("2027-01-29", "FY2027 Q1", now()),
        );
        let mut dividends_state = DividendState::default();
        dividends_state
            .next
            .insert("AAPL".to_string(), dividend("2027-01-10", 0.27, now()));

        let rows = entries(now().date_naive(), now(), &earnings_state, &dividends_state);
        let seen = rows
            .iter()
            .map(|row| (row.date.to_string(), row.symbol.clone(), row.kind))
            .collect::<Vec<_>>();
        assert_eq!(
            seen,
            vec![
                (
                    "2027-01-10".to_string(),
                    "AAPL".to_string(),
                    CalendarKind::Dividend
                ),
                (
                    "2027-01-29".to_string(),
                    "AAPL".to_string(),
                    CalendarKind::Earnings
                ),
                (
                    "2027-02-24".to_string(),
                    "NVDA".to_string(),
                    CalendarKind::Earnings
                ),
            ]
        );
        assert_eq!(rows[0].detail, "USD 0.27");
        assert_eq!(rows[1].detail, "FY2027 Q1");
    }

    #[test]
    fn a_split_shows_its_ratio_and_never_replaces_a_dividend() {
        let mut dividends_state = DividendState::default();
        dividends_state
            .next
            .insert("AAPL".to_string(), dividend("2027-01-10", 0.27, now()));
        dividends_state.splits.insert(
            "NVDA".to_string(),
            SplitInfo {
                source: "Webull guest calendar",
                symbol: "NVDA".to_string(),
                ticker_id: 913_257_561,
                id: "split-1".to_string(),
                effective_date: "2027-01-05".parse().unwrap(),
                ratio_new: Some(10.0),
                ratio_old: Some(1.0),
                fetched_at: now(),
            },
        );
        // A split without a ratio still appears, saying so instead of guessing.
        dividends_state.splits.insert(
            "AMD".to_string(),
            SplitInfo {
                source: "Webull guest calendar",
                symbol: "AMD".to_string(),
                ticker_id: 913_256_133,
                id: "split-2".to_string(),
                effective_date: "2027-01-06".parse().unwrap(),
                ratio_new: None,
                ratio_old: None,
                fetched_at: now(),
            },
        );
        let rows = entries(
            now().date_naive(),
            now(),
            &EarningsState::default(),
            &dividends_state,
        );
        let splits = rows
            .iter()
            .filter(|row| row.kind == CalendarKind::Split)
            .collect::<Vec<_>>();
        assert_eq!(splits.len(), 2);
        assert_eq!(splits[0].symbol, "NVDA");
        assert_eq!(splits[0].detail, "10:1");
        assert_eq!(splits[1].detail, "ratio n/a");
        assert_eq!(rows.len(), 3);
        // The dividend keeps its own date slot after both splits.
        assert_eq!(rows[2].kind, CalendarKind::Dividend);
    }

    #[test]
    fn past_dates_are_dropped() {
        let mut dividends_state = DividendState::default();
        dividends_state
            .next
            .insert("AAPL".to_string(), dividend("2026-12-19", 0.27, now()));
        let rows = entries(
            now().date_naive(),
            now(),
            &EarningsState::default(),
            &dividends_state,
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn an_old_observation_is_marked_stale() {
        let old = now() - chrono::Duration::hours(60);
        let mut earnings_state = EarningsState::default();
        earnings_state
            .next
            .insert("AAPL".to_string(), earnings("2027-01-29", "FY2027 Q1", old));
        let rows = entries(
            now().date_naive(),
            now(),
            &earnings_state,
            &DividendState::default(),
        );
        assert!(rows[0].stale);
        assert_eq!(rows[0].source(), "Webull guest calendar");
    }
}
