//! Watchlist sorting preferences and provider-neutral comparison rules.

use super::{ui_state, AppState, QuoteState};
use alpa_domain::ScreenRow;
use chrono::{DateTime, Utc};
use rust_decimal::prelude::ToPrimitive;
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WatchSortField {
    #[default]
    Manual,
    Symbol,
    LastPrice,
    DailyChange,
    ExtendedChange,
    Volume,
    AverageVolume,
    MarketCap,
    RelativeVolume,
    Rsi,
    Sma50,
    Sma200,
    Macd,
    MacdHistogram,
    Return1m,
    Return3m,
    Return6m,
    Return1y,
    NextEarnings,
}

impl WatchSortField {
    pub(crate) const ALL: [Self; 19] = [
        Self::Manual,
        Self::Symbol,
        Self::LastPrice,
        Self::DailyChange,
        Self::ExtendedChange,
        Self::Volume,
        Self::AverageVolume,
        Self::MarketCap,
        Self::RelativeVolume,
        Self::Rsi,
        Self::Sma50,
        Self::Sma200,
        Self::Macd,
        Self::MacdHistogram,
        Self::Return1m,
        Self::Return3m,
        Self::Return6m,
        Self::Return1y,
        Self::NextEarnings,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manual order",
            Self::Symbol => "Symbol",
            Self::LastPrice => "Last price",
            Self::DailyChange => "Daily change",
            Self::ExtendedChange => "Extended change",
            Self::Volume => "Volume",
            Self::AverageVolume => "Average volume (10D)",
            Self::MarketCap => "Market cap",
            Self::RelativeVolume => "Relative volume",
            Self::Rsi => "RSI (14)",
            Self::Sma50 => "SMA 50",
            Self::Sma200 => "SMA 200",
            Self::Macd => "MACD line",
            Self::MacdHistogram => "MACD histogram",
            Self::Return1m => "1M return",
            Self::Return3m => "3M return",
            Self::Return6m => "6M return",
            Self::Return1y => "1Y return",
            Self::NextEarnings => "Next earnings",
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Symbol => "symbol",
            Self::LastPrice => "last_price",
            Self::DailyChange => "daily_change",
            Self::ExtendedChange => "extended_change",
            Self::Volume => "volume",
            Self::AverageVolume => "average_volume",
            Self::MarketCap => "market_cap",
            Self::RelativeVolume => "relative_volume",
            Self::Rsi => "rsi",
            Self::Sma50 => "sma50",
            Self::Sma200 => "sma200",
            Self::Macd => "macd",
            Self::MacdHistogram => "macd_histogram",
            Self::Return1m => "return_1m",
            Self::Return3m => "return_3m",
            Self::Return6m => "return_6m",
            Self::Return1y => "return_1y",
            Self::NextEarnings => "next_earnings",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|field| field.as_str() == value.trim().to_ascii_lowercase())
    }

    pub(crate) const fn uses_quotes(self) -> bool {
        matches!(
            self,
            Self::LastPrice | Self::DailyChange | Self::ExtendedChange
        )
    }

    pub(crate) const fn requires_metrics(self) -> bool {
        !matches!(
            self,
            Self::Manual
                | Self::Symbol
                | Self::LastPrice
                | Self::DailyChange
                | Self::ExtendedChange
                | Self::NextEarnings
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WatchSort {
    pub(crate) field: WatchSortField,
    pub(crate) descending: bool,
}

impl Default for WatchSort {
    fn default() -> Self {
        Self {
            field: WatchSortField::Manual,
            descending: true,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct WatchMetricState {
    pub(crate) rows: HashMap<String, ScreenRow>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) updated: Option<DateTime<Utc>>,
    /// Incremented for each request so late workers cannot replace newer data.
    pub(crate) generation: u64,
}

impl WatchMetricState {
    pub(crate) fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    pub(crate) fn cancel_request(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.loading = false;
    }

    /// Apply a worker only if no newer request has started. Errors keep the
    /// last good snapshot visible and are reported separately in the UI.
    pub(crate) fn complete_request(
        &mut self,
        generation: u64,
        result: Result<Vec<ScreenRow>, String>,
        notice: Option<String>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match result {
            Ok(rows) => {
                self.rows = rows
                    .into_iter()
                    .map(|row| (row.symbol.clone(), row))
                    .collect();
                self.updated = Some(Utc::now());
                self.error = notice;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
}

pub(crate) fn compare(
    state: &AppState,
    list_id: u64,
    left: &str,
    right: &str,
    now: DateTime<Utc>,
) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let sort = state.watchlist.sort;
    match sort.field {
        WatchSortField::Manual => manual_compare(&state.watchlist.lists, list_id, left, right),
        WatchSortField::Symbol => directed(left.cmp(right), sort.descending),
        WatchSortField::NextEarnings => {
            let value = |symbol: &str| {
                state.calendar.watch_earnings.info(symbol).map(|info| {
                    // Negative days keep the nearest report first in the
                    // default descending direction.
                    -(info.release_date - now.date_naive()).num_days() as f64
                })
            };
            compare_values(value(left), value(right), sort.descending).then_with(|| left.cmp(right))
        }
        field if field.uses_quotes() => {
            let left_value = state
                .series
                .quotes
                .get(left)
                .and_then(|quote| quote_value(quote, left, field, now, state.core.clock));
            let right_value = state
                .series
                .quotes
                .get(right)
                .and_then(|quote| quote_value(quote, right, field, now, state.core.clock));
            compare_values(left_value, right_value, sort.descending).then_with(|| left.cmp(right))
        }
        field => {
            let left_value = state
                .watchlist
                .metrics
                .rows
                .get(left)
                .and_then(|row| metric_value(row, field));
            let right_value = state
                .watchlist
                .metrics
                .rows
                .get(right)
                .and_then(|row| metric_value(row, field));
            compare_values(left_value, right_value, sort.descending).then_with(|| left.cmp(right))
        }
    }
}

/// Value used by the active field, exposed for deterministic UI diagnostics.
pub(crate) fn value(
    state: &AppState,
    symbol: &str,
    field: WatchSortField,
    now: DateTime<Utc>,
) -> Option<f64> {
    if field.uses_quotes() {
        return state
            .series
            .quotes
            .get(symbol)
            .and_then(|quote| quote_value(quote, symbol, field, now, state.core.clock));
    }
    if field == WatchSortField::NextEarnings {
        return state
            .calendar
            .watch_earnings
            .info(symbol)
            .map(|info| -(info.release_date - now.date_naive()).num_days() as f64);
    }
    state
        .watchlist
        .metrics
        .rows
        .get(symbol)
        .and_then(|row| metric_value(row, field))
}

fn manual_compare(
    lists: &[ui_state::Watchlist],
    list_id: u64,
    left: &str,
    right: &str,
) -> Ordering {
    let Some(list) = lists.iter().find(|list| list.id == list_id) else {
        return left.cmp(right);
    };
    let position = |symbol: &str| {
        list.symbols
            .iter()
            .position(|candidate| candidate == symbol)
            .unwrap_or(usize::MAX)
    };
    position(left)
        .cmp(&position(right))
        .then_with(|| left.cmp(right))
}

fn directed(ordering: Ordering, descending: bool) -> Ordering {
    if descending {
        ordering.reverse()
    } else {
        ordering
    }
}

/// Compare optional numeric values. unavailable and non-finite values always
/// stay last; direction reverses only the comparison between two real values.
pub(crate) fn compare_values(left: Option<f64>, right: Option<f64>, descending: bool) -> Ordering {
    let left = left.filter(|value| value.is_finite());
    let right = right.filter(|value| value.is_finite());
    match (left, right) {
        (Some(left), Some(right)) => directed(
            left.partial_cmp(&right).unwrap_or(Ordering::Equal),
            descending,
        ),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn quote_value(
    quote: &QuoteState,
    symbol: &str,
    field: WatchSortField,
    now: DateTime<Utc>,
    clock: Option<alpa_domain::Clock>,
) -> Option<f64> {
    let (daily, extended, phase) = quote.percentages(symbol, now, clock);
    match field {
        WatchSortField::LastPrice => quote.display_price(phase).to_f64(),
        WatchSortField::DailyChange => daily.and_then(|value| value.to_f64()),
        WatchSortField::ExtendedChange => extended.and_then(|value| value.to_f64()),
        _ => None,
    }
}

fn metric_value(row: &ScreenRow, field: WatchSortField) -> Option<f64> {
    match field {
        WatchSortField::Volume => row.volume,
        WatchSortField::AverageVolume => row.average_volume,
        WatchSortField::MarketCap => row.market_cap,
        WatchSortField::RelativeVolume => row.relative_volume,
        WatchSortField::Rsi => row.rsi,
        WatchSortField::Sma50 => row.sma50,
        WatchSortField::Sma200 => row.sma200,
        WatchSortField::Macd => row.macd,
        WatchSortField::MacdHistogram => row.macd_histogram,
        WatchSortField::Return1m => row.return_1m,
        WatchSortField::Return3m => row.return_3m,
        WatchSortField::Return6m => row.return_6m,
        WatchSortField::Return1y => row.return_1y,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    #[test]
    fn missing_values_stay_last_in_both_directions() {
        for descending in [false, true] {
            assert_eq!(compare_values(Some(1.0), None, descending), Ordering::Less);
            assert_eq!(
                compare_values(None, Some(1.0), descending),
                Ordering::Greater
            );
            assert_eq!(
                compare_values(Some(f64::NAN), Some(2.0), descending),
                Ordering::Greater
            );
            assert_eq!(
                compare_values(Some(1.0), Some(f64::INFINITY), descending),
                Ordering::Less
            );
        }
        assert_eq!(compare_values(Some(1.0), Some(2.0), false), Ordering::Less);
        assert_eq!(
            compare_values(Some(1.0), Some(2.0), true),
            Ordering::Greater
        );
    }

    #[test]
    fn every_metric_field_reads_its_own_value() {
        let row = ScreenRow {
            volume: Some(1.0),
            average_volume: Some(2.0),
            market_cap: Some(3.0),
            relative_volume: Some(4.0),
            rsi: Some(5.0),
            sma50: Some(6.0),
            sma200: Some(7.0),
            macd: Some(8.0),
            macd_histogram: Some(9.0),
            return_1m: Some(10.0),
            return_3m: Some(11.0),
            return_6m: Some(12.0),
            return_1y: Some(13.0),
            ..ScreenRow::default()
        };
        let fields = WatchSortField::ALL
            .into_iter()
            .filter(|field| field.requires_metrics());
        for (index, field) in fields.enumerate() {
            assert_eq!(
                metric_value(&row, field),
                Some(index as f64 + 1.0),
                "{}",
                field.label()
            );
        }
    }

    #[test]
    fn manual_order_comes_from_the_persisted_list() {
        let lists = vec![ui_state::Watchlist::new(
            7,
            "Main",
            vec!["C".into(), "A".into(), "B".into()],
        )];
        assert_eq!(manual_compare(&lists, 7, "C", "A"), Ordering::Less);
        assert_eq!(manual_compare(&lists, 7, "A", "B"), Ordering::Less);
        assert_eq!(manual_compare(&lists, 7, "B", "C"), Ordering::Greater);
    }

    #[test]
    fn quote_fields_use_the_displayed_session_values() {
        let quote = QuoteState {
            price: Decimal::new(105, 0),
            extended: Some(Decimal::new(110, 0)),
            last_close: Some(Decimal::new(100, 0)),
            prior_close: Some(Decimal::new(50, 0)),
            last_close_date: None,
            direct_change: None,
        };
        let now = DateTime::parse_from_rfc3339("2026-12-22T15:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(
            quote_value(&quote, "SPY", WatchSortField::DailyChange, now, None),
            Some(5.0)
        );
        assert_eq!(
            quote_value(&quote, "SPY", WatchSortField::LastPrice, now, None),
            Some(105.0)
        );
    }

    #[test]
    fn stale_metric_workers_cannot_replace_newer_snapshots() {
        let mut state = WatchMetricState::default();
        let first = state.begin_request();
        let second = state.begin_request();
        let stale = ScreenRow {
            symbol: "OLD".into(),
            rsi: Some(1.0),
            ..ScreenRow::default()
        };
        assert!(!state.complete_request(first, Ok(vec![stale]), None));
        assert!(state.loading);
        assert!(state.rows.is_empty());

        let current = ScreenRow {
            symbol: "NEW".into(),
            rsi: Some(2.0),
            ..ScreenRow::default()
        };
        assert!(state.complete_request(second, Ok(vec![current]), None));
        assert!(!state.loading);
        assert_eq!(state.rows["NEW"].rsi, Some(2.0));
        assert!(!state.rows.contains_key("OLD"));
    }

    #[test]
    fn metric_errors_keep_the_last_good_snapshot() {
        let mut state = WatchMetricState::default();
        let generation = state.begin_request();
        let row = ScreenRow {
            symbol: "SPY".into(),
            market_cap: Some(10.0),
            ..ScreenRow::default()
        };
        assert!(state.complete_request(generation, Ok(vec![row]), None));
        let generation = state.begin_request();
        assert!(state.complete_request(generation, Err("offline".into()), None));
        assert_eq!(state.rows["SPY"].market_cap, Some(10.0));
        assert_eq!(state.error.as_deref(), Some("offline"));

        state.begin_request();
        state.cancel_request();
        assert!(!state.loading);
    }

    #[test]
    fn preference_ids_round_trip_and_unknown_values_are_rejected() {
        for field in WatchSortField::ALL {
            assert_eq!(WatchSortField::parse(field.as_str()), Some(field));
        }
        assert_eq!(WatchSortField::parse("not-a-field"), None);
        assert_eq!(WatchSort::default().field, WatchSortField::Manual);
    }
}
