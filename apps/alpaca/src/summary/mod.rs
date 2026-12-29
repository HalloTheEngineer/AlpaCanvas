//! The copyable watchlist summary.
//!
//! One text block per watchlist, in the format the user works in: a market
//! snapshot, then one section per symbol. The block is built from fields that
//! were actually read; anything missing is written as `N/A` rather than
//! estimated. The collector fills these types, and `format::render` turns them
//! into text — a pure function, so the contract is testable without a network.

pub(crate) mod collect;
pub(crate) mod format;
pub(crate) mod news;

use chrono::NaiveDate;

/// Which session the snapshot describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Session {
    PreMarket,
    Regular,
    AfterHours,
    Closed,
}

impl Session {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::PreMarket => "PRE",
            Self::Regular => "REG",
            Self::AfterHours => "AH",
            Self::Closed => "CLOSED",
        }
    }

    /// The session at `now`, exchange-local. Pre-market runs 04:00–09:30 ET,
    /// the regular session 09:30–16:00, and after-hours 16:00–20:00; a weekend
    /// or holiday is closed.
    pub(crate) fn at(now: chrono::DateTime<chrono::Utc>) -> Self {
        use chrono::Timelike;
        let clock = alpa_chart::et_clock(now);
        if !alpa_domain::calendar::is_trading_day(clock.date()) {
            return Self::Closed;
        }
        match clock.hour() * 60 + clock.minute() {
            240..=569 => Self::PreMarket,
            570..=959 => Self::Regular,
            960..=1199 => Self::AfterHours,
            _ => Self::Closed,
        }
    }
}

/// Where the block's daily bars come from.
///
/// The technical line is only useful if it describes the candles on screen, so
/// the summary follows the chart's provider instead of always using Alpaca.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BarsSource {
    #[default]
    Alpaca,
    TradingView,
}

impl BarsSource {
    /// The value saved in `ui.toml` as `market_data`.
    pub(crate) fn from_config(value: &str) -> Self {
        if value.trim().eq_ignore_ascii_case("tradingview") {
            Self::TradingView
        } else {
            Self::Alpaca
        }
    }
}

/// A number and the day it was observed, so a provider that lags says so.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Metric {
    pub(crate) value: Option<f64>,
    pub(crate) date: Option<NaiveDate>,
}

/// An index or ETF quoted with its one-day and one-week change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pair {
    pub(crate) price: Option<f64>,
    pub(crate) day: Option<f64>,
    pub(crate) week: Option<f64>,
}

/// Classic floor-trader pivots from the last completed session.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pivots {
    pub(crate) s1: f64,
    pub(crate) s2: f64,
    pub(crate) r1: f64,
    pub(crate) r2: f64,
}

/// Analyst coverage, with the buy side folded together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RatingCounts {
    pub(crate) buy: u32,
    pub(crate) hold: u32,
    pub(crate) sell: u32,
}

/// One analyst action, with the day it was published.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RatingChange {
    pub(crate) date: NaiveDate,
    pub(crate) firm: String,
    pub(crate) action: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) reason: Option<String>,
    /// True when the move is a price target rather than a grade, so the line
    /// reads with prices instead of an old->new grade arrow.
    pub(crate) target: bool,
}

/// What a multiple is computed over, so a fiscal-year figure is never labelled
/// as a trailing-twelve-month one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Basis {
    Ttm,
    Fy,
    Provider,
}

impl Basis {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Ttm => "TTM",
            Self::Fy => "FY",
            Self::Provider => "provider",
        }
    }
}

/// The next scheduled report and the estimates published for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NextEarnings {
    pub(crate) date: NaiveDate,
    pub(crate) estimate_revenue: Option<f64>,
    pub(crate) estimate_eps: Option<f64>,
    /// The provider's slot: before the open, after the close, or during hours.
    pub(crate) slot: Option<&'static str>,
}

/// One dated news bullet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NewsLine {
    pub(crate) date: NaiveDate,
    pub(crate) text: String,
}

/// Everything one symbol contributes to its section.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SymbolSummary {
    pub(crate) symbol: String,
    /// True for crypto pairs, which have no filings, analysts or earnings, so
    /// the equity-only lines are left out of their section.
    pub(crate) crypto: bool,
    pub(crate) price: Option<f64>,
    /// Extended-hours change, when the quote is outside the regular session.
    pub(crate) extended: Option<f64>,
    pub(crate) perf_1d: Option<f64>,
    pub(crate) perf_1w: Option<f64>,
    pub(crate) perf_1m: Option<f64>,
    pub(crate) perf_ytd: Option<f64>,
    pub(crate) low_52w: Option<f64>,
    pub(crate) high_52w: Option<f64>,
    pub(crate) pivots: Option<Pivots>,
    pub(crate) rsi: Option<f64>,
    pub(crate) vs_sma50: Option<f64>,
    pub(crate) vs_sma200: Option<f64>,
    pub(crate) rel_vol: Option<f64>,
    /// The newest session the bar-derived fields cover.
    pub(crate) bars_date: Option<NaiveDate>,
    pub(crate) market_cap: Option<f64>,
    pub(crate) enterprise_value: Option<f64>,
    pub(crate) cash: Option<f64>,
    /// The filing period the cash figure comes from.
    pub(crate) cash_date: Option<NaiveDate>,
    pub(crate) debt: Option<f64>,
    pub(crate) debt_date: Option<NaiveDate>,
    /// Trailing multiples, read from a source or built from two read values.
    pub(crate) pe_ttm: Option<f64>,
    pub(crate) pe_ttm_basis: Option<Basis>,
    pub(crate) pe_ttm_period: Option<NaiveDate>,
    pub(crate) ev_sales_ttm: Option<f64>,
    pub(crate) ev_sales_basis: Option<Basis>,
    pub(crate) ev_sales_period: Option<NaiveDate>,
    /// Net profit margin, trailing twelve months, as a percent. It is the only
    /// profitability figure we read, and it says profitable or not.
    pub(crate) net_margin: Option<f64>,
    /// True when the trailing operating income is positive; net income only
    /// when the filings do not state operating income.
    pub(crate) profitable: Option<bool>,
    pub(crate) rating: Option<RatingCounts>,
    /// The month the coverage counts describe.
    pub(crate) rating_period: Option<NaiveDate>,
    pub(crate) median_pt: Option<f64>,
    pub(crate) avg_pt: Option<f64>,
    pub(crate) recent: Vec<RatingChange>,
    pub(crate) next_earnings: Option<NextEarnings>,
    pub(crate) news: Vec<NewsLine>,
}

/// The whole block.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub(crate) as_of: Option<chrono::DateTime<chrono::Utc>>,
    pub(crate) session: Option<Session>,
    pub(crate) eur_usd: Metric,
    pub(crate) spy: Pair,
    pub(crate) qqq: Pair,
    pub(crate) soxx: Pair,
    pub(crate) vix: Metric,
    pub(crate) us10y: Metric,
    pub(crate) wti: Metric,
    /// Watchlist events in the next fourteen days, already dated.
    pub(crate) events: Vec<String>,
    pub(crate) symbols: Vec<SymbolSummary>,
}
