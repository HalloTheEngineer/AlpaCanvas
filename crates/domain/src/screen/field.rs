//! Screener columns: the canonical field list, labels, and parsing.

use serde::{Deserialize, Serialize};

/// A column the screener can filter or sort by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenField {
    Symbol,
    Name,
    Price,
    Change,
    Volume,
    MarketCap,
    Pe,
    DividendYield,
    Sector,
    Rsi,
    Sma50,
    Sma200,
    Macd,
    AverageVolume,
    RelativeVolume,
    Week52High,
    Week52Low,
    FromWeek52High,
    FromWeek52Low,
    PriceVsSma50,
    PriceVsSma200,
    MacdHistogram,
    Sma50VsSma200,
    MacdCrossUp,
    Return1M,
    Return3M,
    Return6M,
    Return1Y,
    /// Trailing return minus the benchmark's return over the same window.
    Excess1M,
    Excess3M,
    Excess6M,
    Excess1Y,
    Recommendation,
}

impl ScreenField {
    pub const ALL: [ScreenField; 33] = [
        Self::Symbol,
        Self::Name,
        Self::Price,
        Self::Change,
        Self::Volume,
        Self::MarketCap,
        Self::Pe,
        Self::DividendYield,
        Self::Sector,
        Self::Rsi,
        Self::Sma50,
        Self::Sma200,
        Self::Macd,
        Self::AverageVolume,
        Self::RelativeVolume,
        Self::Week52High,
        Self::Week52Low,
        Self::FromWeek52High,
        Self::FromWeek52Low,
        Self::PriceVsSma50,
        Self::PriceVsSma200,
        Self::MacdHistogram,
        Self::Sma50VsSma200,
        Self::MacdCrossUp,
        Self::Return1M,
        Self::Return3M,
        Self::Return6M,
        Self::Return1Y,
        Self::Excess1M,
        Self::Excess3M,
        Self::Excess6M,
        Self::Excess1Y,
        Self::Recommendation,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Symbol => "Symbol",
            Self::Name => "Name",
            Self::Price => "Price",
            Self::Change => "Change %",
            Self::Volume => "Volume",
            Self::MarketCap => "Market cap",
            Self::Pe => "P/E",
            Self::DividendYield => "Dividend yield",
            Self::Sector => "Sector",
            Self::Rsi => "RSI",
            Self::Sma50 => "SMA 50",
            Self::Sma200 => "SMA 200",
            Self::Macd => "MACD",
            Self::AverageVolume => "Average volume",
            Self::RelativeVolume => "Relative volume",
            Self::Week52High => "52-week high",
            Self::Week52Low => "52-week low",
            Self::FromWeek52High => "Off 52-week high",
            Self::FromWeek52Low => "Above 52-week low",
            Self::PriceVsSma50 => "Price vs SMA 50",
            Self::PriceVsSma200 => "Price vs SMA 200",
            Self::MacdHistogram => "MACD histogram",
            Self::Sma50VsSma200 => "SMA 50 vs SMA 200",
            Self::MacdCrossUp => "MACD cross up",
            Self::Return1M => "1-month return",
            Self::Return3M => "3-month return",
            Self::Return6M => "6-month return",
            Self::Return1Y => "1-year return",
            Self::Excess1M => "1M vs benchmark",
            Self::Excess3M => "3M vs benchmark",
            Self::Excess6M => "6M vs benchmark",
            Self::Excess1Y => "1Y vs benchmark",
            Self::Recommendation => "Rating",
        }
    }

    pub const fn is_numeric(self) -> bool {
        !matches!(self, Self::Symbol | Self::Name | Self::Sector)
    }

    /// Fields derived from other row values. The TradingView scanner cannot
    /// filter or sort by them, so they remain local-only.
    pub const fn is_local_only(self) -> bool {
        matches!(
            self,
            Self::FromWeek52High
                | Self::FromWeek52Low
                | Self::PriceVsSma50
                | Self::PriceVsSma200
                | Self::MacdHistogram
                | Self::Sma50VsSma200
                | Self::MacdCrossUp
                | Self::Return1M
                | Self::Return3M
                | Self::Return6M
                | Self::Return1Y
                | Self::Excess1M
                | Self::Excess3M
                | Self::Excess6M
                | Self::Excess1Y
        )
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace(['-', ' '], "_")
            .as_str()
        {
            "symbol" | "sym" => Some(Self::Symbol),
            "name" | "description" => Some(Self::Name),
            "price" | "close" => Some(Self::Price),
            "change" | "change_percent" | "change_pct" => Some(Self::Change),
            "volume" | "vol" => Some(Self::Volume),
            "market_cap" | "marketcap" | "cap" => Some(Self::MarketCap),
            "pe" | "p/e" | "price_earnings" | "price_earnings_ttm" => Some(Self::Pe),
            "dividend_yield" | "yield" | "dividend" => Some(Self::DividendYield),
            "sector" => Some(Self::Sector),
            "rsi" => Some(Self::Rsi),
            "sma50" | "sma_50" => Some(Self::Sma50),
            "sma200" | "sma_200" => Some(Self::Sma200),
            "macd" => Some(Self::Macd),
            "average_volume" | "avg_volume" | "avgvol" => Some(Self::AverageVolume),
            "relative_volume" | "rel_volume" | "rvol" => Some(Self::RelativeVolume),
            "week52_high" | "52w_high" | "high_52w" => Some(Self::Week52High),
            "week52_low" | "52w_low" | "low_52w" => Some(Self::Week52Low),
            "from_week52_high" | "off_high" | "52w_off_high" => Some(Self::FromWeek52High),
            "from_week52_low" | "above_low" | "52w_above_low" => Some(Self::FromWeek52Low),
            "price_vs_sma50" | "price_vs_sma_50" | "sma50_distance" => Some(Self::PriceVsSma50),
            "price_vs_sma200" | "price_vs_sma_200" | "sma200_distance" => Some(Self::PriceVsSma200),
            "macd_histogram" | "macd_hist" => Some(Self::MacdHistogram),
            "sma50_vs_sma200" | "sma50_over_sma200" | "golden_trend" => Some(Self::Sma50VsSma200),
            "macd_cross_up" | "macd_crossover" => Some(Self::MacdCrossUp),
            "return_1m" | "1m_return" | "1_month_return" | "perf_1m" | "perf.1m" => {
                Some(Self::Return1M)
            }
            "return_3m" | "3m_return" | "3_month_return" | "perf_3m" | "perf.3m" => {
                Some(Self::Return3M)
            }
            "return_6m" | "6m_return" | "6_month_return" | "perf_6m" | "perf.6m" => {
                Some(Self::Return6M)
            }
            "return_1y" | "1y_return" | "1_year_return" | "perf_1y" | "perf.1y" => {
                Some(Self::Return1Y)
            }
            "excess_1m" | "1m_vs_spy" | "rel_1m" | "alpha_1m" => Some(Self::Excess1M),
            "excess_3m" | "3m_vs_spy" | "rel_3m" | "alpha_3m" => Some(Self::Excess3M),
            "excess_6m" | "6m_vs_spy" | "rel_6m" | "alpha_6m" => Some(Self::Excess6M),
            "excess_1y" | "1y_vs_spy" | "rel_1y" | "alpha_1y" => Some(Self::Excess1Y),
            "recommendation" | "recommend" | "rating" => Some(Self::Recommendation),
            _ => None,
        }
    }
}

/// Fields the local engine only answers through an optional fundamentals
/// source. Recommendation is never available locally.
pub(super) const fn is_local_fundamental(field: ScreenField) -> bool {
    matches!(
        field,
        ScreenField::MarketCap
            | ScreenField::Pe
            | ScreenField::DividendYield
            | ScreenField::Sector
            | ScreenField::Recommendation
    )
}
