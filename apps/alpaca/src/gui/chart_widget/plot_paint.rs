//! Line color, opacity, and width resolution for indicator plots.

use crate::gui::theme;
use alpa_indicators::{
    default_plot_lines, IndicatorConfig, IndicatorParams, LineRole, LineValues, PlotColor,
};
use alpa_theme::Token;

/// Resolved color, opacity, and width for one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LinePaint {
    pub color: (f64, f64, f64),
    pub alpha: f64,
    pub width: f64,
}

/// Apply a per-plot override before the line's own color and the instance
/// color. Returns `None` when the plot is hidden.
pub(crate) fn resolve_paint(
    config: &IndicatorConfig,
    line: &LineValues,
    plot: usize,
    base: (f64, f64, f64),
    index: usize,
) -> Option<LinePaint> {
    let style = config.plots.get(plot);
    if style.and_then(|style| style.visible) == Some(false) {
        return None;
    }
    let width = style
        .and_then(|style| style.width)
        .unwrap_or_else(|| line.width.unwrap_or(config.width));
    if let Some(hex) = style.and_then(|style| style.color.as_deref()) {
        let color = alpa_theme::Color::parse(hex)
            .map(|color| color.rgb())
            .unwrap_or_else(|_| default_paint(line, base, index, config.width).color);
        return Some(LinePaint {
            color,
            alpha: 1.0,
            width,
        });
    }
    Some(LinePaint {
        width,
        ..default_paint(line, base, index, config.width)
    })
}

/// The style a line renders with when no per-plot override is set.
///
/// The editor uses the same function so its swatches match the chart:
/// named colors keep their token, MACD's signal uses the warning color,
/// a histogram follows its sign (shown as the up color here), and Bollinger's
/// outer bands stay soft.
pub(crate) fn default_paint(
    line: &LineValues,
    base: (f64, f64, f64),
    index: usize,
    fallback_width: f64,
) -> LinePaint {
    let width = line.width.unwrap_or(fallback_width);
    if let Some(color) = named_color(line.color) {
        return LinePaint {
            color,
            alpha: 1.0,
            width,
        };
    }
    match line.role {
        LineRole::Signal => LinePaint {
            color: theme::rgb(Token::Warning),
            alpha: 1.0,
            width,
        },
        LineRole::Histogram => LinePaint {
            color: theme::rgb(Token::Up),
            alpha: 1.0,
            width,
        },
        LineRole::Upper | LineRole::Lower => LinePaint {
            color: base,
            alpha: 0.45,
            width,
        },
        LineRole::Plot(plot) => LinePaint {
            color: script_color(base, index, plot),
            alpha: 1.0,
            width,
        },
        _ => LinePaint {
            color: base,
            alpha: 1.0,
            width,
        },
    }
}

pub(crate) fn script_color(base: (f64, f64, f64), index: usize, plot: u8) -> (f64, f64, f64) {
    if plot == 0 {
        return base;
    }
    alpa_theme::Color::parse(&theme::series_hex(index + plot as usize))
        .map(|color| color.rgb())
        .unwrap_or(base)
}

pub(crate) fn indicator_color(config: &IndicatorConfig, index: usize) -> (f64, f64, f64) {
    let hex = config
        .color
        .clone()
        .unwrap_or_else(|| theme::series_hex(index));
    alpa_theme::Color::parse(&hex)
        .map(|color| color.rgb())
        .unwrap_or_else(|_| theme::rgb(Token::Accent))
}

/// The default appearance of one PLOTS row in the editor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlotDefaults {
    pub color: String,
    pub width: f64,
    /// The histogram is green/red by bar sign until its color is overridden.
    pub sign_colored: bool,
    /// The signal line uses the warning color until its color is overridden.
    pub warning: bool,
    /// The default follows the instance Style color.
    pub theme_based: bool,
}

