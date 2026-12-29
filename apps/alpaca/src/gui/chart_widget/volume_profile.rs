//! Volume Profile histogram, levels, and selection feedback.

use super::{fill, fill_alpha, line, stroke, x_at_time, Align, Canvas, Painter, SeriesClock, View};
use crate::gui::theme;
use crate::gui::AppState;
use alpa_chart::{ChartLayout, Rect};
use alpa_domain::Bar;
use gtk4::cairo;

use crate::gui::chart_style::VolumeProfileRangeMode;
use crate::gui::volume_profile::{calculate, replay_blocked};
use alpa_chart::VolumeProfile;
use alpa_theme::Token;

fn rgba(token: Token, alpha: f64) -> (f64, f64, f64, f64) {
    let (red, green, blue, base) = theme::rgba(token);
    (red, green, blue, base * alpha)
}

fn set(cr: &cairo::Context, color: (f64, f64, f64, f64)) {
    cr.set_source_rgba(color.0, color.1, color.2, color.3);
}

fn draw_histogram(
    cr: &cairo::Context,
    layout: &ChartLayout,
    profile: &VolumeProfile,
    state: &AppState,
) {
    let prefs = state.chart_prefs.style.volume_profile;
    let alpha = f64::from(prefs.opacity) / 100.0;
    let width = (layout.plot.w * f64::from(prefs.width) / 100.0)
        .min(layout.plot.w * 0.45)
        .max(1.0);
    let right = layout.plot.right();
    let _ = cr.save();
    cr.rectangle(layout.plot.x, layout.plot.y, layout.plot.w, layout.plot.h);
    cr.clip();
    for (index, row) in profile.rows.iter().enumerate() {
        if row.volume <= 0.0 || profile.max_row_volume <= 0.0 {
            continue;
        }
        let y_high = layout.price_to_y(row.high);
        let y_low = layout.price_to_y(row.low);
        let y = if row.low == row.high {
            y_high.min(y_low) - 0.5
        } else {
            y_high.min(y_low)
        };
        let height = if row.low == row.high {
            1.0
        } else {
            (y_low - y_high).abs().max(1.0)
        };
        let row_width = width * row.volume / profile.max_row_volume;
        let in_value_area = index >= profile.value_area_start && index <= profile.value_area_end;
        let row_alpha = if in_value_area { alpha } else { alpha * 0.45 };
        if prefs.split {
            let up_width = row_width * row.up_volume / row.volume;
            let down_width = row_width - up_width;
            if down_width > 0.0 {
                set(cr, rgba(Token::VolumeDown, row_alpha));
                cr.rectangle(right - row_width, y, down_width, height);
                let _ = cr.fill();
            }
            if up_width > 0.0 {
                set(cr, rgba(Token::VolumeUp, row_alpha));
                cr.rectangle(right - up_width, y, up_width, height);
                let _ = cr.fill();
            }
        } else {
            set(cr, rgba(Token::Accent, row_alpha * 0.65));
            cr.rectangle(right - row_width, y, row_width, height);
            let _ = cr.fill();
        }
    }
    let _ = cr.restore();
}

fn draw_level(
    canvas: &Canvas,
    layout: &ChartLayout,
    price: f64,
    label: &str,
    color: (f64, f64, f64),
    dashed: bool,
    previous_label_y: &mut Option<f64>,
) {
    let cr = canvas.cr;
    let painter = canvas.painter;
    let y = layout.price_to_y(price);
    if y < layout.plot.y || y > layout.plot.bottom() {
        return;
    }
    if dashed {
        cr.set_dash(&[5.0, 4.0], 0.0);
    }
    line(cr, layout.plot.x, y, layout.plot.right(), y, color, 1.0);
    cr.set_dash(&[], 0.0);
    if previous_label_y.is_some_and(|previous| (y - previous).abs() < 14.0) {
        return;
    }
    *previous_label_y = Some(y);
    let (width, _) = painter.measure(label, 9);
    let box_width = f64::from(width) + 10.0;
    let x = layout.plot.x + 6.0;
    let text_y = y.clamp(layout.plot.y + 9.0, layout.plot.bottom() - 9.0);
    fill(
        cr,
        Rect {
            x: x - 3.0,
            y: text_y - 8.0,
            w: box_width,
            h: 16.0,
        },
        theme::rgb(Token::Panel2),
    );
    painter.text(cr, x + 2.0, text_y, label, color, 9, Align::Left);
}

