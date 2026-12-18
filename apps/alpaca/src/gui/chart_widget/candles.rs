//! Candles and volume, including per-direction body, border, and wick colors.

use super::{fill_alpha, grid, panel};
use crate::gui::chart_style::{CandleStyle, ChartStyle, GridStyle};
use crate::gui::theme;
use alpa_chart::{ChartLayout, Rect};
use alpa_theme::Token;
use gtk4::cairo;

/// A body narrower than this cannot show both a fill and an outline.
const BORDER_MIN_WIDTH: f64 = 3.0;
/// A hollow body narrower than this loses its outline.
const HOLLOW_MIN_WIDTH: f64 = 2.0;

type Rgba = (f64, f64, f64, f64);

/// How a candle body is drawn for the active style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyShape {
    Fill,
    Hollow,
    Bars,
}

pub(crate) fn body_shape(style: CandleStyle, body_width: f64) -> BodyShape {
    match style {
        CandleStyle::Filled => BodyShape::Fill,
        CandleStyle::Hollow if body_width >= HOLLOW_MIN_WIDTH => BodyShape::Hollow,
        CandleStyle::Hollow => BodyShape::Fill,
        CandleStyle::Bars => BodyShape::Bars,
    }
}

/// Colors for one candle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CandlePaint {
    pub body: Rgba,
    pub border: Option<Rgba>,
    pub wick: Rgba,
}

pub(crate) fn candle_paint(
    up: bool,
    extended: bool,
    body_width: f64,
    style: ChartStyle,
) -> CandlePaint {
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
    let dim = if extended {
        style.extended_alpha()
    } else {
        1.0
    };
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

pub(crate) fn draw_candles(cr: &cairo::Context, layout: &ChartLayout, style: ChartStyle) {
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();

    for candle in &layout.candles {
        let extended = layout
            .sessions
            .get(candle.index)
            .is_some_and(|session| session.is_extended());
        let paint = candle_paint(candle.up, extended, candle.body.w, style);
        cr.set_line_width(f64::from(style.wick_width));

        match body_shape(style.candle, candle.body.w) {
            BodyShape::Bars => {
                set(cr, paint.body);
                cr.move_to(candle.center_x, candle.wick_top);
                cr.line_to(candle.center_x, candle.wick_bottom);
                let tick = (candle.body.w / 2.0).max(1.5);
                let (open_y, close_y) = if candle.up {
                    (candle.body.bottom(), candle.body.y)
                } else {
                    (candle.body.y, candle.body.bottom())
                };
                cr.move_to(candle.center_x - tick, open_y);
                cr.line_to(candle.center_x, open_y);
                cr.move_to(candle.center_x, close_y);
                cr.line_to(candle.center_x + tick, close_y);
                let _ = cr.stroke();
            }
            shape => {
                set(cr, paint.wick);
                cr.move_to(candle.center_x, candle.wick_top);
                cr.line_to(candle.center_x, candle.wick_bottom);
                let _ = cr.stroke();

                cr.rectangle(candle.body.x, candle.body.y, candle.body.w, candle.body.h);
                if shape == BodyShape::Hollow {
                    set(cr, paint.border.unwrap_or(paint.body));
                    let _ = cr.stroke();
                } else {
                    set(cr, paint.body);
                    match paint.border {
                        Some(border) => {
                            cr.set_line_width(1.0);
                            let _ = cr.fill_preserve();
                            set(cr, border);
                            let _ = cr.stroke();
                            cr.set_line_width(f64::from(style.wick_width));
                        }
                        None => {
                            let _ = cr.fill();
                        }
                    }
                }
            }
        }
    }
    let _ = cr.restore();
}

fn volume_backdrop_alpha(style: ChartStyle) -> f64 {
    // Always translucent, including at 100%, so the full-height price canvas
    // remains visible behind the overlay. The existing preference scales it.
    style.volume_alpha(0.72, false)
}

/// Paint the bottom volume overlay above the full-height price layers.
pub(crate) fn draw_volume(cr: &cairo::Context, layout: &ChartLayout, style: ChartStyle) {
    if !style.volume || layout.volume.h <= 0.0 {
        return;
    }

    fill_alpha(cr, layout.volume, panel(), volume_backdrop_alpha(style));
    fill_alpha(
        cr,
        Rect {
            x: layout.volume.x,
            y: layout.volume.y,
            w: layout.volume.w,
            h: 1.0,
        },
        grid(),
        style.volume_alpha(0.55, false),
    );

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
        let (r, g, b, token_alpha) = theme::rgba(token);
        let alpha = style.volume_alpha(token_alpha, extended);
        set(cr, (r, g, b, alpha));
        cr.rectangle(volume.rect.x, volume.rect.y, volume.rect.w, volume.rect.h);
        let _ = cr.fill();
    }
    let _ = cr.restore();
}

