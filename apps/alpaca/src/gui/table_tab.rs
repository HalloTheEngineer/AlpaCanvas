//! Positions/orders table tab state.

use alpa_domain::Timeframe;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TableTab {
    #[default]
    Positions,
    Orders,
}

pub(crate) const fn short_timeframe(timeframe: Timeframe) -> &'static str {
    match timeframe {
        Timeframe::Min1 => "1m",
        Timeframe::Min5 => "5m",
        Timeframe::Min15 => "15m",
        Timeframe::Hour1 => "1h",
        Timeframe::Day1 => "1D",
        _ => "1D",
    }
}

impl TableTab {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Positions => "positions",
            Self::Orders => "orders",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "positions" => Some(Self::Positions),
            "orders" => Some(Self::Orders),
            _ => None,
        }
    }

    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::Positions => "POSITIONS",
            Self::Orders => "ORDERS",
        }
    }

    pub(crate) const fn page(self) -> &'static str {
        match self {
            Self::Positions => "positions",
            Self::Orders => "orders",
        }
    }
}
