//! Indicator selection, parameters, and persisted configuration.

use crate::ScriptInputValue;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Where an indicator is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// Drawn on the price pane.
    Overlay,
    /// Drawn in its own pane below the price chart.
    Separate,
}

/// The supported indicator families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorKind {
    Sma,
    Ema,
    Wma,
    Vwap,
    Rsi,
    Macd,
    Bollinger,
    Atr,
    VolumeMa,
    Supertrend,
    Ichimoku,
    Wvf,
    Ultimate,
    Script,
}

impl IndicatorKind {
    pub const ALL: [Self; 14] = [
        Self::Sma,
        Self::Ema,
        Self::Wma,
        Self::Vwap,
        Self::Rsi,
        Self::Macd,
        Self::Bollinger,
        Self::Atr,
        Self::VolumeMa,
        Self::Supertrend,
        Self::Ichimoku,
        Self::Wvf,
        Self::Ultimate,
        Self::Script,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Sma => "sma",
            Self::Ema => "ema",
            Self::Wma => "wma",
            Self::Vwap => "vwap",
            Self::Rsi => "rsi",
            Self::Macd => "macd",
            Self::Bollinger => "bollinger",
            Self::Atr => "atr",
            Self::VolumeMa => "volume-ma",
            Self::Supertrend => "supertrend",
            Self::Ichimoku => "ichimoku",
            Self::Wvf => "wvf",
            Self::Ultimate => "ultimate",
            Self::Script => "script",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Sma => "SMA",
            Self::Ema => "EMA",
            Self::Wma => "WMA",
            Self::Vwap => "VWAP",
            Self::Rsi => "RSI",
            Self::Macd => "MACD",
            Self::Bollinger => "Bollinger Bands",
            Self::Atr => "ATR",
            Self::VolumeMa => "Volume MA",
            Self::Supertrend => "Supertrend",
            Self::Ichimoku => "Ichimoku",
            Self::Wvf => "WVF",
            Self::Ultimate => "Ultimate",
            Self::Script => "Script",
        }
    }

    /// Line labels in output order, used by the per-plot style editor.
    ///
    /// Native indicators emit their lines in this order. Scripts choose their
    /// own plots and colors at run time, so they expose no fixed list.
    pub const fn plots(self) -> &'static [&'static str] {
        match self {
            Self::Sma
            | Self::Ema
            | Self::Wma
            | Self::Vwap
            | Self::Rsi
            | Self::Atr
            | Self::VolumeMa => &["Line"],
            Self::Macd => &["MACD", "Signal", "Histogram"],
            Self::Bollinger => &["Upper", "Middle", "Lower"],
            Self::Wvf => &["WVF"],
            Self::Supertrend => &["Upper band", "Lower band"],
            Self::Ichimoku => &["Tenkan", "Kijun", "Span A", "Span B", "Chikou"],
            Self::Ultimate => &[
                "Supertrend up",
                "Supertrend down",
                "Tenkan",
                "Kijun",
                "Span A",
                "Span B",
                "Chikou",
                "Bias",
            ],
            Self::Script => &[],
        }
    }

    pub const fn pane(self) -> Pane {
        match self {
            Self::Sma
            | Self::Ema
            | Self::Wma
            | Self::Vwap
            | Self::Bollinger
            | Self::Supertrend
            | Self::Ichimoku
            | Self::Ultimate
            | Self::Script => Pane::Overlay,
            Self::Rsi | Self::Macd | Self::Atr | Self::VolumeMa | Self::Wvf => Pane::Separate,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.id() == id)
    }

    /// A fresh configuration with the family defaults.
    pub fn default_config(self) -> IndicatorConfig {
        let params = match self {
            Self::Sma => IndicatorParams::Sma { period: 20 },
            Self::Ema => IndicatorParams::Ema { period: 21 },
            Self::Wma => IndicatorParams::Wma { period: 20 },
            Self::Vwap => IndicatorParams::Vwap,
            Self::Rsi => IndicatorParams::Rsi { period: 14 },
            Self::Macd => IndicatorParams::Macd {
                fast: 12,
                slow: 26,
                signal: 9,
            },
            Self::Bollinger => IndicatorParams::Bollinger {
                period: 20,
                deviations: 2.0,
            },
            Self::Atr => IndicatorParams::Atr { period: 14 },
            Self::VolumeMa => IndicatorParams::VolumeMa { period: 20 },
            Self::Supertrend => IndicatorParams::Supertrend {
                period: 14,
                multiplier: 3.5,
            },
            Self::Ichimoku => IndicatorParams::Ichimoku,
            Self::Wvf => IndicatorParams::Wvf,
            Self::Ultimate => IndicatorParams::Ultimate { strict: false },
            Self::Script => IndicatorParams::Script {
                source: SCRIPT_EXAMPLE.to_string(),
                overlay: true,
                inputs: BTreeMap::new(),
            },
        };
        IndicatorConfig {
            id: String::new(),
            params,
            label: None,
            color: None,
            width: 1.5,
            visible: true,
            plots: Vec::new(),
        }
    }
}