/// Apply the grid preference to price and time lines.
pub(crate) fn apply_grid_dash(cr: &cairo::Context, style: GridStyle) {
    cr.set_dash(style.dash(), 0.0);
}

pub(crate) fn clear_dash(cr: &cairo::Context) {
    cr.set_dash(&[], 0.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_get_a_border_only_when_they_are_wide_enough() {
        let style = ChartStyle::default();
        assert!(candle_paint(true, false, 6.0, style).border.is_some());
        assert!(candle_paint(false, false, 2.0, style).border.is_none());
        assert!(candle_paint(true, false, 2.9, style).border.is_none());
        assert!(candle_paint(true, false, 3.0, style).border.is_some());
    }

    #[test]
    fn directions_use_their_own_tokens() {
        let style = ChartStyle::default();
        let up = candle_paint(true, false, 6.0, style);
        let down = candle_paint(false, false, 6.0, style);
        assert_eq!(up.body, theme::rgba(Token::CandleUpBody));
        assert_eq!(down.body, theme::rgba(Token::CandleDownBody));
        assert_ne!(up.body, down.body);
        assert_eq!(up.wick, theme::rgba(Token::CandleUpWick));
    }

    #[test]
    fn extended_bars_use_the_preference() {
        let style = ChartStyle {
            extended_opacity: 30,
            ..ChartStyle::default()
        };
        let regular = candle_paint(true, false, 6.0, style);
        let extended = candle_paint(true, true, 6.0, style);
        assert!((extended.body.3 - regular.body.3 * 0.30).abs() < 1e-9);
        assert!((extended.wick.3 - regular.wick.3 * 0.30).abs() < 1e-9);
    }

    #[test]
    fn hollow_falls_back_when_the_body_is_too_narrow() {
        assert_eq!(body_shape(CandleStyle::Filled, 10.0), BodyShape::Fill);
        assert_eq!(body_shape(CandleStyle::Hollow, 10.0), BodyShape::Hollow);
        assert_eq!(body_shape(CandleStyle::Hollow, 1.9), BodyShape::Fill);
        assert_eq!(body_shape(CandleStyle::Bars, 10.0), BodyShape::Bars);
    }

    #[test]
    fn volume_backdrop_is_translucent_and_follows_opacity() {
        let full = volume_backdrop_alpha(ChartStyle::default());
        assert!((full - 0.72).abs() < 1e-9);
        let half = volume_backdrop_alpha(ChartStyle {
            volume_opacity: 50,
            ..ChartStyle::default()
        });
        assert!((half - full * 0.5).abs() < 1e-9);
        assert!(half > 0.0 && half < 1.0);
    }

    #[test]
    fn volume_opacity_scales_the_token_alpha() {
        let style = ChartStyle {
            volume_opacity: 50,
            ..ChartStyle::default()
        };
        assert!((style.volume_alpha(0.6, false) - 0.3).abs() < 1e-9);
        assert!((style.volume_alpha(0.6, true) - 0.165).abs() < 1e-9);
    }
}