fn draw_levels(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    profile: &VolumeProfile,
) {
    let canvas = Canvas { cr, painter };
    let mut previous = None;
    draw_level(
        &canvas,
        layout,
        profile.poc_price(),
        &format!("POC {}", alpa_chart::format_price(profile.poc_price())),
        theme::rgb(Token::AccentBright),
        false,
        &mut previous,
    );
    draw_level(
        &canvas,
        layout,
        profile.value_area_high(),
        &format!(
            "VAH {}",
            alpa_chart::format_price(profile.value_area_high())
        ),
        theme::rgb(Token::Accent),
        true,
        &mut previous,
    );
    draw_level(
        &canvas,
        layout,
        profile.value_area_low(),
        &format!("VAL {}", alpa_chart::format_price(profile.value_area_low())),
        theme::rgb(Token::Accent),
        true,
        &mut previous,
    );
}

fn draw_time_marker(
    cr: &cairo::Context,
    all: &[Bar],
    layout: &ChartLayout,
    state: &AppState,
    time: chrono::DateTime<chrono::Utc>,
    color: (f64, f64, f64),
) {
    let Some(x) = x_at_time(all, layout, SeriesClock::for_state(state), time) else {
        return;
    };
    cr.set_dash(&[3.0, 4.0], 0.0);
    line(cr, x, layout.plot.y, x, layout.volume.bottom(), color, 1.0);
    cr.set_dash(&[], 0.0);
}

fn draw_badge(cr: &cairo::Context, painter: &Painter, layout: &ChartLayout, text: &str, y: f64) {
    let (text_width, _) = painter.measure(text, 10);
    let width = (f64::from(text_width) + 18.0).min((layout.plot.w - 16.0).max(40.0));
    let rect = Rect {
        x: layout.plot.x + 8.0,
        y,
        w: width,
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

pub(crate) fn draw_volume_profile(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    view: &View,
    all: &[Bar],
    state: &AppState,
) {
    let prefs = state.chart_prefs.style.volume_profile;
    if prefs.enabled && prefs.range == VolumeProfileRangeMode::Fixed && !replay_blocked(state) {
        if let Some(fixed) = state.viewport.volume_profile.fixed {
            draw_time_marker(
                cr,
                all,
                layout,
                state,
                fixed.start,
                theme::rgb(Token::Accent),
            );
            draw_time_marker(cr, all, layout, state, fixed.end, theme::rgb(Token::Accent));
        }
    }
    if let Some(anchor) = state.viewport.volume_profile.anchor {
        draw_time_marker(
            cr,
            all,
            layout,
            state,
            anchor,
            theme::rgb(Token::AccentBright),
        );
    }

    if let Some(profile) = calculate(state, all, view.start, view.data_len, layout.lo, layout.hi) {
        draw_histogram(cr, layout, &profile, state);
        draw_levels(cr, painter, layout, &profile);
    }

    let badge_y = layout.plot.y
        + 8.0
        + if state.replay.session.is_some() || state.replay.armed {
            32.0
        } else {
            0.0
        };
    if state.viewport.volume_profile.armed {
        let text = if state.viewport.volume_profile.anchor.is_some() {
            "VP · SELECT SECOND BAR"
        } else {
            "VP · SELECT FIRST BAR"
        };
        draw_badge(cr, painter, layout, text, badge_y);
    } else if prefs.enabled
        && prefs.range == VolumeProfileRangeMode::Fixed
        && state.viewport.volume_profile.fixed.is_none()
    {
        draw_badge(cr, painter, layout, "VP · CHOOSE FIXED RANGE", badge_y);
    } else if prefs.enabled && replay_blocked(state) {
        draw_badge(cr, painter, layout, "VP · OUTSIDE REPLAY", badge_y);
    }
}

pub(crate) fn crosshair_line(
    state: &AppState,
    all: &[Bar],
    view: &View,
    layout: &ChartLayout,
    price: f64,
) -> Option<String> {
    let profile = calculate(state, all, view.start, view.data_len, layout.lo, layout.hi)?;
    let row = profile.row_at_price(price)?;
    let volume = alpa_chart::format_volume(row.volume.round() as u64);
    let percent = row.volume / profile.total_volume * 100.0;
    if state.chart_prefs.style.volume_profile.split {
        Some(format!(
            "VP {} · {percent:.1}% · U {} / D {}",
            volume,
            alpa_chart::format_volume(row.up_volume.round() as u64),
            alpa_chart::format_volume(row.down_volume.round() as u64)
        ))
    } else {
        Some(format!("VP {volume} · {percent:.1}%"))
    }
}