/// Typed inputs for one indicator. The TOML shape is flat:
/// `kind = "ema"` next to `period = 21`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum IndicatorParams {
    Sma {
        period: usize,
    },
    Ema {
        period: usize,
    },
    Wma {
        period: usize,
    },
    Vwap,
    Rsi {
        period: usize,
    },
    Macd {
        fast: usize,
        slow: usize,
        signal: usize,
    },
    Bollinger {
        period: usize,
        deviations: f64,
    },
    Atr {
        period: usize,
    },
    VolumeMa {
        period: usize,
    },
    Supertrend {
        period: usize,
        multiplier: f64,
    },
    Ichimoku,
    Wvf,
    Ultimate {
        #[serde(default)]
        strict: bool,
    },
    Script {
        source: String,
        #[serde(default = "default_overlay")]
        overlay: bool,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        inputs: BTreeMap<String, ScriptInputValue>,
    },
}

impl IndicatorParams {
    /// Replace the period for the families that expose one.
    pub fn with_period(self, period: usize) -> Option<Self> {
        match self {
            Self::Sma { .. } => Some(Self::Sma { period }),
            Self::Ema { .. } => Some(Self::Ema { period }),
            Self::Wma { .. } => Some(Self::Wma { period }),
            Self::Rsi { .. } => Some(Self::Rsi { period }),
            Self::Atr { .. } => Some(Self::Atr { period }),
            Self::VolumeMa { .. } => Some(Self::VolumeMa { period }),
            Self::Bollinger { deviations, .. } => Some(Self::Bollinger { period, deviations }),
            Self::Supertrend { multiplier, .. } => Some(Self::Supertrend { period, multiplier }),
            _ => None,
        }
    }

    /// Bars needed before the first displayed value is meaningful.
    pub fn warmup_bars(&self) -> usize {
        match self {
            Self::Sma { period }
            | Self::Ema { period }
            | Self::Wma { period }
            | Self::Rsi { period }
            | Self::Bollinger { period, .. }
            | Self::Atr { period }
            | Self::VolumeMa { period } => *period,
            Self::Macd { slow, signal, .. } => slow.saturating_add(*signal),
            Self::Supertrend { period, .. } => period.saturating_add(1),
            Self::Ichimoku => 52 + 26,
            Self::Wvf => 22,
            Self::Ultimate { .. } => 28,
            Self::Vwap => 0,
            // Scripts can reference arbitrary history; bound the warmup request.
            Self::Script { .. } => 500,
        }
    }

    pub fn kind(&self) -> IndicatorKind {
        match self {
            Self::Sma { .. } => IndicatorKind::Sma,
            Self::Ema { .. } => IndicatorKind::Ema,
            Self::Wma { .. } => IndicatorKind::Wma,
            Self::Vwap => IndicatorKind::Vwap,
            Self::Rsi { .. } => IndicatorKind::Rsi,
            Self::Macd { .. } => IndicatorKind::Macd,
            Self::Bollinger { .. } => IndicatorKind::Bollinger,
            Self::Atr { .. } => IndicatorKind::Atr,
            Self::VolumeMa { .. } => IndicatorKind::VolumeMa,
            Self::Supertrend { .. } => IndicatorKind::Supertrend,
            Self::Ichimoku => IndicatorKind::Ichimoku,
            Self::Wvf => IndicatorKind::Wvf,
            Self::Ultimate { .. } => IndicatorKind::Ultimate,
            Self::Script { .. } => IndicatorKind::Script,
        }
    }

