//! Account, order, position, clock, and bar payloads.

use crate::decimal;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::fmt;

/// An equity symbol. Uppercased on construction and compared case-insensitively.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Symbol(String);

impl Symbol {
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into().trim().to_ascii_uppercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn market(&self) -> crate::Market {
        crate::Market::from_symbol(&self.0)
    }

    pub fn is_crypto(&self) -> bool {
        self.market().is_crypto()
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Symbol {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl From<String> for Symbol {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl AsRef<str> for Symbol {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub symbol: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "class")]
    pub asset_class: String,
    #[serde(default)]
    pub exchange: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tradable: bool,
    #[serde(default)]
    pub fractionable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    #[serde(default)]
    pub account_number: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub cash: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub buying_power: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub equity: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub last_equity: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub long_market_value: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub short_market_value: Option<Decimal>,
    #[serde(default)]
    pub daytrade_count: Option<i64>,
    #[serde(default)]
    pub pattern_day_trader: Option<bool>,
    #[serde(default)]
    pub trading_blocked: Option<bool>,
    #[serde(default)]
    pub account_blocked: Option<bool>,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub crypto_status: Option<String>,
}

impl Account {
    /// Day P&L derived from equity vs. previous close equity.
    pub fn day_pl(&self) -> Option<Decimal> {
        Some(self.equity? - self.last_equity?)
    }

    pub fn day_pl_pct(&self) -> Option<Decimal> {
        let last = self.last_equity?;
        if last.is_zero() {
            return None;
        }
        Some((self.equity? - last) / last)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    #[serde(default)]
    pub asset_id: Option<String>,
    pub symbol: Symbol,
    #[serde(default)]
    pub exchange: Option<String>,
    #[serde(default)]
    pub asset_class: Option<String>,
    #[serde(default, deserialize_with = "decimal::required")]
    pub qty: Decimal,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub qty_available: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub avg_entry_price: Option<Decimal>,
    #[serde(default)]
    pub side: Option<String>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub market_value: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub cost_basis: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub unrealized_pl: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub unrealized_plpc: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub current_price: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub lastday_price: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub change_today: Option<Decimal>,
}

impl Position {
    pub fn is_short(&self) -> bool {
        self.side.as_deref() == Some("short") || self.qty.is_sign_negative()
    }

    /// The position's price change since the previous close, as a fraction of
    /// the previous close. Short positions invert the instrument's move so a
    /// falling price reads as a gain.
    pub fn day_pl_pct(&self) -> Option<Decimal> {
        let change = self.change_today?;
        Some(
            change
                * if self.is_short() {
                    Decimal::NEGATIVE_ONE
                } else {
                    Decimal::ONE
                },
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Buy,
    Sell,
    #[default]
    #[serde(other)]
    Unknown,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Buy => f.write_str("buy"),
            Self::Sell => f.write_str("sell"),
            Self::Unknown => f.write_str("?"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderType {
    Market,
    Limit,
    Stop,
    StopLimit,
    TrailingStop,
    #[default]
    #[serde(other)]
    Unknown,
}

impl fmt::Display for OrderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Market => f.write_str("market"),
            Self::Limit => f.write_str("limit"),
            Self::Stop => f.write_str("stop"),
            Self::StopLimit => f.write_str("stop_limit"),
            Self::TrailingStop => f.write_str("trailing_stop"),
            Self::Unknown => f.write_str("?"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    New,
    PartiallyFilled,
    Filled,
    DoneForDay,
    Canceled,
    Expired,
    Replaced,
    PendingCancel,
    PendingReplace,
    Accepted,
    PendingNew,
    AcceptedForBidding,
    Stopped,
    Rejected,
    Suspended,
    Calculated,
    #[serde(other)]
    Unknown,
}

impl OrderStatus {
    pub fn is_open(&self) -> bool {
        matches!(
            self,
            Self::New
                | Self::PartiallyFilled
                | Self::Accepted
                | Self::PendingNew
                | Self::AcceptedForBidding
                | Self::Stopped
                | Self::PendingCancel
                | Self::PendingReplace
                | Self::DoneForDay
                | Self::Suspended
        )
    }
}

impl fmt::Display for OrderStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::New => "new",
            Self::PartiallyFilled => "partially_filled",
            Self::Filled => "filled",
            Self::DoneForDay => "done_for_day",
            Self::Canceled => "canceled",
            Self::Expired => "expired",
            Self::Replaced => "replaced",
            Self::PendingCancel => "pending_cancel",
            Self::PendingReplace => "pending_replace",
            Self::Accepted => "accepted",
            Self::PendingNew => "pending_new",
            Self::AcceptedForBidding => "accepted_for_bidding",
            Self::Stopped => "stopped",
            Self::Rejected => "rejected",
            Self::Suspended => "suspended",
            Self::Calculated => "calculated",
            Self::Unknown => "unknown",
        };
        f.write_str(label)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    #[serde(default)]
    pub client_order_id: Option<String>,
    pub symbol: Symbol,
    #[serde(default)]
    pub side: Side,
    #[serde(rename = "type", default)]
    pub order_type: OrderType,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub qty: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub notional: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub filled_qty: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub filled_avg_price: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub limit_price: Option<Decimal>,
    #[serde(default, deserialize_with = "decimal::opt")]
    pub stop_price: Option<Decimal>,
    #[serde(default)]
    pub status: Option<OrderStatus>,
    #[serde(default)]
    pub time_in_force: Option<String>,
    #[serde(default)]
    pub submitted_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub filled_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub canceled_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
}

impl Order {
    pub fn filled_fraction(&self) -> Option<Decimal> {
        let qty = self.qty?;
        if qty.is_zero() {
            return None;
        }
        Some(self.filled_qty.unwrap_or_default() / qty)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatusFilter {
    Open,
    Closed,
    All,
}

impl OrderStatusFilter {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::All => "all",
        }
    }
}

impl std::str::FromStr for OrderStatusFilter {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "open" => Ok(Self::Open),
            "closed" => Ok(Self::Closed),
            "all" => Ok(Self::All),
            _ => Err(format!(
                "unknown order status {raw:?} (use open, closed, all)"
            )),
        }
    }
}

impl fmt::Display for OrderStatusFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_api())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Clock {
    pub timestamp: DateTime<Utc>,
    pub is_open: bool,
    pub next_open: DateTime<Utc>,
    pub next_close: DateTime<Utc>,
}

impl Clock {
    pub fn next_event(&self) -> (&'static str, DateTime<Utc>) {
        if self.is_open {
            ("close", self.next_close)
        } else {
            ("open", self.next_open)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bar {
    #[serde(rename = "t")]
    pub time: DateTime<Utc>,
    #[serde(rename = "o", deserialize_with = "decimal::required")]
    pub open: Decimal,
    #[serde(rename = "h", deserialize_with = "decimal::required")]
    pub high: Decimal,
    #[serde(rename = "l", deserialize_with = "decimal::required")]
    pub low: Decimal,
    #[serde(rename = "c", deserialize_with = "decimal::required")]
    pub close: Decimal,
    #[serde(rename = "v", default, deserialize_with = "decimal::unsigned")]
    pub volume: u64,
    #[serde(rename = "n", default, deserialize_with = "decimal::opt_unsigned")]
    pub trade_count: Option<u64>,
    #[serde(rename = "vw", default, deserialize_with = "decimal::opt")]
    pub vwap: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarsResponse {
    #[serde(default)]
    pub bars: Vec<Bar>,
    #[serde(default)]
    pub symbol: Option<Symbol>,
    #[serde(default)]
    pub next_page_token: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn decimal(raw: &str) -> Decimal {
        Decimal::from_str(raw).unwrap()
    }

    #[test]
    fn parses_account_fixture() {
        let account: Account =
            serde_json::from_str(include_str!("../../../fixtures/account.json")).unwrap();
        assert_eq!(account.equity, Some(decimal("102345.67")));
        assert_eq!(account.last_equity, Some(decimal("101900.00")));
        assert_eq!(account.day_pl(), Some(decimal("445.67")));
        assert_eq!(account.daytrade_count, Some(1));
        assert!(account.day_pl_pct().unwrap() > Decimal::ZERO);
    }

    #[test]
    fn position_day_pct_follows_the_side() {
        let long: Position =
            serde_json::from_str(r#"{"symbol":"AAPL","qty":"10","change_today":"0.02"}"#).unwrap();
        assert_eq!(long.day_pl_pct(), Some(decimal("0.02")));

        let short: Position =
            serde_json::from_str(r#"{"symbol":"AAPL","qty":"-10","change_today":"0.02"}"#).unwrap();
        assert_eq!(short.day_pl_pct(), Some(decimal("-0.02")));

        let missing: Position = serde_json::from_str(r#"{"symbol":"AAPL","qty":"10"}"#).unwrap();
        assert_eq!(missing.day_pl_pct(), None);
    }

    #[test]
    fn parses_position_fixture() {
        let position: Position =
            serde_json::from_str(include_str!("../../../fixtures/position.json")).unwrap();
        assert_eq!(position.symbol.as_str(), "AAPL");
        assert_eq!(position.qty, decimal("10"));
        assert!(!position.is_short());
        assert_eq!(position.unrealized_pl, Some(decimal("110.00")));
    }

    #[test]
    fn parses_order_fixture() {
        let orders: Vec<Order> =
            serde_json::from_str(include_str!("../../../fixtures/orders.json")).unwrap();
        assert_eq!(orders.len(), 1);
        let order = &orders[0];
        assert_eq!(order.side, Side::Buy);
        assert_eq!(order.order_type, OrderType::Limit);
        assert_eq!(order.status, Some(OrderStatus::New));
        assert_eq!(order.limit_price, Some(decimal("410.50")));
    }

    #[test]
    fn parses_bars_fixture() {
        let response: BarsResponse =
            serde_json::from_str(include_str!("../../../fixtures/bars_aapl.json")).unwrap();
        assert_eq!(response.bars.len(), 2);
        assert_eq!(response.bars[0].close, decimal("208.90"));
        assert_eq!(response.bars[1].volume, 401_220);
        assert_eq!(response.symbol.unwrap().as_str(), "AAPL");
    }

    #[test]
    fn parses_fractional_crypto_bar_volume() {
        let response: BarsResponse = serde_json::from_str(
            r#"{"bars":[{"t":"2026-11-29T12:00:00Z","o":64000.1,"h":64100.2,"l":63900.3,"c":64050.4,"v":6.891,"n":39,"vw":64025.55}],"symbol":"BTC/USD"}"#,
        )
        .unwrap();
        assert_eq!(response.bars.len(), 1);
        let bar = &response.bars[0];
        assert_eq!(bar.volume, 6);
        assert_eq!(bar.trade_count, Some(39));
        assert_eq!(bar.close, decimal("64050.4"));
    }

    #[test]
    fn unknown_enums_degrade_to_unknown() {
        assert_eq!(
            serde_json::from_str::<OrderStatus>(r#""quantum""#).unwrap(),
            OrderStatus::Unknown
        );
        assert_eq!(
            serde_json::from_str::<Side>(r#""hold""#).unwrap(),
            Side::Unknown
        );
    }

    #[test]
    fn decimal_accepts_numbers_and_strings() {
        #[derive(serde::Deserialize)]
        struct Wrapper {
            #[serde(deserialize_with = "crate::decimal::opt")]
            value: Option<Decimal>,
        }

        let from_number: Wrapper = serde_json::from_str(r#"{"value": 12.5}"#).unwrap();
        let from_string: Wrapper = serde_json::from_str(r#"{"value": "12.50"}"#).unwrap();
        let from_null: Wrapper = serde_json::from_str(r#"{"value": null}"#).unwrap();

        assert_eq!(from_number.value, Some(decimal("12.5")));
        assert_eq!(from_string.value, Some(decimal("12.50")));
        assert_eq!(from_null.value, None);
    }

    #[test]
    fn timeframe_aliases_parse() {
        assert_eq!(
            "1m".parse::<crate::Timeframe>().unwrap(),
            crate::Timeframe::Min1
        );
        assert_eq!(
            "4h".parse::<crate::Timeframe>().unwrap(),
            crate::Timeframe::Hour4
        );
        assert_eq!(
            "1Day".parse::<crate::Timeframe>().unwrap(),
            crate::Timeframe::Day1
        );
        assert!("2h".parse::<crate::Timeframe>().is_err());
    }
}
