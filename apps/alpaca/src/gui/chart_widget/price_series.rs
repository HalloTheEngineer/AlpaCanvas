//! Close-price line and area presentation using raw analytical bars.

use crate::gui::theme;
use alpa_chart::ChartLayout;
use alpa_domain::Bar;
use gtk4::cairo;

use crate::gui::chart_style::ChartStyle;
use alpa_theme::Token;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClosePoint {
    pub x: f64,
    pub y: f64,
    pub extended: bool,
}

pub(crate) fn close_points(bars: &[Bar], layout: &ChartLayout) -> Vec<ClosePoint> {
    bars.iter()
        .enumerate()
        .map(|(index, bar)| {
            let x = layout.candles.get(index).map_or(
                {
                    layout.plot.x
                        + (layout.pad_start + index as f64) * layout.slot
                        + layout.slot / 2.0
                },
                |candle| candle.center_x,
            );
            ClosePoint {
                x,
                y: layout.price_to_y(alpa_chart::to_f64(bar.close)),
                extended: layout
                    .sessions
                    .get(index)
                    .is_some_and(|session| session.is_extended()),
            }
        })
        .collect()
}

fn baseline(layout: &ChartLayout) -> f64 {
    layout.plot.bottom()
}

fn dim(style: ChartStyle, left: ClosePoint, right: ClosePoint) -> f64 {
    if left.extended || right.extended {
        style.extended_alpha()
    } else {
        1.0
    }
}

fn set_paint(cr: &cairo::Context, token: Token, alpha: f64) {
    let (red, green, blue, base) = theme::rgba(token);
    cr.set_source_rgba(red, green, blue, base * alpha);
}

fn draw_dot(cr: &cairo::Context, point: ClosePoint, style: ChartStyle) {
    let alpha = if point.extended {
        style.extended_alpha()
    } else {
        1.0
    };
    if style.candle == crate::gui::chart_style::CandleStyle::Area {
        set_paint(cr, Token::Accent, 0.22 * alpha);
        cr.arc(point.x, point.y, 5.0, 0.0, std::f64::consts::PI * 2.0);
        let _ = cr.fill();
    }
    set_paint(cr, Token::AccentBright, alpha);
    cr.arc(point.x, point.y, 2.5, 0.0, std::f64::consts::PI * 2.0);
    let _ = cr.fill();
}

pub(crate) fn draw_close_series(
    cr: &cairo::Context,
    layout: &ChartLayout,
    bars: &[Bar],
    style: ChartStyle,
) {
    if !style.candle.is_close_series() {
        return;
    }
    let points = close_points(bars, layout);
    if points.is_empty() {
        return;
    }
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    if style.candle == crate::gui::chart_style::CandleStyle::Area {
        for pair in points.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            set_paint(cr, Token::Accent, 0.22 * dim(style, left, right));
            cr.move_to(left.x, baseline(layout));
            cr.line_to(left.x, left.y);
            cr.line_to(right.x, right.y);
            cr.line_to(right.x, baseline(layout));
            cr.close_path();
            let _ = cr.fill();
        }
    }

    cr.set_line_width(f64::from(style.wick_width));
    for pair in points.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        set_paint(cr, Token::AccentBright, dim(style, left, right));
        cr.move_to(left.x, left.y);
        cr.line_to(right.x, right.y);
        let _ = cr.stroke();
    }
    if points.len() == 1 {
        draw_dot(cr, points[0], style);
    }
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_domain::Timeframe;
    use rust_decimal::Decimal;

    fn bar(open: i64, high: i64, low: i64, close: i64) -> Bar {
        Bar {
            time: chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            open: Decimal::from(open),
            high: Decimal::from(high),
            low: Decimal::from(low),
            close: Decimal::from(close),
            volume: 100,
            trade_count: None,
            vwap: None,
        }
    }

    fn layout(bars: &[Bar]) -> ChartLayout {
        alpa_chart::layout_with_pads_volume_scale(
            bars,
            800.0,
            600.0,
            Timeframe::Day1,
            None,
            false,
            None,
            None,
            0.0,
            0.0,
            true,
            alpa_chart::PriceScale::Linear,
        )
    }

    #[test]
    fn close_points_use_raw_closes_and_candle_centers() {
        let bars = vec![bar(9, 12, 8, 11), bar(11, 14, 10, 13)];
        let layout = layout(&bars);
        let points = close_points(&bars, &layout);
        assert_eq!(points.len(), 2);
        for (index, point) in points.iter().enumerate() {
            assert_eq!(point.x, layout.candles[index].center_x);
            assert_eq!(
                point.y,
                layout.price_to_y(alpa_chart::to_f64(bars[index].close))
            );
            assert!(!point.extended);
        }
        assert_eq!(baseline(&layout), layout.plot.bottom());
    }

    #[test]
    fn empty_and_single_bar_inputs_are_defined() {
        let empty = layout(&[]);
        assert!(close_points(&[], &empty).is_empty());
        let bars = vec![bar(9, 12, 8, 11)];
        let layout = layout(&bars);
        assert_eq!(close_points(&bars, &layout).len(), 1);
    }

    #[test]
    fn extended_segments_use_the_existing_dimming_preference() {
        let style = ChartStyle {
            extended_opacity: 30,
            ..ChartStyle::default()
        };
        let regular = ClosePoint {
            x: 0.0,
            y: 0.0,
            extended: false,
        };
        let extended = ClosePoint {
            extended: true,
            ..regular
        };
        assert_eq!(dim(style, regular, regular), 1.0);
        assert_eq!(dim(style, regular, extended), 0.30);
        assert_eq!(dim(style, extended, regular), 0.30);
    }
}
