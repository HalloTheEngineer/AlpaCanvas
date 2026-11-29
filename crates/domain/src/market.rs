//! Market-data enums: timeframe, feed, and price adjustment.

use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Timeframe {
    #[serde(rename = "1Min")]
    Min1,
    #[serde(rename = "5Min")]
    Min5,
    #[serde(rename = "15Min")]
    Min15,
    #[serde(rename = "30Min")]
    Min30,
    #[serde(rename = "1Hour")]
    Hour1,
    #[serde(rename = "4Hour")]
    Hour4,
    #[serde(rename = "1Day")]
    Day1,
    #[serde(rename = "1Week")]
    Week1,
    #[serde(rename = "1Month")]
    Month1,
}

impl Timeframe {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::Min1 => "1Min",
            Self::Min5 => "5Min",
            Self::Min15 => "15Min",
            Self::Min30 => "30Min",
            Self::Hour1 => "1Hour",
            Self::Hour4 => "4Hour",
            Self::Day1 => "1Day",
            Self::Week1 => "1Week",
            Self::Month1 => "1Month",
        }
    }

    /// Approximate width in seconds, used for live bar aggregation later.
    pub const fn seconds(self) -> Option<i64> {
        match self {
            Self::Min1 => Some(60),
            Self::Min5 => Some(300),
            Self::Min15 => Some(900),
            Self::Min30 => Some(1_800),
            Self::Hour1 => Some(3_600),
            Self::Hour4 => Some(14_400),
            Self::Day1 => Some(86_400),
            Self::Week1 => Some(604_800),
            Self::Month1 => None,
        }
    }

    pub fn all() -> &'static [Timeframe] {
        &[
            Self::Min1,
            Self::Min5,
            Self::Min15,
            Self::Min30,
            Self::Hour1,
            Self::Hour4,
            Self::Day1,
            Self::Week1,
            Self::Month1,
        ]
    }
}

impl FromStr for Timeframe {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let key: String = raw
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        let tf = match key.as_str() {
            "1min" | "1m" | "min" | "minute" => Self::Min1,
            "5min" | "5m" => Self::Min5,
            "15min" | "15m" => Self::Min15,
            "30min" | "30m" => Self::Min30,
            "1hour" | "1h" | "hour" => Self::Hour1,
            "4hour" | "4h" => Self::Hour4,
            "1day" | "1d" | "day" => Self::Day1,
            "1week" | "1w" | "week" => Self::Week1,
            "1month" | "1mo" | "month" => Self::Month1,
            _ => {
                return Err(format!(
                    "unknown timeframe {raw:?} (use 1Min, 5Min, 1Hour, 1Day, ...)"
                ))
            }
        };
        Ok(tf)
    }
}

impl fmt::Display for Timeframe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_api())
    }
}

/// Which Alpaca market an instrument belongs to.
///
/// Crypto pairs use the slash form Alpaca expects (for example `BTC/USD`).
/// Everything else is treated as a US equity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Market {
    Equity,
    Crypto,
}

impl Market {
    pub fn from_symbol(symbol: &str) -> Self {
        if symbol.contains('/') {
            Self::Crypto
        } else {
            Self::Equity
        }
    }

    pub const fn is_crypto(self) -> bool {
        matches!(self, Self::Crypto)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equity => "equity",
            Self::Crypto => "crypto",
        }
    }
}

impl fmt::Display for Market {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Feed {
    #[default]
    Iex,
    Sip,
    DelayedSip,
    Otc,
    Boats,
    Overnight,
}

impl Feed {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::Iex => "iex",
            Self::Sip => "sip",
            Self::DelayedSip => "delayed_sip",
            Self::Otc => "otc",
            Self::Boats => "boats",
            Self::Overnight => "overnight",
        }
    }
}

impl FromStr for Feed {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "iex" => Ok(Self::Iex),
            "sip" => Ok(Self::Sip),
            "delayed_sip" | "delayed-sip" | "delayed" => Ok(Self::DelayedSip),
            "otc" => Ok(Self::Otc),
            "boats" => Ok(Self::Boats),
            "overnight" => Ok(Self::Overnight),
            _ => Err(format!(
                "unknown feed {raw:?} (use iex, sip, delayed_sip, otc, boats)"
            )),
        }
    }
}

impl fmt::Display for Feed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_api())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Adjustment {
    Raw,
    Split,
    #[default]
    All,
}

impl Adjustment {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Split => "split",
            Self::All => "all",
        }
    }
}

impl FromStr for Adjustment {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "raw" => Ok(Self::Raw),
            "split" => Ok(Self::Split),
            "all" => Ok(Self::All),
            _ => Err(format!("unknown adjustment {raw:?} (use raw, split, all)")),
        }
    }
}

impl fmt::Display for Adjustment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_api())
    }
}
