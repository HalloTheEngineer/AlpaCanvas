//! Transient chart feedback: recover from an off-screen view and show history
//! backfill progress without covering the series.

use crate::gui::chart_series::{presentation, series};
use crate::gui::theme;
use crate::gui::AppState;
use alpa_chart::{ChartLayout, Rect};
use alpa_domain::Bar;
use alpa_theme::Token;
use gtk4::cairo;

use super::{
    chart_view_with_presentation, fill_alpha, set_color, stroke, text, Align, Painter, View,
};
use std::time::{SystemTime, UNIX_EPOCH};

fn reset_rect(layout: &ChartLayout) -> Rect {
    let w = 124.0_f64.min((layout.plot.w - 16.0).max(40.0));
    Rect {
        x: (layout.plot.right() - w - 8.0).max(layout.plot.x + 8.0),
        y: layout.plot.y + 8.0,
        w,
        h: 28.0,
    }
}

fn outside_range(lo: f64, hi: f64, range: (f64, f64)) -> bool {
    lo.is_finite() && hi.is_finite() && (hi < range.0 || lo > range.1)
}

fn reset_visible(
    state: &AppState,
    presentation: &[Bar],
    view: &View,
    layout: &ChartLayout,
) -> bool {
    if state.chart_prefs.auto_scale || view.data_len == 0 {
        return false;
    }
    let bars = &presentation[view.start..view.start + view.data_len];
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for bar in bars {
        lo = lo.min(alpa_chart::to_f64(bar.low));
        hi = hi.max(alpa_chart::to_f64(bar.high));
    }
    outside_range(lo, hi, (layout.lo, layout.hi))
}

/// Whether the pointer is over the floating reset action.
pub(crate) fn reset_view_hit(state: &AppState, width: f64, height: f64, x: f64, y: f64) -> bool {
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let Some(all) = series(state, &key) else {
        return false;
    };
    let presentation = presentation(state.chart_prefs.style.candle, all);
    let Some((view, layout)) =
        chart_view_with_presentation(state, all, presentation.as_ref(), width, height)
    else {
        return false;
    };
    reset_visible(state, presentation.as_ref(), &view, &layout)
        && reset_rect(&layout).contains(x, y)
}

fn draw_history_loading(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    if state.replay.session.is_some() {
        return;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    if !state
        .series
        .history
        .get(&key)
        .is_some_and(|load| load.loading)
    {
        return;
    }
    let rect = Rect {
        x: layout.plot.x + 8.0,
        y: layout.plot.y + 8.0,
        w: 154.0_f64.min((layout.plot.w - 16.0).max(40.0)),
        h: 26.0,
    };
    fill_alpha(cr, rect, theme::rgb(Token::Panel2), 0.94);
    stroke(cr, rect, theme::rgb(Token::Border), 1.0);

    // A small indeterminate arc makes an in-flight request visible even when
    // the status bar is not being watched.
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0);
    let angle = seconds * 4.0;
    set_color(cr, theme::rgb(Token::AccentBright));
    cr.set_line_width(1.5);
    cr.arc(rect.x + 13.0, rect.y + 13.0, 4.0, angle, angle + 4.5);
    let _ = cr.stroke();
    painter.text(
        cr,
        rect.x + 24.0,
        rect.y + 13.0,
        "Loading older bars…",
        text(),
        10,
        Align::Left,
    );
}

fn draw_reset(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
    all: &[Bar],
    view: &View,
) {
    if !reset_visible(state, all, view, layout) {
        return;
    }
    let rect = reset_rect(layout);
    fill_alpha(cr, rect, theme::rgb(Token::Accent), 0.96);
    stroke(cr, rect, theme::rgb(Token::AccentBright), 1.0);
    painter.text(
        cr,
        rect.x + rect.w / 2.0,
        rect.y + rect.h / 2.0,
        "Reset view (F)",
        theme::rgb(Token::OnAccent),
        10,
        Align::Center,
    );
}

fn draw_replay_badge(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    let text = if state.replay.session.is_some() {
        "REPLAY · chart only"
    } else if state.replay.armed {
        "CLICK A LOADED BAR"
    } else {
        return;
    };
    let width: f64 = if state.replay.armed { 176.0 } else { 154.0 };
    let rect = Rect {
        x: layout.plot.x + 8.0,
        y: layout.plot.y + 8.0,
        w: width.min((layout.plot.w - 16.0).max(40.0)),
        h: 26.0,
    };
    fill_alpha(cr, rect, theme::rgb(Token::Accent), 0.94);
    stroke(cr, rect, theme::rgb(Token::AccentBright), 1.0);
    painter.text(
        cr,
        rect.x + rect.w / 2.0,
        rect.y + rect.h / 2.0,
        text,
        theme::rgb(Token::OnAccent),
        10,
        Align::Center,
    );
}

/// Draw transient feedback above the chart content and crosshair.
pub(crate) fn draw_feedback(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
    all: &[Bar],
    view: &View,
) {
    draw_history_loading(cr, painter, layout, state);
    draw_reset(cr, painter, layout, state, all, view);
    draw_replay_badge(cr, painter, layout, state);
}

#[cfg(test)]
mod tests {
    use super::outside_range;

    #[test]
    fn outside_range_detects_both_directions() {
        assert!(outside_range(10.0, 20.0, (30.0, 40.0)));
        assert!(outside_range(50.0, 60.0, (30.0, 40.0)));
        assert!(!outside_range(10.0, 35.0, (30.0, 40.0)));
        assert!(!outside_range(f64::NAN, 20.0, (30.0, 40.0)));
    }
}
