//! Display preferences: bundled fonts, logo providers, and watch columns.

use serde::{Deserialize, Serialize};

/// Built-in interface font presets. Numeric fonts are selected separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontPreset {
    System,
    #[default]
    Inter,
    #[serde(rename = "jetbrainsmono", alias = "jetbrains")]
    JetBrainsMono,
}

impl FontPreset {
    pub const ALL: [Self; 3] = [Self::Inter, Self::System, Self::JetBrainsMono];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Inter => "inter",
            Self::JetBrainsMono => "jetbrainsmono",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Inter => "Inter",
            Self::JetBrainsMono => "JetBrains Mono",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" | "default" => Some(Self::System),
            "inter" => Some(Self::Inter),
            "jetbrainsmono" | "jetbrains" | "jetbrains mono" => Some(Self::JetBrainsMono),
            _ => None,
        }
    }

    /// Interface family. `None` keeps the system stack from the stylesheet.
    pub const fn ui_family(self) -> Option<&'static str> {
        match self {
            Self::System => None,
            Self::Inter => Some("Inter"),
            Self::JetBrainsMono => Some("JetBrains Mono"),
        }
    }
}

/// Family used for prices, percentages, tables, and chart labels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumericFont {
    #[default]
    #[serde(rename = "jetbrainsmono", alias = "jetbrains")]
    JetBrainsMono,
    #[serde(rename = "match", alias = "interface")]
    MatchInterface,
    #[serde(rename = "systemmono", alias = "system-mono")]
    SystemMono,
}

impl NumericFont {
    pub const ALL: [Self; 3] = [Self::MatchInterface, Self::JetBrainsMono, Self::SystemMono];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MatchInterface => "match",
            Self::JetBrainsMono => "jetbrainsmono",
            Self::SystemMono => "systemmono",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MatchInterface => "Match interface",
            Self::JetBrainsMono => "JetBrains Mono",
            Self::SystemMono => "System mono",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "match" | "match interface" | "interface" => Some(Self::MatchInterface),
            "jetbrainsmono" | "jetbrains" | "jetbrains mono" => Some(Self::JetBrainsMono),
            "systemmono" | "system mono" | "system-mono" | "mono" | "system" => {
                Some(Self::SystemMono)
            }
            _ => None,
        }
    }
}

/// Where ticker logos come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogoProvider {
    #[default]
    Elbstream,
    TradingView,
}

impl LogoProvider {
    pub const ALL: [Self; 2] = [Self::Elbstream, Self::TradingView];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Elbstream => "elbstream",
            Self::TradingView => "tradingview",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Elbstream => "Elbstream",
            Self::TradingView => "TradingView",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "elbstream" => Some(Self::Elbstream),
            "tradingview" | "trading-view" | "tv" => Some(Self::TradingView),
            _ => None,
        }
    }
}

/// Resizable watchlist column widths, in pixels. The symbol width doubles as
/// the position of the numeric block: the pane's spare width sits to the right
/// of the Ext column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchColumns {
    #[serde(default = "default_symbol_width")]
    pub symbol: i32,
    pub last: i32,
    pub chg: i32,
    pub ext: i32,
}

fn default_symbol_width() -> i32 {
    64
}

impl Default for WatchColumns {
    fn default() -> Self {
        Self {
            symbol: default_symbol_width(),
            last: 58,
            chg: 46,
            ext: 46,
        }
    }
}

impl WatchColumns {
    /// Minimum for Chg% and Ext.
    pub const MIN: i32 = 42;
    /// Minimum for Last, wide enough to show a four-digit price with two
    /// decimals in the price font. The watchlist pane cannot shrink past the
    /// sum of the column minimums, so this also keeps the price readable at the
    /// pane's narrowest size.
    pub const LAST_MIN: i32 = 56;
    pub const MAX: i32 = 160;
    pub const SYMBOL_MIN: i32 = 56;
    pub const SYMBOL_MAX: i32 = 240;

    pub fn sanitized(self) -> Self {
        let clamp = |value: i32| value.clamp(Self::MIN, Self::MAX);
        Self {
            symbol: self.symbol.clamp(Self::SYMBOL_MIN, Self::SYMBOL_MAX),
            last: self.last.clamp(Self::LAST_MIN, Self::MAX),
            chg: clamp(self.chg),
            ext: clamp(self.ext),
        }
    }
}