/// Resolve the style a plot renders with when it has no override.
///
/// The editor uses this so each swatch matches the chart instead of showing
/// the indicator instance color for every row.
pub(crate) fn plot_defaults(
    params: &IndicatorParams,
    plot: usize,
    base_hex: &str,
    index: usize,
    fallback_width: f64,
) -> PlotDefaults {
    let base = alpa_theme::Color::parse(base_hex)
        .map(|color| color.rgb())
        .unwrap_or_else(|_| theme::rgb(Token::Accent));
    let lines = default_plot_lines(params);
    let Some(line) = lines.get(plot) else {
        return PlotDefaults {
            color: base_hex.to_string(),
            width: fallback_width,
            sign_colored: false,
            warning: false,
            theme_based: false,
        };
    };
    let paint = default_paint(line, base, index, fallback_width);
    let named = named_color(line.color).is_some();
    PlotDefaults {
        color: rgb_hex(paint.color),
        width: paint.width,
        sign_colored: matches!(line.role, LineRole::Histogram) && !named,
        warning: matches!(line.role, LineRole::Signal) && !named,
        theme_based: !named
            && matches!(
                line.role,
                LineRole::Main
                    | LineRole::Upper
                    | LineRole::Lower
                    | LineRole::Level(_)
                    | LineRole::Plot(0)
            ),
    }
}

/// Whether the instance Style color and width affect any plot.
///
/// Multi-line families such as Ultimate, Ichimoku, and Supertrend give every
/// line its own color and width, so the instance controls are inert there.
pub(crate) fn style_fallback(params: &IndicatorParams) -> (bool, bool) {
    let lines = default_plot_lines(params);
    if lines.is_empty() {
        return (true, true);
    }
    (
        lines.iter().any(|line| {
            named_color(line.color).is_none()
                && !matches!(line.role, LineRole::Signal | LineRole::Histogram)
        }),
        lines.iter().any(|line| line.width.is_none()),
    )
}

fn rgb_hex(color: (f64, f64, f64)) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (color.0.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.1.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.2.clamp(0.0, 1.0) * 255.0).round() as u8
    )
}

