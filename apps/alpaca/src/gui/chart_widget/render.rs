//! Candles, grid, axes, and shared paint helpers.

use super::{
    apply_grid_dash, bg, chart_view_with_presentation, clear_dash, cross, dim, down,
    draw_backgrounds, draw_candles, draw_close_series, draw_crosshair, draw_drawing_badge,
    draw_drawings, draw_feedback, draw_indicator_series, draw_measure, draw_volume, grid,
    hover_slot, money, overlay_legend_height, pane_stack_for, panel, request_frames, up, Align,
    Canvas, ChartLayout, Painter, Rect, SeriesView, View,
};
use crate::gui::AppState;
use alpa_chart::format_price;
use alpa_domain::{OrderType, Timeframe};
use gtk4::cairo;
use gtk4::DrawingArea;

use crate::gui::chart_series::{presentation, series};
use crate::gui::chart_style::GridStyle;
use crate::gui::theme;
use alpa_domain::Market;
use alpa_theme::Token;

pub(crate) fn draw(
    area: &DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
    state: &AppState,
) {
    fill(
        cr,
        Rect {
            x: 0.0,
            y: 0.0,
            w: width,
            h: height,
        },
        bg(),
    );
    fill(
        cr,
        Rect {
            x: 10.0,
            y: 26.0,
            w: (width - 86.0).max(10.0),
            h: (height - 52.0).max(10.0),
        },
        panel(),
    );

    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key).unwrap_or(&[]);

    if all.is_empty() {
        let painter = Painter::new(area);
        let message = if state.loading {
            "Loading…".to_string()
        } else {
            "No data".to_string()
        };
        painter.text(
            cr,
            width / 2.0,
            height / 2.0 - 8.0,
            &message,
            dim(),
            14,
            Align::Center,
        );
        if !state.selection.symbol.is_empty() {
            painter.text(
                cr,
                width / 2.0,
                height / 2.0 + 14.0,
                &format!(
                    "{} · {}",
                    state.selection.symbol,
                    state.selection.timeframe.as_api()
                ),
                dim(),
                11,
                Align::Center,
            );
        }
        return;
    }

    {
        let mut last = state.chart_prefs.last_draw_key.borrow_mut();
        let changed = last.as_ref() != Some(&key);
        if changed {
            *last = Some(key.clone());
        }
        drop(last);
        if changed && state.settings.motion.series_fade {
            *state.chart_prefs.series_fade.borrow_mut() = Some(crate::gui::motion::SeriesFade {
                started: std::time::Instant::now(),
            });
            request_frames();
        }
    }

    let presentation = presentation(state.chart_prefs.style.candle, all);
    let Some((view, layout)) =
        chart_view_with_presentation(state, all, presentation.as_ref(), width, height)
    else {
        return;
    };
    let bars = &all[view.start..view.start + view.data_len];

    let stack = pane_stack_for(state, width, height);
    let painter = Painter::new(area);

    draw_backgrounds(cr, &stack);
    draw_session_bands(cr, &layout, stack.bottom());
    draw_grid(
        cr,
        &painter,
        &layout,
        stack.bottom(),
        if stack.is_empty() {
            layout.volume.bottom() + 14.0
        } else {
            height - 8.0
        },
        state.chart_prefs.style.grid,
    );
    let fade = state
        .chart_prefs
        .series_fade
        .borrow()
        .as_ref()
        .map(|fade| fade.alpha(std::time::Instant::now()))
        .unwrap_or(1.0);
    let fading = fade < 0.999;
    if fading {
        cr.push_group();
    }
    if state.chart_prefs.style.candle.is_close_series() {
        draw_close_series(cr, &layout, bars, state.chart_prefs.style);
    } else {
        draw_candles(cr, &layout, state.chart_prefs.style);
    }
    if view.data_len > 0 {
        draw_indicator_series(
            Canvas {
                cr,
                painter: &painter,
            },
            SeriesView {
                layout: &layout,
                start: view.start,
                data_len: view.data_len,
                pad_start: layout.pad_start,
            },
            &stack,
            all,
            state,
            hover_index(state, &layout, &stack, &view, all),
        );
    }
    draw_last_price(cr, &painter, &layout, all, state);
    draw_position_levels(cr, &painter, &layout, state);
    draw_drawings(cr, &painter, &layout, all, state);
    draw_drawing_badge(cr, &painter, &layout, state);
    // Earnings markers sit under the crosshair and the volume overlay so the
    // dashed line never hides candle bodies.
    super::events::draw_earnings_markers(cr, &painter, &layout, bars, view.start, state);
    // Volume bars sit above the full-height price layers without a backdrop.
    // Crosshair, measure, and feedback are painted afterwards for readability.
    draw_volume(cr, &layout, state.chart_prefs.style);
    super::volume_profile::draw_volume_profile(cr, &painter, &layout, &view, all, state);
    // Badges sit above the volume columns but below the crosshair.
    super::events::draw_event_badges(cr, &painter, &layout, bars, view.start, state);
    if fading {
        let _ = cr.pop_group_to_source();
        let _ = cr.paint_with_alpha(fade);
    }

    if let Some((mouse_x, mouse_y)) = state.viewport.hover {
        if let Some(hover) = hover_slot(state, &layout, &stack, &view, all) {
            draw_crosshair(
                cr,
                &painter,
                &layout,
                bars,
                all,
                presentation.as_ref(),
                &view,
                &hover,
                state,
                mouse_x,
                mouse_y,
                stack.bottom(),
                overlay_legend_height(state),
            );
        }
    }

    draw_measure(cr, &painter, &layout, all, state);
    draw_feedback(cr, &painter, &layout, state, presentation.as_ref(), &view);
}

