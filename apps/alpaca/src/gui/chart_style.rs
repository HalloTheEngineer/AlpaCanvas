//! Chart drawing preferences persisted in `ui.toml`.

use serde::{Deserialize, Deserializer, Serialize};

/// How candle bodies are painted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CandleStyle {
    #[default]
    Filled,
    Hollow,
    Bars,
}

impl CandleStyle {
    pub const ALL: [Self; 3] = [Self::Filled, Self::Hollow, Self::Bars];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Filled => "Filled",
            Self::Hollow => "Hollow",
            Self::Bars => "OHLC bars",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|style| match style {
            Self::Filled => id == "filled",
            Self::Hollow => id == "hollow",
            Self::Bars => id == "bars",
        })
    }
}

/// Grid line treatment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GridStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl GridStyle {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Dotted];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dashed => "Dashed",
            Self::Dotted => "Dotted",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|style| match style {
            Self::Solid => id == "solid",
            Self::Dashed => id == "dashed",
            Self::Dotted => id == "dotted",
        })
    }

    /// Cairo dash pattern; empty means a solid line.
    pub const fn dash(self) -> &'static [f64] {
        match self {
            Self::Solid => &[],
            Self::Dashed => &[4.0, 4.0],
            Self::Dotted => &[1.0, 3.0],
        }
    }
}

/// Candle style, grid, and volume preferences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartStyle {
    #[serde(deserialize_with = "lenient_candle")]
    pub candle: CandleStyle,
    pub wick_width: u8,
    #[serde(deserialize_with = "lenient_grid")]
    pub grid: GridStyle,
    pub volume: bool,
    /// Percentage applied to the volume tokens' own alpha.
    pub volume_opacity: u8,
    /// Opacity of pre- and post-market candles, in percent.
    pub extended_opacity: u8,
}

impl Default for ChartStyle {
    fn default() -> Self {
        Self {
            candle: CandleStyle::Filled,
            wick_width: 1,
            grid: GridStyle::Solid,
            volume: true,
            volume_opacity: 100,
            extended_opacity: 45,
        }
    }
}

/// Unknown style names fall back to the default instead of rejecting the
/// whole `ui.toml`, which also holds every other preference.
fn lenient_candle<'de, D>(deserializer: D) -> Result<CandleStyle, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Ok(CandleStyle::from_id(&raw).unwrap_or_default())
}

fn lenient_grid<'de, D>(deserializer: D) -> Result<GridStyle, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Ok(GridStyle::from_id(&raw).unwrap_or_default())
}

impl ChartStyle {
    pub const WICK_WIDTHS: [u8; 3] = [1, 2, 3];
    pub const OPACITIES: [u8; 4] = [100, 75, 50, 25];
    pub const EXTENDED_OPACITIES: [u8; 4] = [55, 45, 30, 15];

    /// Keep persisted values inside the ranges the settings UI offers.
    pub fn sanitized(mut self) -> Self {
        if !Self::WICK_WIDTHS.contains(&self.wick_width) {
            self.wick_width = 1;
        }
        if !Self::OPACITIES.contains(&self.volume_opacity) {
            self.volume_opacity = 100;
        }
        if !Self::EXTENDED_OPACITIES.contains(&self.extended_opacity) {
            self.extended_opacity = 45;
        }
        self
    }

    pub fn extended_alpha(self) -> f64 {
        f64::from(self.extended_opacity) / 100.0
    }

    /// Volume opacity combines the theme token's alpha with the preference.
    pub fn volume_alpha(self, token_alpha: f64, extended: bool) -> f64 {
        let base = token_alpha * f64::from(self.volume_opacity) / 100.0;
        if extended {
            base * 0.55
        } else {
            base
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_previous_chart() {
        let style = ChartStyle::default();
        assert_eq!(style.candle, CandleStyle::Filled);
        assert_eq!(style.grid, GridStyle::Solid);
        assert!(style.volume);
        assert!((style.volume_alpha(0.55, false) - 0.55).abs() < 1e-9);
        assert!((style.volume_alpha(0.55, true) - 0.3025).abs() < 1e-9);
        assert!((style.extended_alpha() - 0.45).abs() < 1e-9);
    }

    #[test]
    fn unknown_values_fall_back_to_defaults() {
        let raw = "candle = \"candles\"\nwick_width = 9\ngrid = \"solid\"\nvolume_opacity = 37\nextended_opacity = 1";
        let style: ChartStyle = toml::from_str(raw).expect("parse");
        let style = style.sanitized();
        assert_eq!(style.candle, CandleStyle::Filled);
        assert_eq!(style.wick_width, 1);
        assert_eq!(style.volume_opacity, 100);
        assert_eq!(style.extended_opacity, 45);
    }

    #[test]
    fn every_style_round_trips_through_toml() {
        let style = ChartStyle {
            candle: CandleStyle::Bars,
            wick_width: 3,
            grid: GridStyle::Dotted,
            volume: false,
            volume_opacity: 50,
            extended_opacity: 30,
        };
        let raw = toml::to_string(&style).expect("encode");
        let parsed: ChartStyle = toml::from_str(&raw).expect("decode");
        assert_eq!(parsed, style);
    }

    #[test]
    fn grid_styles_carry_their_dash_pattern() {
        assert!(GridStyle::Solid.dash().is_empty());
        assert_eq!(GridStyle::Dashed.dash(), [4.0, 4.0]);
        assert_eq!(GridStyle::Dotted.dash(), [1.0, 3.0]);
    }
}