    pub fn pane(&self) -> Pane {
        match self {
            Self::Script { overlay, .. } => {
                if *overlay {
                    Pane::Overlay
                } else {
                    Pane::Separate
                }
            }
            _ => self.kind().pane(),
        }
    }

    /// Short default name, including the period inputs.
    pub fn default_label(&self) -> String {
        match self {
            Self::Sma { period } => format!("SMA {period}"),
            Self::Ema { period } => format!("EMA {period}"),
            Self::Wma { period } => format!("WMA {period}"),
            Self::Vwap => "VWAP".to_string(),
            Self::Rsi { period } => format!("RSI {period}"),
            Self::Macd { fast, slow, signal } => format!("MACD {fast} {slow} {signal}"),
            Self::Bollinger { period, deviations } => {
                format!("BB {period} {}", trim_float(*deviations))
            }
            Self::Atr { period } => format!("ATR {period}"),
            Self::VolumeMa { period } => format!("Volume MA {period}"),
            Self::Supertrend { period, multiplier } => {
                format!("Supertrend {period} {}", trim_float(*multiplier))
            }
            Self::Ichimoku => "Ichimoku".to_string(),
            Self::Wvf => "WVF".to_string(),
            Self::Ultimate { strict } => {
                if *strict {
                    "Ultimate strict".to_string()
                } else {
                    "Ultimate".to_string()
                }
            }
            Self::Script { .. } => "Script".to_string(),
        }
    }

    pub fn slug(&self) -> String {
        self.default_label().to_lowercase().replace([' ', '.'], "-")
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Sma { period }
            | Self::Ema { period }
            | Self::Wma { period }
            | Self::Rsi { period }
            | Self::Atr { period }
            | Self::VolumeMa { period } => validate_period(*period),
            Self::Vwap => Ok(()),
            Self::Supertrend { period, multiplier } => {
                validate_period(*period)?;
                if !multiplier.is_finite() || !(0.1..=50.0).contains(multiplier) {
                    return Err("Supertrend multiplier must be between 0.1 and 50".to_string());
                }
                Ok(())
            }
            Self::Ichimoku | Self::Wvf | Self::Ultimate { .. } => Ok(()),
            Self::Macd { fast, slow, signal } => {
                validate_period(*fast)?;
                validate_period(*slow)?;
                validate_period(*signal)?;
                if fast >= slow {
                    return Err("MACD fast period must be shorter than slow".to_string());
                }
                Ok(())
            }
            Self::Script { source, .. } => {
                if source.trim().is_empty() {
                    return Err("script source is empty".to_string());
                }
                if source.len() > crate::MAX_SCRIPT_BYTES {
                    return Err(format!(
                        "script is larger than {} bytes",
                        crate::MAX_SCRIPT_BYTES
                    ));
                }
                Ok(())
            }
            Self::Bollinger { period, deviations } => {
                validate_period(*period)?;
                if !deviations.is_finite() || *deviations < 0.1 || *deviations > 10.0 {
                    return Err("Bollinger deviations must be between 0.1 and 10".to_string());
                }
                Ok(())
            }
        }
    }
}

fn default_overlay() -> bool {
    true
}

/// Starter script shown when a user adds a Script indicator.
pub const SCRIPT_EXAMPLE: &str = "indicator(\"SMA\", overlay=true)\n\
length = input.int(20, title=\"Length\", minval=2, maxval=500)\n\
plot(sma(close, length), title=\"SMA\")";

#[cfg(test)]
mod warmup_tests {
    use super::*;