pub(crate) fn draw_session_bands(cr: &cairo::Context, layout: &ChartLayout, bottom: f64) {
    for band in &layout.session_bands {
        let color = match band.session {
            alpa_chart::MarketSession::PreMarket => theme::rgb(Token::SessionPre),
            alpa_chart::MarketSession::AfterHours => theme::rgb(Token::SessionPost),
            _ => continue,
        };
        fill_alpha(
            cr,
            Rect {
                h: (bottom - band.rect.y).max(band.rect.h),
                ..band.rect
            },
            color,
            0.055,
        );
    }
    for marker in &layout.session_markers {
        line(
            cr,
            marker.x,
            layout.plot.y,
            marker.x,
            bottom,
            theme::rgb(Token::BorderStrong),
            1.0,
        );
    }
}

/// Places a session marker label only when it clears the previous label and
/// stays inside the plot. Lines and bands are still drawn for every marker.
pub(super) fn marker_label_x(
    marker_x: f64,
    width: f64,
    plot: &Rect,
    previous_right: f64,
) -> Option<f64> {
    let x = (marker_x + 3.0).max(plot.x + 3.0);
    if x < previous_right + 6.0 || x + width > plot.right() + 0.5 {
        return None;
    }
    Some(x)
}

/// Minimum gap between two clock labels on the x axis.
const CLOCK_LABEL_GAP: f64 = 6.0;

/// One clock tick measured for label placement.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClockLabelTick {
    /// Tick centre, in the same space as the plot.
    pub x: f64,
    /// Measured label width.
    pub width: f64,
    /// Whether a session or day break shares this boundary.
    pub on_break: bool,
}

/// Resolve a clock label against the plot edges.
fn clock_label_box(tick: &ClockLabelTick, plot: &Rect) -> Option<(f64, f64, Align)> {
    let half = tick.width / 2.0;
    let (x, align, left) = if tick.x - half < plot.x {
        (plot.x, Align::Left, plot.x)
    } else if tick.x + half > plot.right() {
        (plot.right(), Align::Right, plot.right() - tick.width)
    } else {
        (tick.x, Align::Center, tick.x - half)
    };
    let right = left + tick.width;
    if left < plot.x - 0.5 || right > plot.right() + 0.5 {
        return None;
    }
    Some((x, left, align))
}

