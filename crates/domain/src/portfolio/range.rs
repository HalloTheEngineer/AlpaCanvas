//! Portfolio range presets and intraday reporting modes.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

pub const EXTERNAL_CASHFLOW_TYPES: [&str; 3] = ["JNLC", "CSD", "CSW"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PortfolioRange {
    #[serde(rename = "1D")]
    Day,
    #[serde(rename = "1W")]
    Week,
    #[default]
    #[serde(rename = "1M")]
    Month,
    #[serde(rename = "3M")]
    Quarter,
    #[serde(rename = "1Y")]
    Year,
    #[serde(rename = "all")]
    All,
}

impl PortfolioRange {
    pub const fn all() -> &'static [PortfolioRange] {
        &[
            Self::Day,
            Self::Week,
            Self::Month,
            Self::Quarter,
            Self::Year,
            Self::All,
        ]
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "ALL",
            _ => self.as_str(),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::Week => "1W",
            Self::Month => "1M",
            Self::Quarter => "3M",
            Self::Year => "1Y",
            Self::All => "all",
        }
    }

    /// Value for the API period query parameter.
    pub const fn period(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::Week => "1W",
            Self::Month => "1M",
            Self::Quarter => "3M",
            Self::Year => "1A",
            Self::All => "all",
        }
    }

    /// Preferred API resolution for this range.
    pub const fn timeframe(self) -> &'static str {
        match self {
            Self::Day => "1Min",
            Self::Week => "5Min",
            Self::Month => "1H",
            Self::Quarter | Self::Year | Self::All => "1D",
        }
    }

    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Day),
            1 => Some(Self::Week),
            2 => Some(Self::Month),
            3 => Some(Self::Quarter),
            4 => Some(Self::Year),
            5 => Some(Self::All),
            _ => None,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Day => 0,
            Self::Week => 1,
            Self::Month => 2,
            Self::Quarter => 3,
            Self::Year => 4,
            Self::All => 5,
        }
    }
}

impl fmt::Display for PortfolioRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PortfolioRange {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let key: String = raw
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .collect::<String>()
            .to_ascii_lowercase();
        match key.as_str() {
            "1d" | "day" => Ok(Self::Day),
            "1w" | "week" => Ok(Self::Week),
            "1m" | "month" => Ok(Self::Month),
            "3m" | "quarter" | "3months" => Ok(Self::Quarter),
            "1y" | "1a" | "year" => Ok(Self::Year),
            "all" => Ok(Self::All),
            _ => Err(format!(
                "unknown portfolio range {raw:?} (use 1D, 1W, 1M, 3M, 1Y, or all)"
            )),
        }
    }
}

/// A preset range or an explicit start/end date pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EquityRange {
    Preset { range: PortfolioRange },
    Custom { start: NaiveDate, end: NaiveDate },
}

impl Default for EquityRange {
    fn default() -> Self {
        Self::Preset {
            range: PortfolioRange::Month,
        }
    }
}

impl EquityRange {
    pub const fn preset(range: PortfolioRange) -> Self {
        Self::Preset { range }
    }

    pub const fn is_custom(self) -> bool {
        matches!(self, Self::Custom { .. })
    }

    pub const fn preset_range(self) -> Option<PortfolioRange> {
        match self {
            Self::Preset { range } => Some(range),
            Self::Custom { .. } => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preset { range } => range.as_str(),
            Self::Custom { .. } => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Preset { range } => range.label(),
            Self::Custom { .. } => "CUSTOM",
        }
    }

    pub fn description(self) -> String {
        match self {
            Self::Preset { range } => range.label().to_string(),
            Self::Custom { start, end } => {
                format!("{} – {}", start.format("%b %-d"), end.format("%b %-d"))
            }
        }
    }

    pub fn timeframe(self) -> &'static str {
        match self {
            Self::Preset { range } => range.timeframe(),
            Self::Custom { start, end } => {
                let days = (end - start).num_days() + 1;
                if days <= 2 {
                    "1Min"
                } else if days <= 7 {
                    "5Min"
                } else if days <= 30 {
                    "1H"
                } else {
                    "1D"
                }
            }
        }
    }

    pub fn cache_key(self) -> String {
        match self {
            Self::Preset { range } => range.as_str().to_string(),
            Self::Custom { start, end } => {
                format!("custom-{}-{}", start.format("%Y%m%d"), end.format("%Y%m%d"))
            }
        }
    }

    pub fn start(self) -> Option<NaiveDate> {
        match self {
            Self::Preset { .. } => None,
            Self::Custom { start, .. } => Some(start),
        }
    }

    pub fn end(self) -> Option<NaiveDate> {
        match self {
            Self::Preset { .. } => None,
            Self::Custom { end, .. } => Some(end),
        }
    }

    pub fn is_valid(self) -> bool {
        match self {
            Self::Preset { .. } => true,
            Self::Custom { start, end } => start <= end,
        }
    }
}

impl fmt::Display for EquityRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.description())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IntradayReporting {
    #[default]
    MarketHours,
    ExtendedHours,
}

impl IntradayReporting {
    pub const fn as_api(self) -> &'static str {
        match self {
            Self::MarketHours => "market_hours",
            Self::ExtendedHours => "extended_hours",
        }
    }
}
