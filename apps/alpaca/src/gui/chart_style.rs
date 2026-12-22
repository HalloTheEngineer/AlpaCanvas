//! Chart drawing preferences persisted in `ui.toml`.

use serde::{Deserialize, Deserializer, Serialize};

/// Price-series presentation; the persisted field remains `candle` for compatibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CandleStyle {
    #[default]
    Filled,
    Hollow,
    Bars,
    HeikinAshi,
    Line,
    Area,
}

impl CandleStyle {
    pub const ALL: [Self; 6] = [
        Self::Filled,
        Self::Hollow,
        Self::Bars,
        Self::HeikinAshi,
        Self::Line,
        Self::Area,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Filled => "Filled candles",
            Self::Hollow => "Hollow candles",
            Self::Bars => "OHLC bars",
            Self::HeikinAshi => "Heikin Ashi",
            Self::Line => "Line",
            Self::Area => "Area",
        }
    }

    pub const fn is_close_series(self) -> bool {
        matches!(self, Self::Line | Self::Area)
    }

    pub const fn as_id(self) -> &'static str {
        match self {
            Self::Filled => "filled",
            Self::Hollow => "hollow",
            Self::Bars => "bars",
            Self::HeikinAshi => "heikin-ashi",
            Self::Line => "line",
            Self::Area => "area",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|style| style.as_id() == id)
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

/// Fixed or viewport-following volume-at-price range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VolumeProfileRangeMode {
    #[default]
    Visible,
    Fixed,
}

impl VolumeProfileRangeMode {
    pub const ALL: [Self; 2] = [Self::Visible, Self::Fixed];

    pub const fn as_id(self) -> &'static str {
        match self {
            Self::Visible => "visible",
            Self::Fixed => "fixed",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Visible => "Visible Range",
            Self::Fixed => "Fixed Range",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|mode| match mode {
            Self::Visible => id == "visible",
            Self::Fixed => id == "fixed",
        })
    }
}

/// Volume Profile preferences nested in the existing chart-style settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeProfileStyle {
    pub enabled: bool,
    #[serde(deserialize_with = "lenient_volume_profile_range")]
    pub range: VolumeProfileRangeMode,
    pub rows: u8,
    pub value_area: u8,
    pub split: bool,
    pub opacity: u8,
    /// Maximum histogram width as a percentage of the price plot.
    pub width: u8,
}

impl Default for VolumeProfileStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            range: VolumeProfileRangeMode::Visible,
            rows: 40,
            value_area: 70,
            split: true,
            opacity: 75,
            width: 20,
        }
    }
}

impl VolumeProfileStyle {
    pub const ROWS: [u8; 6] = [12, 24, 40, 60, 80, 120];
    pub const VALUE_AREAS: [u8; 6] = [50, 68, 70, 80, 90, 95];
    pub const WIDTHS: [u8; 4] = [15, 20, 25, 30];

    pub fn sanitized(mut self) -> Self {
        if !Self::ROWS.contains(&self.rows) {
            self.rows = 40;
        }
        if !Self::VALUE_AREAS.contains(&self.value_area) {
            self.value_area = 70;
        }
        if !ChartStyle::OPACITIES.contains(&self.opacity) {
            self.opacity = 75;
        }
        if !Self::WIDTHS.contains(&self.width) {
            self.width = 20;
        }
        self
    }
}

fn lenient_volume_profile_range<'de, D>(deserializer: D) -> Result<VolumeProfileRangeMode, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = String::deserialize(deserializer)?;
    Ok(VolumeProfileRangeMode::from_id(&raw).unwrap_or_default())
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
    #[serde(default)]
    pub volume_profile: VolumeProfileStyle,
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
            volume_profile: VolumeProfileStyle::default(),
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
        self.volume_profile = self.volume_profile.sanitized();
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
        assert!(!style.volume_profile.enabled);
        assert_eq!(style.volume_profile.rows, 40);
        assert_eq!(style.volume_profile.value_area, 70);
        assert!(style.volume_profile.split);
    }

    #[test]
    fn unknown_values_fall_back_to_defaults() {
        let raw = "candle = \"candles\"\nwick_width = 9\ngrid = \"solid\"\nvolume_opacity = 37\nextended_opacity = 1\n[volume_profile]\nrange = \"unknown\"\nrows = 9\nvalue_area = 0\nopacity = 1\nwidth = 99";
        let style: ChartStyle = toml::from_str(raw).expect("parse");
        let style = style.sanitized();
        assert_eq!(style.candle, CandleStyle::Filled);
        assert_eq!(style.wick_width, 1);
        assert_eq!(style.volume_opacity, 100);
        assert_eq!(style.extended_opacity, 45);
        assert_eq!(style.volume_profile.range, VolumeProfileRangeMode::Visible);
        assert_eq!(style.volume_profile.rows, 40);
        assert_eq!(style.volume_profile.value_area, 70);
        assert_eq!(style.volume_profile.opacity, 75);
        assert_eq!(style.volume_profile.width, 20);
    }

    #[test]
    fn every_style_round_trips_through_toml() {
        let base = ChartStyle {
            candle: CandleStyle::Bars,
            wick_width: 3,
            grid: GridStyle::Dotted,
            volume: false,
            volume_opacity: 50,
            extended_opacity: 30,
            volume_profile: VolumeProfileStyle {
                enabled: true,
                range: VolumeProfileRangeMode::Fixed,
                rows: 60,
                value_area: 80,
                split: false,
                opacity: 50,
                width: 25,
            },
        };
        for candle in CandleStyle::ALL {
            let style = ChartStyle { candle, ..base };
            let raw = toml::to_string(&style).expect("encode");
            let parsed: ChartStyle = toml::from_str(&raw).expect("decode");
            assert_eq!(parsed, style);
        }
    }

    #[test]
    fn grid_styles_carry_their_dash_pattern() {
        assert!(GridStyle::Solid.dash().is_empty());
        assert_eq!(GridStyle::Dashed.dash(), [4.0, 4.0]);
        assert_eq!(GridStyle::Dotted.dash(), [1.0, 3.0]);
    }
}
