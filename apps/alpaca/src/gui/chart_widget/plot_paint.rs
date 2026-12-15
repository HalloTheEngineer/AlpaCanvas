//! Line color, opacity, and width resolution for indicator plots.

use crate::gui::theme;
use alpa_indicators::{IndicatorConfig, LineRole, LineValues, PlotColor};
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
            .unwrap_or_else(|_| line_color(line, base, index));
        return Some(LinePaint {
            color,
            alpha: 1.0,
            width,
        });
    }
    // Bollinger's outer bands render softer unless the user picks a color.
    let alpha = if line.color == PlotColor::Theme
        && matches!(line.role, LineRole::Upper | LineRole::Lower)
    {
        0.45
    } else {
        1.0
    };
    Some(LinePaint {
        color: line_color(line, base, index),
        alpha,
        width,
    })
}

fn line_color(line: &LineValues, base: (f64, f64, f64), index: usize) -> (f64, f64, f64) {
    if let Some(color) = named_color(line.color) {
        return color;
    }
    match line.role {
        LineRole::Plot(plot) => script_color(base, index, plot),
        _ => base,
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
    fn missing_overrides_keep_the_indicator_defaults() {
        let config = IndicatorKind::Macd.default_config();
        let signal = line(LineRole::Signal, PlotColor::Theme);
        let base = theme::rgb(Token::Accent);
        let paint = resolve_paint(&config, &signal, 1, base, 3).expect("paint");
        assert_eq!(paint.width, config.width);
        assert_eq!(paint.color, base);
        assert_eq!(paint.alpha, 1.0);
    }
}