/// Place the clock labels so they never overlap.
///
/// Session and day breaks are placed first: at a tight zoom the last bar of
/// one session and the next open are one slot apart, so their labels merge
/// into one unreadable blob. Keeping the break readable leaves a clean axis
/// and the grid lines still mark both boundaries.
pub(super) fn place_clock_labels(
    ticks: &[ClockLabelTick],
    plot: &Rect,
) -> Vec<Option<(f64, Align)>> {
    let boxes: Vec<_> = ticks
        .iter()
        .map(|tick| clock_label_box(tick, plot))
        .collect();
    let mut placed = vec![None; ticks.len()];
    let mut occupied: Vec<(f64, f64)> = Vec::new();
    for on_break in [true, false] {
        for (index, tick) in ticks.iter().enumerate() {
            if tick.on_break != on_break {
                continue;
            }
            let Some((x, left, align)) = boxes[index] else {
                continue;
            };
            let right = left + tick.width;
            let collides = occupied.iter().any(|&(other_left, other_right)| {
                left < other_right + CLOCK_LABEL_GAP && other_left < right + CLOCK_LABEL_GAP
            });
            if collides {
                continue;
            }
            occupied.push((left, right));
            placed[index] = Some((x, align));
        }
    }
    placed
}

pub(crate) fn draw_grid(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bottom: f64,
    label_y: f64,
    grid_style: GridStyle,
) {
    let mut previous_label_right = f64::NEG_INFINITY;
    for marker in &layout.session_markers {
        let (label_width, _) = painter.measure(&marker.label, 9);
        let width = f64::from(label_width);
        let Some(x) = marker_label_x(marker.x, width, &layout.plot, previous_label_right) else {
            continue;
        };
        painter.text(
            cr,
            x,
            layout.plot.y - 9.0,
            &marker.label,
            dim(),
            9,
            Align::Left,
        );
        previous_label_right = x + width;
    }
    apply_grid_dash(cr, grid_style);
    for tick in &layout.price_ticks {
        line(
            cr,
            layout.plot.x,
            tick.y,
            layout.plot.right(),
            tick.y,
            grid(),
            1.0,
        );
        painter.text(
            cr,
            layout.plot.right() + 8.0,
            tick.y,
            &format_price(tick.price),
            dim(),
            10,
            Align::Left,
        );
    }

    let clock_ticks: Vec<_> = layout
        .time_ticks
        .iter()
        .map(|tick| {
            let (label_width, _) = painter.measure(&tick.label, 10);
            ClockLabelTick {
                x: tick.x,
                width: f64::from(label_width),
                on_break: tick_on_session_break(tick.x, &layout.session_markers, layout.slot),
            }
        })
        .collect();
    let labels = place_clock_labels(&clock_ticks, &layout.plot);
    for ((tick, spec), label) in layout.time_ticks.iter().zip(&clock_ticks).zip(labels) {
        // Clock ticks and break markers share the bar boundary. When they
        // coincide, the stronger break line stands in for the grid line, but
        // the axis label stays so wide day steps keep a labelled x axis.
        if !spec.on_break {
            line(cr, tick.x, layout.plot.y, tick.x, bottom, grid(), 1.0);
        }
        // A label that would collide with a break or an already placed
        // neighbour is dropped; its grid line still marks the boundary.
        if let Some((label_x, align)) = label {
            painter.text(cr, label_x, label_y, &tick.label, dim(), 10, align);
        }
    }

    clear_dash(cr);
}

/// Whether a time tick sits on the same bar boundary as a session or day
/// break, where the stronger break line replaces the grid line.
pub(crate) fn tick_on_session_break(
    x: f64,
    markers: &[alpa_chart::SessionMarker],
    slot: f64,
) -> bool {
    slot > 0.0
        && markers
            .iter()
            .any(|marker| (marker.x - x).abs() < 0.5_f64.min(slot * 0.05))
}

fn hover_index(
    state: &AppState,
    layout: &ChartLayout,
    stack: &alpa_chart::PaneStack,
    view: &View,
    all: &[alpa_domain::Bar],
) -> Option<usize> {
    hover_slot(state, layout, stack, view, all).and_then(|hover| hover.bar)
}

