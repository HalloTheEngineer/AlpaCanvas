//! Positions/orders table tab state.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TableTab {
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
