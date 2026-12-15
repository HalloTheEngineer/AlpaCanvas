//! Display preferences: bundled fonts, logo providers, and watch columns.

use serde::{Deserialize, Serialize};

/// Built-in font presets. Inter pairs with JetBrains Mono for numbers.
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

    /// Family used for prices, tables, and chart labels.
    pub const fn numeric_family(self) -> &'static str {
        match self {
            Self::System => "DejaVu Sans Mono",
            Self::Inter | Self::JetBrainsMono => "JetBrains Mono",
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

/// Resizable watchlist numeric column widths, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchColumns {
    pub last: i32,
    pub chg: i32,
    pub ext: i32,
}

impl Default for WatchColumns {
    fn default() -> Self {
        Self {
            last: 58,
            chg: 46,
            ext: 46,
        }
    }
}

impl WatchColumns {
    pub const MIN: i32 = 42;
    pub const MAX: i32 = 160;

    pub fn sanitized(self) -> Self {
        let clamp = |value: i32| value.clamp(Self::MIN, Self::MAX);
        Self {
            last: clamp(self.last),
            chg: clamp(self.chg),
            ext: clamp(self.ext),
        }
    }
}