pub(crate) fn draw_last_price(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    state: &AppState,
) {
    // The newest bar, not the right edge of the view: scrolling back must not
    // turn an old candle's close into the live-price line.
    let Some(last) = bars.last() else {
        return;
    };
    let close = alpa_chart::to_f64(last.close);
    let phase = current_phase(state);
    let session = market_session(phase);
    let extended_price = extended_live_price(state, last);
    let extended_line = extended_price.is_some();
    let price = extended_price.unwrap_or(close);
    let y = layout.price_to_y(price);
    // The two reference lines are independent: a live extended price outside
    // the view must not hide the fixed chart close.
    if y >= layout.plot.y && y <= layout.plot.bottom() {
        draw_price_tag(
            cr,
            painter,
            layout,
            last,
            state,
            session,
            extended_line,
            price,
            y,
        );
    }
    if let Some(fixed) = fixed_close_line(extended_price, close) {
        draw_level(
            cr,
            painter,
            layout,
            fixed,
            theme::rgb(Token::Muted),
            &format!("CLOSE {}", format_price(fixed)),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_price_tag(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    last: &alpa_domain::Bar,
    state: &AppState,
    session: alpa_chart::MarketSession,
    extended_line: bool,
    price: f64,
    y: f64,
) {
    let (color, foreground, label) = if extended_line {
        let color = if session == alpa_chart::MarketSession::PreMarket {
            theme::rgb(Token::SessionPre)
        } else {
            theme::rgb(Token::SessionPost)
        };
        (color, theme::rgb(Token::OnAccent), format_price(price))
    } else {
        let rising = alpa_chart::to_f64(last.close) >= alpa_chart::to_f64(last.open);
        (
            if rising { up() } else { down() },
            (1.0, 1.0, 1.0),
            format_price(price),
        )
    };

    cr.set_dash(&[4.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, color, 1.0);
    cr.set_dash(&[], 0.0);

    let countdown = state
        .replay
        .session
        .is_none()
        .then(|| candle_countdown(state));
    tag_with_note(
        cr,
        painter,
        layout.plot.right() + 2.0,
        y,
        &label,
        countdown.as_deref(),
        color,
        foreground,
    );
}

/// Time remaining in the candle period shown on the live price tag.
fn candle_countdown(state: &AppState) -> String {
    let is_crypto = Market::from_symbol(&state.selection.symbol).is_crypto();
    let remaining =
        alpa_chart::time_until_bucket_end(chrono::Utc::now(), state.selection.timeframe, is_crypto);
    format!("{} left", alpa_chart::format_measure_duration(remaining))
}

fn current_phase(state: &AppState) -> crate::gui::QuotePhase {
    crate::gui::app::quote_phase(state.core.clock, chrono::Utc::now())
}

fn market_session(phase: crate::gui::QuotePhase) -> alpa_chart::MarketSession {
    match phase {
        crate::gui::QuotePhase::Regular => alpa_chart::MarketSession::Regular,
        crate::gui::QuotePhase::PreMarket => alpa_chart::MarketSession::PreMarket,
        crate::gui::QuotePhase::AfterHours => alpa_chart::MarketSession::AfterHours,
        crate::gui::QuotePhase::Closed => alpa_chart::MarketSession::Closed,
    }
}

/// Live extended-hours price that should be visible on the chart, if any.
pub(super) fn extended_live_price(state: &AppState, latest: &alpa_domain::Bar) -> Option<f64> {
    if state.replay.session.is_some() {
        return None;
    }
    let close = alpa_chart::to_f64(latest.close);
    let phase = current_phase(state);
    if !matches!(
        phase,
        crate::gui::QuotePhase::PreMarket
            | crate::gui::QuotePhase::AfterHours
            | crate::gui::QuotePhase::Closed
    ) {
        return None;
    }
    let quote = state.series.quotes.get(&state.selection.symbol)?;
    quote.extended?;
    let live = alpa_chart::to_f64(quote.display_price(phase));
    extended_price_line(
        state.chart_prefs.extended_hours,
        state.selection.timeframe,
        market_session(phase),
        Some(live),
        close,
    )
}

/// Price for the dashed extended-hours line, when the chart cannot show it.
pub(super) fn extended_price_line(
    extended_hours: bool,
    timeframe: Timeframe,
    session: alpa_chart::MarketSession,
    quote: Option<f64>,
    close: f64,
) -> Option<f64> {
    if !matches!(
        session,
        alpa_chart::MarketSession::PreMarket
            | alpa_chart::MarketSession::AfterHours
            | alpa_chart::MarketSession::Closed
    ) {
        return None;
    }
    if extended_hours && timeframe != Timeframe::Day1 {
        return None;
    }
    Some(quote.unwrap_or(close))
}

/// Last chart close shown as a fixed reference below an extended price line.
pub(super) fn fixed_close_line(extended: Option<f64>, close: f64) -> Option<f64> {
    let extended = extended?;
    ((extended - close).abs() > 1e-9).then_some(close)
}

pub(crate) fn draw_position_levels(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    state: &AppState,
) {
    if !state.account.positions_visible || state.replay.session.is_some() {
        return;
    }
    let symbol = state.selection.symbol.as_str();
    if let Some(position) = state
        .account
        .positions
        .iter()
        .find(|position| position.symbol.as_str() == symbol)
    {
        if let Some(entry) = position.avg_entry_price {
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(entry),
                cross(),
                &format!(
                    "{} {} @ {}",
                    if position.is_short() { "SHORT" } else { "LONG" },
                    position.qty.normalize(),
                    money(alpa_chart::to_f64(entry))
                ),
            );
        }
    }
    for order in state
        .account
        .orders
        .iter()
        .filter(|order| order.symbol.as_str() == symbol)
    {
        if let Some(stop) = order.stop_price {
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(stop),
                down(),
                &format!("STOP {}", money(alpa_chart::to_f64(stop))),
            );
        }
        if let Some(limit) = order.limit_price {
            let color = if order.order_type == OrderType::StopLimit {
                down()
            } else {
                up()
            };
            draw_level(
                cr,
                painter,
                layout,
                alpa_chart::to_f64(limit),
                color,
                &format!("LIMIT {}", money(alpa_chart::to_f64(limit))),
            );
        }
    }
}

pub(crate) fn draw_level(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    price: f64,
    color: (f64, f64, f64),
    label: &str,
) {
    let y = layout.price_to_y(price);
    if y < layout.plot.y || y > layout.plot.bottom() {
        return;
    }
    cr.set_dash(&[5.0, 4.0], 0.0);
    line(cr, layout.plot.x, y, layout.plot.right(), y, color, 1.0);
    cr.set_dash(&[], 0.0);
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

pub(crate) fn tag(
    cr: &cairo::Context,
    painter: &Painter,
    x: f64,
    y: f64,
    text: &str,
    background: (f64, f64, f64),
    foreground: (f64, f64, f64),
) {
    tag_with_note(cr, painter, x, y, text, None, background, foreground);
}

/// Price tag with an optional second line, used for the live candle countdown.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tag_with_note(
    cr: &cairo::Context,
    painter: &Painter,
    x: f64,
    y: f64,
    text: &str,
    note: Option<&str>,
    background: (f64, f64, f64),
    foreground: (f64, f64, f64),
) {
    let note = note.filter(|note| !note.is_empty());
    let height = if note.is_some() { 30.0 } else { 18.0 };
    fill(
        cr,
        Rect {
            x,
            y: y - height / 2.0,
            w: 72.0,
            h: height,
        },
        background,
    );
    let color = contrast_foreground(background, foreground);
    if let Some(note) = note {
        painter.text(cr, x + 6.0, y - 6.0, text, color, 10, Align::Left);
        painter.text(cr, x + 6.0, y + 8.0, note, color, 8, Align::Left);
    } else {
        painter.text(cr, x + 6.0, y, text, color, 10, Align::Left);
    }
}

pub(crate) fn contrast_foreground(
    background: (f64, f64, f64),
    fallback: (f64, f64, f64),
) -> (f64, f64, f64) {
    let luminance = 0.2126 * background.0 + 0.7152 * background.1 + 0.0722 * background.2;
    if luminance > 0.58 {
        (0.035, 0.055, 0.075)
    } else {
        fallback
    }
}

pub(crate) fn set_color(cr: &cairo::Context, color: (f64, f64, f64)) {
    cr.set_source_rgb(color.0, color.1, color.2);
}

pub(crate) fn fill(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64)) {
    set_color(cr, color);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

pub(crate) fn fill_alpha(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), alpha: f64) {
    cr.set_source_rgba(color.0, color.1, color.2, alpha);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.fill();
}

pub(crate) fn stroke(cr: &cairo::Context, rect: Rect, color: (f64, f64, f64), width: f64) {
    set_color(cr, color);
    cr.set_line_width(width);
    cr.rectangle(rect.x, rect.y, rect.w, rect.h);
    let _ = cr.stroke();
}

pub(crate) fn line(
    cr: &cairo::Context,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    color: (f64, f64, f64),
    width: f64,
) {
    set_color(cr, color);
    cr.set_line_width(width);
    cr.move_to(x1, y1);
    cr.line_to(x2, y2);
    let _ = cr.stroke();
}
