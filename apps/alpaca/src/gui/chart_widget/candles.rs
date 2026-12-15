//! Candles and volume, including per-direction body, border, and wick colors.

use crate::gui::theme;
use alpa_chart::ChartLayout;
use alpa_theme::Token;
use gtk4::cairo;

/// A body narrower than this cannot show both a fill and an outline.
const BORDER_MIN_WIDTH: f64 = 3.0;

type Rgba = (f64, f64, f64, f64);

/// Colors for one candle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CandlePaint {
    pub body: Rgba,
    pub border: Option<Rgba>,
    pub wick: Rgba,
}

pub(crate) fn candle_paint(up: bool, extended: bool, body_width: f64) -> CandlePaint {
    let (body_token, border_token, wick_token) = if up {
        (
            Token::CandleUpBody,
            Token::CandleUpBorder,
            Token::CandleUpWick,
        )
    } else {
        (
            Token::CandleDownBody,
            Token::CandleDownBorder,
            Token::CandleDownWick,
        )
    };
    let dim = if extended { 0.45 } else { 1.0 };
    let border =
        (body_width >= BORDER_MIN_WIDTH).then(|| dim_alpha(theme::rgba(border_token), dim));
    CandlePaint {
        body: dim_alpha(theme::rgba(body_token), dim),
        border,
        wick: dim_alpha(theme::rgba(wick_token), dim),
    }
}

fn dim_alpha((r, g, b, a): Rgba, factor: f64) -> Rgba {
    (r, g, b, a * factor)
}

fn set(cr: &cairo::Context, color: Rgba) {
    cr.set_source_rgba(color.0, color.1, color.2, color.3);
}

pub(crate) fn draw_candles(cr: &cairo::Context, layout: &ChartLayout) {
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    for candle in &layout.candles {
        let extended = layout
            .sessions
            .get(candle.index)
            .is_some_and(|session| session.is_extended());
        let paint = candle_paint(candle.up, extended, candle.body.w);

        cr.set_line_width(1.0);
        set(cr, paint.wick);
        cr.move_to(candle.center_x, candle.wick_top);
        cr.line_to(candle.center_x, candle.wick_bottom);
        let _ = cr.stroke();

        cr.rectangle(candle.body.x, candle.body.y, candle.body.w, candle.body.h);
        set(cr, paint.body);
        match paint.border {
            Some(border) => {
                let _ = cr.fill_preserve();
                set(cr, border);
                let _ = cr.stroke();
            }
            None => {
                let _ = cr.fill();
            }
        }
    }
    let _ = cr.restore();

    let _ = cr.save();
    cr.rectangle(
        layout.volume.x,
        layout.volume.y,
        layout.volume.w,
        layout.volume.h,
    );
    cr.clip();
    for volume in &layout.volume_bars {
        let extended = layout
            .sessions
            .get(volume.index)
            .is_some_and(|session| session.is_extended());
        let token = if volume.up {
            Token::VolumeUp
        } else {
            Token::VolumeDown
        };
        // Extended bars keep the previous quarter-strength look.
        let factor = if extended { 0.55 } else { 1.0 };
        set(cr, dim_alpha(theme::rgba(token), factor));
        cr.rectangle(volume.rect.x, volume.rect.y, volume.rect.w, volume.rect.h);
        let _ = cr.fill();
    }
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_get_a_border_only_when_they_are_wide_enough() {
        assert!(candle_paint(true, false, 6.0).border.is_some());
        assert!(candle_paint(false, false, 2.0).border.is_none());
        assert!(candle_paint(true, false, 2.9).border.is_none());
        assert!(candle_paint(true, false, 3.0).border.is_some());
    }

    #[test]
    fn directions_use_their_own_tokens() {
        let up = candle_paint(true, false, 6.0);
        let down = candle_paint(false, false, 6.0);
        assert_eq!(up.body, theme::rgba(Token::CandleUpBody));
        assert_eq!(down.body, theme::rgba(Token::CandleDownBody));
        assert_ne!(up.body, down.body);
        assert_eq!(up.wick, theme::rgba(Token::CandleUpWick));
    }

    #[test]
    fn extended_bars_are_dimmed() {
        let regular = candle_paint(true, false, 6.0);
        let extended = candle_paint(true, true, 6.0);
        assert!((extended.body.3 - regular.body.3 * 0.45).abs() < 1e-9);
        assert!((extended.wick.3 - regular.wick.3 * 0.45).abs() < 1e-9);
    }
}
