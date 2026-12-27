//! Provider-neutral stock screener query and result types.
//!
//! The desktop shell and CLI build a ScreenQuery and hand it to a provider.
//! TradingView is the first provider; the local indicator engine can implement
//! the same model later without changing the UI.

use serde::{Deserialize, Serialize};

pub const MAX_SCREEN_FILTERS: usize = 12;
pub const MAX_SCREEN_LIMIT: usize = 500;
pub const MAX_SCREEN_OFFSET: usize = 10_000;
pub const MAX_SAVED_SCREENS: usize = 20;

/// Which engine answers a screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenProvider {
    #[default]
    TradingView,
    Local,
    /// Anonymous Webull guest screener; opt-in and read-only.
    Webull,
}

impl ScreenProvider {
    pub const fn label(self) -> &'static str {
        match self {
            Self::TradingView => "TradingView",
            Self::Local => "Local (Alpaca)",
            Self::Webull => "Webull (guest)",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_'], "")
            .as_str()
        {
            "tradingview" | "tv" => Some(Self::TradingView),
            "local" | "alpaca" => Some(Self::Local),
            "webull" => Some(Self::Webull),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TradingView => "tradingview",
            Self::Local => "local",
            Self::Webull => "webull",
        }
    }
}

/// Optional secondary source for fundamentals on local screener scans.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FundamentalsSource {
    /// No fundamentals: local rows keep bar-derived values only.
    #[default]
    None,
    /// Fill fields from the public TradingView scanner. Unofficial.
    TradingView,
    /// Fill fields from Finnhub's free API with a user-supplied key.
    Finnhub,
}

impl FundamentalsSource {
    pub const ALL: [Self; 3] = [Self::None, Self::TradingView, Self::Finnhub];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::TradingView => "tradingview",
            Self::Finnhub => "finnhub",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "Off",
            Self::TradingView => "TradingView (unofficial)",
            Self::Finnhub => "Finnhub (free API key)",
        }
    }

    pub const fn requires_key(self) -> bool {
        matches!(self, Self::Finnhub)
    }

    pub const fn is_enabled(self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value
            .trim()
            .to_ascii_lowercase()
            .replace(['-', '_'], "")
            .as_str()
        {
            "" | "none" | "off" => Some(Self::None),
            "tradingview" | "tv" | "on" => Some(Self::TradingView),
            "finnhub" | "fh" => Some(Self::Finnhub),
            _ => None,
        }
    }
}

/// Sector names used by the screener filter and by provider normalization.
/// The first entry is the "no filter" sentinel and is never a real sector.
pub const SECTORS: [&str; 21] = [
    "Any sector",
    "Commercial Services",
    "Communications",
    "Consumer Durables",
    "Consumer Non-Durables",
    "Consumer Services",
    "Distribution Services",
    "Electronic Technology",
    "Energy Minerals",
    "Finance",
    "Health Services",
    "Health Technology",
    "Industrial Services",
    "Miscellaneous",
    "Non-Energy Minerals",
    "Process Industries",
    "Producer Manufacturing",
    "Retail Trade",
    "Technology Services",
    "Transportation",
    "Utilities",
];

mod field;

use field::is_local_fundamental;
pub use field::ScreenField;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterOp {
    Greater,
    Less,
    Between,
    Equals,
}

impl FilterOp {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Greater => "greater than",
            Self::Less => "less than",
            Self::Between => "between",
            Self::Equals => "equals",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "gt" | "greater" | ">" | "above" | "min" => Some(Self::Greater),
            "lt" | "less" | "<" | "below" | "max" => Some(Self::Less),
            "between" | "range" | ".." => Some(Self::Between),
            "eq" | "equals" | "=" | "is" => Some(Self::Equals),
            _ => None,
        }
    }
}

/// Filter operand. Tagged so saved screens stay readable in TOML.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ScreenValue {
    Number(f64),
    Text(String),
    Range([f64; 2]),
}