pub(crate) fn named_color(color: PlotColor) -> Option<(f64, f64, f64)> {
    Some(match color {
        PlotColor::Theme => return None,
        PlotColor::Red => theme::rgb(Token::Down),
        PlotColor::Green => theme::rgb(Token::Up),
        PlotColor::Blue => theme::rgb(Token::Series2),
        PlotColor::Orange => theme::rgb(Token::Series3),
        PlotColor::Yellow => theme::rgb(Token::Series3),
        PlotColor::Purple => theme::rgb(Token::Series5),
        PlotColor::Gray => theme::rgb(Token::Muted),
        PlotColor::Teal => theme::rgb(Token::Series1),
        PlotColor::White => theme::rgb(Token::Text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_indicators::{IndicatorKind, PlotConfig};

    fn line(role: LineRole, color: PlotColor) -> LineValues {
        let mut line = LineValues::new(role, vec![Some(1.0)]);
        line.color = color;
        line
    }

    #[test]
    fn plot_override_beats_named_and_instance_colors() {
        let mut config = IndicatorKind::Sma.default_config();
        let named = line(LineRole::Main, PlotColor::Blue);
        let base = theme::rgb(Token::Accent);
        let paint = resolve_paint(&config, &named, 0, base, 0).expect("paint");
        assert_eq!(paint.color, theme::rgb(Token::Series2));
        assert_eq!(paint.alpha, 1.0);

        config.plots = vec![PlotConfig {
            color: Some("#ff0000".to_string()),
            width: Some(3.0),
            visible: Some(true),
        }];
        let paint = resolve_paint(&config, &named, 0, base, 0).expect("paint");
        assert_eq!(paint.color, (1.0, 0.0, 0.0));
        assert_eq!(paint.width, 3.0);
    }

    #[test]
    fn hidden_plots_are_skipped() {
        let mut config = IndicatorKind::Sma.default_config();
        config.plots = vec![PlotConfig {
            visible: Some(false),
            ..PlotConfig::default()
        }];
        let main = line(LineRole::Main, PlotColor::Theme);
        assert!(resolve_paint(&config, &main, 0, (0.0, 0.0, 0.0), 0).is_none());
    }

    #[test]
    fn bollinger_bands_stay_soft_until_recolored() {
        let mut config = IndicatorKind::Bollinger.default_config();
        let upper = line(LineRole::Upper, PlotColor::Theme);
        let base = theme::rgb(Token::Accent);
        assert_eq!(
            resolve_paint(&config, &upper, 0, base, 0)
                .expect("paint")
                .alpha,
            0.45
        );

        config.plots = vec![PlotConfig {
            color: Some("#00ff00".to_string()),
            ..PlotConfig::default()
        }];
        let paint = resolve_paint(&config, &upper, 0, base, 0).expect("paint");
        assert_eq!(paint.alpha, 1.0);
        assert_eq!(paint.color, (0.0, 1.0, 0.0));
    }

    #[test]
    fn default_paint_keeps_theme_lines_and_special_cases() {
        let config = IndicatorKind::Macd.default_config();
        let base = theme::rgb(Token::Accent);

        let main = line(LineRole::Main, PlotColor::Theme);
        let paint = resolve_paint(&config, &main, 0, base, 3).expect("paint");
        assert_eq!(paint.width, config.width);
        assert_eq!(paint.color, base);
        assert_eq!(paint.alpha, 1.0);

        let signal = line(LineRole::Signal, PlotColor::Theme);
        let paint = resolve_paint(&config, &signal, 1, base, 3).expect("paint");
        assert_eq!(paint.color, theme::rgb(Token::Warning));

        let histogram = line(LineRole::Histogram, PlotColor::Theme);
        assert_eq!(
            default_paint(&histogram, base, 3, 1.5).color,
            theme::rgb(Token::Up)
        );
    }

    #[test]
    fn plot_defaults_use_the_real_line_styles() {
        let base = theme::hex(Token::Accent);
        let params = IndicatorKind::Ultimate.default_config().params;
        let tenkan = plot_defaults(&params, 2, &base, 0, 1.5);
        assert_eq!(tenkan.color, rgb_hex(theme::rgb(Token::Series2)));
        assert_eq!(tenkan.width, 2.0);
        assert!(!tenkan.theme_based);
        assert!(!tenkan.sign_colored);

        let macd = IndicatorKind::Macd.default_config().params;
        let main = plot_defaults(&macd, 0, &base, 0, 1.5);
        assert!(main.theme_based);
        assert_eq!(main.color, base);

        let signal = plot_defaults(&macd, 1, &base, 0, 1.5);
        assert!(signal.warning);
        assert!(!signal.theme_based);
        assert_eq!(signal.color, rgb_hex(theme::rgb(Token::Warning)));

        let histogram = plot_defaults(&macd, 2, &base, 0, 1.5);
        assert!(histogram.sign_colored);
        assert!(!histogram.theme_based);
        assert_eq!(histogram.color, rgb_hex(theme::rgb(Token::Up)));
    }

    #[test]
    fn style_fallback_flags_inert_instance_controls() {
        let ultimate = IndicatorKind::Ultimate.default_config().params;
        assert_eq!(style_fallback(&ultimate), (false, false));

        let sma = IndicatorKind::Sma.default_config().params;
        assert_eq!(style_fallback(&sma), (true, true));

        let wvf = IndicatorKind::Wvf.default_config().params;
        assert_eq!(style_fallback(&wvf), (false, false));
    }

    #[test]
    fn default_paint_reflects_named_plot_colors() {
        let line = line(LineRole::Plot(2), PlotColor::Blue);
        let paint = default_paint(&line, (0.1, 0.2, 0.3), 1, 1.5);
        assert_eq!(paint.color, theme::rgb(Token::Series2));
        assert_eq!(paint.width, 1.5);

        let named = default_paint(&line, (0.1, 0.2, 0.3), 1, 1.5);
        assert_eq!(named.alpha, 1.0);
    }
}
