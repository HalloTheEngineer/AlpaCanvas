//! Fundamentals joined onto locally computed screener rows.
//!
//! The local screener derives price, volume, and indicators from Alpaca bars.
//! Fundamentals such as market cap and P/E are not in those bars, so an
//! optional secondary source can fill them. Only the fields listed here are
//! ever replaced; anything derived from bars stays authoritative.

use serde::{Deserialize, Serialize};

/// Fundamentals for one symbol, keyed by the plain symbol in the map.
/// Every field is optional because sources return partial coverage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fundamentals {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub market_cap: Option<f64>,
    #[serde(default)]
    pub pe: Option<f64>,
    /// Percent: 1.5 means 1.5%.
    #[serde(default)]
    pub dividend_yield: Option<f64>,
    #[serde(default)]
    pub sector: Option<String>,
}

impl Fundamentals {
    /// Drop non-finite numbers and blank text so a bad payload cannot leak
    /// placeholders into a result row.
    pub fn clean(mut self) -> Self {
        self.market_cap = finite(self.market_cap);
        self.pe = finite(self.pe);
        self.dividend_yield = finite(self.dividend_yield);
        self.name = non_blank(self.name);
        self.sector = non_blank(self.sector);
        self
    }

    /// Whether every field is empty.
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.market_cap.is_none()
            && self.pe.is_none()
            && self.dividend_yield.is_none()
            && self.sector.is_none()
    }
}

/// A symbol-keyed lookup of fundamentals.
pub type FundamentalsMap = std::collections::HashMap<String, Fundamentals>;

fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}

fn non_blank(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_drops_bad_values_and_blank_text() {
        let cleaned = Fundamentals {
            name: Some("   ".to_string()),
            market_cap: Some(f64::INFINITY),
            pe: Some(21.5),
            dividend_yield: Some(f64::NAN),
            sector: Some(" Finance ".to_string()),
        }
        .clean();
        assert_eq!(cleaned.name, None);
        assert_eq!(cleaned.market_cap, None);
        assert_eq!(cleaned.pe, Some(21.5));
        assert_eq!(cleaned.dividend_yield, None);
        assert_eq!(cleaned.sector.as_deref(), Some("Finance"));
        assert!(!cleaned.is_empty());
    }

    #[test]
    fn empty_fundamentals_report_empty() {
        assert!(Fundamentals::default().is_empty());
        assert!(Fundamentals {
            name: Some(String::new()),
            ..Fundamentals::default()
        }
        .clean()
        .is_empty());
    }
}