impl ScreenValue {
    pub fn number(value: f64) -> Self {
        Self::Number(value)
    }

    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn range(low: f64, high: f64) -> Self {
        Self::Range([low, high])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenFilter {
    pub field: ScreenField,
    pub op: FilterOp,
    pub value: ScreenValue,
}

impl ScreenFilter {
    pub fn validate(&self) -> Result<(), String> {
        let field = self.field.label();
        match (self.op, &self.value) {
            (FilterOp::Between, ScreenValue::Range([low, high])) => {
                if !low.is_finite() || !high.is_finite() {
                    return Err(format!("{field}: range bounds must be finite"));
                }
                if low > high {
                    return Err(format!("{field}: range start is above its end"));
                }
                if !self.field.is_numeric() {
                    return Err(format!("{field}: ranges need a numeric field"));
                }
                Ok(())
            }
            (FilterOp::Between, _) => Err(format!("{field}: between needs a range")),
            (FilterOp::Greater | FilterOp::Less, ScreenValue::Number(value)) => {
                if !value.is_finite() {
                    return Err(format!("{field}: value must be finite"));
                }
                if !self.field.is_numeric() {
                    return Err(format!("{field}: this field is not numeric"));
                }
                Ok(())
            }
            (FilterOp::Greater | FilterOp::Less, _) => {
                Err(format!("{field}: this operation needs a number"))
            }
            (FilterOp::Equals, ScreenValue::Number(value)) => {
                if !value.is_finite() || !self.field.is_numeric() {
                    return Err(format!("{field}: invalid numeric equality"));
                }
                Ok(())
            }
            (FilterOp::Equals, ScreenValue::Text(value)) => {
                if value.trim().is_empty() {
                    return Err(format!("{field}: text cannot be empty"));
                }
                if matches!(self.field, ScreenField::Symbol | ScreenField::Sector) {
                    Ok(())
                } else {
                    Err(format!("{field}: this field does not filter by text"))
                }
            }
            (FilterOp::Equals, ScreenValue::Range(_)) => {
                Err(format!("{field}: equality does not take a range"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenSort {
    pub field: ScreenField,
    pub descending: bool,
}

impl Default for ScreenSort {
    fn default() -> Self {
        Self {
            field: ScreenField::MarketCap,
            descending: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenQuery {
    pub filters: Vec<ScreenFilter>,
    pub sort: ScreenSort,
    pub limit: usize,
    pub offset: usize,
}

impl Default for ScreenQuery {
    fn default() -> Self {
        Self {
            filters: Vec::new(),
            sort: ScreenSort::default(),
            limit: 100,
            offset: 0,
        }
    }
}

impl ScreenQuery {
    /// Clamp bounds and drop filters that cannot be evaluated.
    pub fn normalize(mut self) -> Self {
        self.filters.retain(|filter| filter.validate().is_ok());
        self.filters.truncate(MAX_SCREEN_FILTERS);
        self.limit = self.limit.clamp(1, MAX_SCREEN_LIMIT);
        self.offset = self.offset.min(MAX_SCREEN_OFFSET);
        self
    }

    /// Validate for a specific provider with its default capabilities. The
    /// local engine cannot evaluate fundamentals or sector filters, so those
    /// are rejected up front.
    pub fn validate_for(&self, provider: ScreenProvider) -> Result<(), String> {
        self.validate_for_with(provider, false)
    }

    /// Validate for a provider, declaring whether fundamentals are available.
    /// Only the local engine changes behaviour: with an opt-in fundamentals
    /// source it can filter and sort by market cap, P/E, dividend yield, and
    /// sector. TradingView always has fundamentals but no recommendation in
    /// the local engine, so that field stays local-rejected either way.
    pub fn validate_for_with(
        &self,
        provider: ScreenProvider,
        fundamentals_available: bool,
    ) -> Result<(), String> {
        self.validate()?;
        if provider == ScreenProvider::Local {
            let available = |field: ScreenField| {
                fundamentals_available
                    && matches!(
                        field,
                        ScreenField::MarketCap
                            | ScreenField::Pe
                            | ScreenField::DividendYield
                            | ScreenField::Sector
                    )
            };
            for filter in &self.filters {
                if is_local_fundamental(filter.field) && !available(filter.field) {
                    return Err(format!(
                        "{} is not available in the local screener without a fundamentals source",
                        filter.field.label()
                    ));
                }
            }
            if is_local_fundamental(self.sort.field) && !available(self.sort.field) {
                return Err(format!(
                    "sorting by {} is not available in the local screener without a fundamentals source",
                    self.sort.field.label()
                ));
            }
        }
        if provider == ScreenProvider::Webull {
            // Only the rule ids verified against the guest response are
            // accepted; an unknown one is ignored silently by the route.
            const SUPPORTED: [ScreenField; 3] = [
                ScreenField::Price,
                ScreenField::Volume,
                ScreenField::MarketCap,
            ];
            for filter in &self.filters {
                if !SUPPORTED.contains(&filter.field) {
                    return Err(format!(
                        "{} is not available in the Webull screener",
                        filter.field.label()
                    ));
                }
                if !matches!(
                    filter.op,
                    FilterOp::Greater | FilterOp::Less | FilterOp::Between
                ) {
                    return Err(format!(
                        "{}: the Webull screener accepts a numeric range only",
                        filter.field.label()
                    ));
                }
            }
            if self.sort.field != ScreenField::MarketCap || !self.sort.descending {
                return Err(format!(
                    "the Webull screener sorts by market capitalization, highest first; {} {} is not supported",
                    self.sort.field.label(),
                    if self.sort.descending { "descending" } else { "ascending" }
                ));
            }
            if self.offset > 0 {
                return Err(
                    "the Webull screener returns the top rows only; offsets are not supported"
                        .to_string(),
                );
            }
        }
        if provider == ScreenProvider::TradingView {
            for filter in &self.filters {
                if filter.field.is_local_only() {
                    return Err(format!(
                        "{} is only available in the local screener",
                        filter.field.label()
                    ));
                }
            }
            if self.sort.field.is_local_only() {
                return Err(format!(
                    "sorting by {} is only available in the local screener",
                    self.sort.field.label()
                ));
            }
        }
        Ok(())
    }

    /// Whether the query filters or sorts by a field that needs
    /// fundamentals. Callers can use this to fetch only the rows they will
    /// display when no fundamental field is involved.
    pub fn uses_fundamentals(&self) -> bool {
        self.filters
            .iter()
            .any(|filter| is_local_fundamental(filter.field))
            || is_local_fundamental(self.sort.field)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.filters.len() > MAX_SCREEN_FILTERS {
            return Err(format!("at most {MAX_SCREEN_FILTERS} filters are allowed"));
        }
        if self.limit == 0 || self.limit > MAX_SCREEN_LIMIT {
            return Err(format!("limit must be between 1 and {MAX_SCREEN_LIMIT}"));
        }
        if self.offset > MAX_SCREEN_OFFSET {
            return Err(format!("offset must be at most {MAX_SCREEN_OFFSET}"));
        }
        for filter in &self.filters {
            filter.validate()?;
        }
        Ok(())
    }
}

/// One scanned company, with exchange-qualified symbol.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScreenRow {
    pub symbol: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub price: Option<f64>,
    /// Percent change: -0.28 means down 0.28%.
    #[serde(default)]
    pub change: Option<f64>,
    #[serde(default)]
    pub volume: Option<f64>,
    #[serde(default)]
    pub market_cap: Option<f64>,
    #[serde(default)]
    pub pe: Option<f64>,
    /// Percent: 1.5 means 1.5%.
    #[serde(default)]
    pub dividend_yield: Option<f64>,
    #[serde(default)]
    pub sector: String,
    #[serde(default)]
    pub rsi: Option<f64>,
    #[serde(default)]
    pub sma50: Option<f64>,
    #[serde(default)]
    pub sma200: Option<f64>,
    #[serde(default)]
    pub macd: Option<f64>,
    /// Average daily volume over the last 10 completed sessions.
    #[serde(default)]
    pub average_volume: Option<f64>,
    /// Today's volume divided by the 10-day average: 1.4 means 140%.
    #[serde(default)]
    pub relative_volume: Option<f64>,
    #[serde(default)]
    pub week52_high: Option<f64>,
    #[serde(default)]
    pub week52_low: Option<f64>,
    /// MACD line minus its signal line.
    #[serde(default)]
    pub macd_histogram: Option<f64>,
    /// Percent of the SMA 50 above the SMA 200: positive is a golden-trend
    /// regime, negative is a death-trend regime.
    #[serde(default)]
    pub sma50_vs_sma200: Option<f64>,
    /// Whether MACD crossed above its signal on the latest bar.
    #[serde(default)]
    pub macd_cross_up: Option<bool>,
    /// Percent change over the last 21 trading sessions.
    #[serde(default)]
    pub return_1m: Option<f64>,
    /// Percent change over the last 63 trading sessions.
    #[serde(default)]
    pub return_3m: Option<f64>,
    /// Percent change over the last 126 trading sessions.
    #[serde(default)]
    pub return_6m: Option<f64>,
    /// Percent change over the last 252 trading sessions.
    #[serde(default)]
    pub return_1y: Option<f64>,
    /// Trailing return minus the benchmark's over the same window, in
    /// percentage points. Positive means the symbol beat the benchmark.
    #[serde(default)]
    pub excess_1m: Option<f64>,
    #[serde(default)]
    pub excess_3m: Option<f64>,
    #[serde(default)]
    pub excess_6m: Option<f64>,
    #[serde(default)]
    pub excess_1y: Option<f64>,
    #[serde(default)]
    pub recommendation: Option<f64>,
    /// Listing id from the provider, when it has one. It lets a click select
    /// the exact listing instead of guessing from the symbol.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<u64>,
    /// The provider's exchange code for that listing. It travels with the row so
    /// the listing survives for as long as the row is on screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_exchange: Option<String>,
}

impl ScreenRow {
    /// Symbol without the provider's exchange prefix.
    pub fn plain_symbol(&self) -> &str {
        self.symbol.rsplit(':').next().unwrap_or(&self.symbol)
    }

    /// Percent below the 52-week high: -3.2 means 3.2% under the high.
    pub fn off_high(&self) -> Option<f64> {
        match (self.price, self.week52_high) {
            (Some(price), Some(high)) if high > 0.0 => Some((price / high - 1.0) * 100.0),
            _ => None,
        }
    }

    /// Whether SMA 50 sits above SMA 200.
    pub fn sma50_above_sma200(&self) -> Option<bool> {
        self.sma50_vs_sma200.map(|value| value > 0.0)
    }

    /// Percent above the 52-week low: 12.5 means 12.5% over the low.
    pub fn above_low(&self) -> Option<f64> {
        match (self.price, self.week52_low) {
            (Some(price), Some(low)) if low > 0.0 => Some((price / low - 1.0) * 100.0),
            _ => None,
        }
    }

    /// Whether the plain symbol can be loaded on the AlpaCanvas chart.
    pub fn chartable(&self) -> bool {
        let symbol = self.plain_symbol();
        !symbol.is_empty()
            && symbol.len() <= 16
            && symbol.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScreenResult {
    #[serde(default)]
    pub total: usize,
    #[serde(default)]
    pub rows: Vec<ScreenRow>,
    #[serde(default)]
    pub provider: ScreenProvider,
}

/// A named query the user can re-run later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedScreen {
    pub name: String,
    pub query: ScreenQuery,
    #[serde(default)]
    pub provider: ScreenProvider,
}

impl SavedScreen {
    /// Trim a display name and reject empty or control-only names.
    pub fn clean_name(value: &str) -> Option<String> {
        let name: String = value
            .trim()
            .chars()
            .filter(|character| !character.is_control())
            .take(60)
            .collect();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }
}

/// Inputs collected from the screener dialog or CLI. Empty values mean no
/// filter.
#[derive(Clone, Debug, Default)]
pub struct ScreenInput {
    pub min_cap: Option<f64>,
    pub max_cap: Option<f64>,
    pub min_price: Option<f64>,
    pub max_price: Option<f64>,
    pub min_volume: Option<f64>,
    pub min_change: Option<f64>,
    pub max_change: Option<f64>,
    pub max_pe: Option<f64>,
    pub min_yield: Option<f64>,
    pub min_rsi: Option<f64>,
    pub max_rsi: Option<f64>,
    pub sector: Option<String>,
    pub sort: ScreenSort,
    pub limit: usize,
    pub offset: usize,
}

impl ScreenInput {
    pub fn new() -> Self {
        Self {
            sort: ScreenSort::default(),
            limit: 100,
            ..Self::default()
        }
    }
}

/// Translate dialog or CLI values into a provider-neutral query.
pub fn build_query(input: &ScreenInput) -> ScreenQuery {
    let mut filters = Vec::new();
    push_bounds(
        &mut filters,
        ScreenField::MarketCap,
        input.min_cap,
        input.max_cap,
    );
    push_bounds(
        &mut filters,
        ScreenField::Price,
        input.min_price,
        input.max_price,
    );
    push_bounds(
        &mut filters,
        ScreenField::Change,
        input.min_change,
        input.max_change,
    );
    push_bounds(&mut filters, ScreenField::Rsi, input.min_rsi, input.max_rsi);
    if let Some(volume) = input.min_volume {
        filters.push(ScreenFilter {
            field: ScreenField::Volume,
            op: FilterOp::Greater,
            value: ScreenValue::Number(volume),
        });
    }
    if let Some(pe) = input.max_pe {
        filters.push(ScreenFilter {
            field: ScreenField::Pe,
            op: FilterOp::Less,
            value: ScreenValue::Number(pe),
        });
    }
    if let Some(yield_value) = input.min_yield {
        filters.push(ScreenFilter {
            field: ScreenField::DividendYield,
            op: FilterOp::Greater,
            value: ScreenValue::Number(yield_value),
        });
    }
    if let Some(sector) = input
        .sector
        .as_deref()
        .map(str::trim)
        .filter(|sector| !sector.is_empty() && *sector != "Any sector")
    {
        filters.push(ScreenFilter {
            field: ScreenField::Sector,
            op: FilterOp::Equals,
            value: ScreenValue::text(sector),
        });
    }
    ScreenQuery {
        filters,
        sort: input.sort,
        limit: input.limit,
        offset: input.offset,
    }
    .normalize()
}

fn push_bounds(
    filters: &mut Vec<ScreenFilter>,
    field: ScreenField,
    min: Option<f64>,
    max: Option<f64>,
) {
    match (min, max) {
        (Some(low), Some(high)) => {
            let (low, high) = if low <= high {
                (low, high)
            } else {
                (high, low)
            };
            filters.push(ScreenFilter {
                field,
                op: FilterOp::Between,
                value: ScreenValue::range(low, high),
            });
        }
        (Some(value), None) => filters.push(ScreenFilter {
            field,
            op: FilterOp::Greater,
            value: ScreenValue::Number(value),
        }),
        (None, Some(value)) => filters.push(ScreenFilter {
            field,
            op: FilterOp::Less,
            value: ScreenValue::Number(value),
        }),
        (None, None) => {}
    }
}

/// Parse a user-entered amount such as 10b, 500m, 1.5e9, or 1,000,000.
pub fn parse_amount(value: &str) -> Result<Option<f64>, String> {
    let value = value.trim().trim_start_matches('$').replace([',', '_'], "");
    if value.is_empty() {
        return Ok(None);
    }
    let (number, multiplier) = match value.chars().last() {
        Some('k' | 'K') => (&value[..value.len() - 1], 1e3),
        Some('m' | 'M') => (&value[..value.len() - 1], 1e6),
        Some('b' | 'B') => (&value[..value.len() - 1], 1e9),
        Some('t' | 'T') => (&value[..value.len() - 1], 1e12),
        _ => (value.as_str(), 1.0),
    };
    let parsed = number
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("invalid number: {value}"))?;
    let amount = parsed * multiplier;
    if !amount.is_finite() || amount < 0.0 {
        return Err(format!("invalid amount: {value}"));
    }
    Ok(Some(amount))
}

/// Short labels for long numbers.
pub fn format_amount(value: Option<f64>) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return "—".to_string();
    };
    let value = value.abs();
    let (scaled, suffix) = if value >= 1e12 {
        (value / 1e12, "T")
    } else if value >= 1e9 {
        (value / 1e9, "B")
    } else if value >= 1e6 {
        (value / 1e6, "M")
    } else if value >= 1e3 {
        (value / 1e3, "K")
    } else {
        (value, "")
    };
    if suffix.is_empty() {
        format!("{scaled:.0}")
    } else {
        format!("{scaled:.2}{suffix}")
    }
}

pub fn format_price(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => format!("{}{value:.2}", '$'),
        _ => "—".to_string(),
    }
}

pub fn format_percent(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => format!("{value:+.2}%"),
        _ => "—".to_string(),
    }
}

pub fn format_number(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() => format!("{value:.2}"),
        _ => "—".to_string(),
    }
}

#[cfg(test)]
mod tests;