    #[test]
    fn warmup_matches_each_family_lookback() {
        assert_eq!(IndicatorParams::Sma { period: 200 }.warmup_bars(), 200);
        assert_eq!(
            IndicatorParams::Macd {
                fast: 12,
                slow: 26,
                signal: 9
            }
            .warmup_bars(),
            35
        );
        assert_eq!(IndicatorParams::Ichimoku.warmup_bars(), 78);
        assert_eq!(IndicatorParams::Wvf.warmup_bars(), 22);
        assert_eq!(
            IndicatorParams::Ultimate { strict: false }.warmup_bars(),
            28
        );
        assert_eq!(IndicatorParams::Vwap.warmup_bars(), 0);
    }

    #[test]
    fn script_warmup_is_bounded() {
        let params = IndicatorParams::Script {
            source: String::new(),
            overlay: false,
            inputs: BTreeMap::new(),
        };
        assert_eq!(params.warmup_bars(), 500);
    }
}

fn validate_period(period: usize) -> Result<(), String> {
    if !(2..=500).contains(&period) {
        return Err("period must be between 2 and 500".to_string());
    }
    Ok(())
}

/// Per-plot style overrides. Missing fields keep the indicator's defaults, so
/// a MACD histogram still colors itself by sign until a color is chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlotConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
}

impl PlotConfig {
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.width.is_none() && self.visible.is_none()
    }

    fn validate(&self) -> Result<(), String> {
        if let Some(color) = &self.color {
            if !valid_hex(color) {
                return Err(format!("invalid plot color {color:?}"));
            }
        }
        if let Some(width) = self.width {
            if !width.is_finite() || !(0.5..=4.0).contains(&width) {
                return Err("plot width must be between 0.5 and 4".to_string());
            }
        }
        Ok(())
    }
}

/// One configured indicator instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicatorConfig {
    #[serde(default)]
    pub id: String,
    #[serde(flatten)]
    pub params: IndicatorParams,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_visible")]
    pub visible: bool,
    /// Style overrides for the indicator's lines, in output order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plots: Vec<PlotConfig>,
}

fn default_width() -> f64 {
    1.5
}

fn default_visible() -> bool {
    true
}

impl IndicatorConfig {
    pub fn label(&self) -> String {
        self.label
            .clone()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| self.params.default_label())
    }

    pub fn pane(&self) -> Pane {
        self.params.pane()
    }

    pub fn validate(&self) -> Result<(), String> {
        self.params.validate()?;
        if !self.width.is_finite() || !(0.5..=4.0).contains(&self.width) {
            return Err("line width must be between 0.5 and 4".to_string());
        }
        if let Some(color) = &self.color {
            if !valid_hex(color) {
                return Err(format!("invalid color {color:?}"));
            }
        }
        if self.label.as_deref().is_some_and(|value| value.len() > 60) {
            return Err("indicator label is too long".to_string());
        }
        for style in &self.plots {
            style.validate()?;
        }
        Ok(())
    }

    /// Fill a missing or duplicate ID with a slug derived from the label.
    pub fn ensure_id(&mut self, used: &mut BTreeSet<String>) {
        let mut base = if self.id.trim().is_empty() {
            self.params.slug()
        } else {
            slug(&self.id)
        };
        if base.is_empty() {
            base = self.params.kind().id().to_string();
        }
        let mut candidate = base.clone();
        let mut suffix = 2;
        while used.contains(&candidate) {
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
        self.id = candidate.clone();
        used.insert(candidate);
    }
}

pub fn valid_hex(value: &str) -> bool {
    let hex = value.strip_prefix('#').unwrap_or(value);
    (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|character| character.is_ascii_hexdigit())
}

fn slug(value: &str) -> String {
    let mut output = String::new();
    let mut dash = false;
    for character in value.trim().chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            output.push(character);
            dash = false;
        } else if !dash && !output.is_empty() {
            output.push('-');
            dash = true;
        }
    }
    while output.ends_with('-') {
        output.pop();
    }
    output.truncate(60);
    output
}

fn trim_float(value: f64) -> String {
    let formatted = format!("{value:.2}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
