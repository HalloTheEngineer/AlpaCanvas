//! Earnings, dividend, and split markers drawn over the price candles.
//!
//! Each event keeps its dashed line and quarter label, and gains a badge at
//! the foot of that line. The badge is clickable: it opens the figures behind
//! the event, or every event when a weekly candle or a narrow zoom groups more
//! than one into the same badge.

use super::{area_height, area_width, line, text, Align, Painter};
use crate::gui::chart_series::series;
use crate::gui::{theme, AppState};
use alpa_chart::ChartLayout;
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::gui::chart_events::{labelled, marker_bar, ChartMarker, MarkerKind};
use alpa_domain::Timeframe;
use chrono::{DateTime, Utc};
use std::cell::Cell;

/// Badge radius in logical pixels.
pub(crate) const BADGE_RADIUS: f64 = 8.0;
/// Badges closer than this are merged, so no two circles cover each other.
const BADGE_MERGE: f64 = 16.0;

thread_local! {
    /// The chart area, so a developer check can open a badge without guessing
    /// at pointer coordinates.
    static AREA: RefCell<Option<glib::WeakRef<gtk4::DrawingArea>>> = const { RefCell::new(None) };
    /// Badge count from the last paint, for the developer status snapshot.
    static PAINTED: Cell<usize> = const { Cell::new(0) };
    static POPOVER: RefCell<Option<gtk4::Popover>> = const { RefCell::new(None) };
}

/// Remember the chart drawing area for the badge developer actions.
pub(crate) fn register_area(area: &gtk4::DrawingArea) {
    AREA.with(|slot| {
        let weak = slot.borrow().clone().unwrap_or_default();
        weak.set(Some(area));
        *slot.borrow_mut() = Some(weak);
    });
}

/// One badge: a circle at the foot of the event's line, covering one or more
/// events that share the position.
#[derive(Clone, Debug)]
pub(crate) struct Badge {
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// Indices into the marker list the badge was built from.
    pub(crate) markers: Vec<usize>,
}

fn badge_y(layout: &ChartLayout) -> f64 {
    (layout.volume.bottom() - BADGE_RADIUS - 3.0).max(layout.plot.y + 40.0)
}

/// The letter drawn inside a badge.
fn glyph(kind: MarkerKind) -> &'static str {
    match kind {
        MarkerKind::Earnings => "E",
        MarkerKind::Dividend => "D",
        MarkerKind::Split => "S",
    }
}

/// Place the badges for the markers that fall inside the current view.
///
/// `bars` is the view slice and `start_index` the slice's first bar in the full
/// series, matching the line placement above. Markers that land within
/// `BADGE_MERGE` of the previous badge share it, which is what makes a weekly
/// candle's events and a zoomed-out cluster reachable with one click.
pub(crate) fn badge_positions(
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    start_index: usize,
    timeframe: Timeframe,
    markers: &[ChartMarker],
) -> Vec<Badge> {
    let mut placed: Vec<(f64, usize)> = Vec::new();
    for (index, marker) in markers.iter().enumerate() {
        let Some(local) = marker_bar(bars, timeframe, marker.date) else {
            continue;
        };
        let slot = (start_index + local) as f64 - layout.first_slot;
        if !(0.0..layout.bar_count as f64).contains(&slot) {
            continue;
        }
        placed.push((layout.slot_center_x_f(slot), index));
    }
    placed.sort_by(|left, right| left.0.total_cmp(&right.0));
    let y = badge_y(layout);
    let mut badges: Vec<Badge> = Vec::new();
    for (x, index) in placed {
        match badges.last_mut() {
            Some(last) if x - last.x < BADGE_MERGE => last.markers.push(index),
            _ => badges.push(Badge {
                x,
                y,
                markers: vec![index],
            }),
        }
    }
    badges
}

/// An earnings marker is accent once reported and warning while scheduled; a
/// dividend and a split each keep a distinct colour.
fn marker_color(kind: MarkerKind, reported: bool) -> (f64, f64, f64) {
    match kind {
        MarkerKind::Earnings if reported => theme::rgb(Token::Accent),
        MarkerKind::Earnings => theme::rgb(Token::Warning),
        MarkerKind::Dividend => theme::rgb(Token::SessionPost),
        MarkerKind::Split => theme::rgb(Token::AccentBright),
    }
}

fn marker_timeframe(state: &AppState) -> bool {
    matches!(
        state.selection.timeframe,
        Timeframe::Day1 | Timeframe::Week1
    )
}

/// Every marker inside the view, with its x and the figures it draws.
fn placed_markers(
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    start_index: usize,
    state: &AppState,
) -> Vec<(f64, MarkerKind, bool, String)> {
    let timeframe = state.selection.timeframe;
    let Some(set) = state.chart_events.current(&state.selection.symbol) else {
        return Vec::new();
    };
    let mut markers = Vec::new();
    for marker in &set.markers {
        let Some(local) = marker_bar(bars, timeframe, marker.date) else {
            continue;
        };
        let slot = (start_index + local) as f64 - layout.first_slot;
        if !(0.0..layout.bar_count as f64).contains(&slot) {
            continue;
        }
        markers.push((
            layout.slot_center_x_f(slot),
            marker.kind(),
            marker.reported(),
            marker.short_label(),
        ));
    }
    markers.sort_by(|left, right| left.0.total_cmp(&right.0));
    markers
}

/// Draw a dashed line and a quarter label on the bar that carries each
/// reported or scheduled earnings date. Markers are display-only.
pub(crate) fn draw_earnings_markers(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    start_index: usize,
    state: &AppState,
) {
    if !marker_timeframe(state) {
        return;
    }
    let markers = placed_markers(layout, bars, start_index, state);
    if markers.is_empty() {
        return;
    }

    for (x, kind, reported, _) in &markers {
        let color = marker_color(*kind, *reported);
        cr.set_dash(&[2.0, 4.0], 0.0);
        line(
            cr,
            *x,
            layout.plot.y + 12.0,
            *x,
            layout.volume.bottom() - 1.0,
            color,
            1.0,
        );
        cr.set_dash(&[], 0.0);
    }

    let xs: Vec<f64> = markers.iter().map(|marker| marker.0).collect();
    for index in labelled(&xs, 14.0) {
        let (x, kind, _, label) = &markers[index];
        let color = match kind {
            MarkerKind::Earnings => text(),
            MarkerKind::Dividend => theme::rgb(Token::SessionPost),
            MarkerKind::Split => theme::rgb(Token::AccentBright),
        };
        let label_x = x.clamp(layout.plot.x + 10.0, layout.plot.right() - 10.0);
        painter.text(
            cr,
            label_x,
            layout.plot.y + 9.0,
            label,
            color,
            9,
            Align::Center,
        );
    }
}

/// The event badges. Painted after the volume bars so a badge is never hidden
/// behind a candle or its volume column.
pub(crate) fn draw_event_badges(
    cr: &cairo::Context,
    painter: &Painter,
    layout: &ChartLayout,
    bars: &[alpa_domain::Bar],
    start_index: usize,
    state: &AppState,
) {
    if !marker_timeframe(state) {
        PAINTED.with(|painted| painted.set(0));
        return;
    }
    let Some(set) = state.chart_events.current(&state.selection.symbol) else {
        PAINTED.with(|painted| painted.set(0));
        return;
    };
    let badges = badge_positions(
        layout,
        bars,
        start_index,
        state.selection.timeframe,
        &set.markers,
    );
    PAINTED.with(|painted| painted.set(badges.len()));
    for badge in badges {
        let marker = &set.markers[badge.markers[0]];
        let label = if badge.markers.len() > 1 {
            "+"
        } else {
            glyph(marker.kind())
        };
        draw_badge(
            cr,
            painter,
            badge.x,
            badge.y,
            marker_color(marker.kind(), marker.reported()),
            label,
        );
    }
}

/// A dark disc with a coloured ring and letter.
fn draw_badge(
    cr: &cairo::Context,
    painter: &Painter,
    x: f64,
    y: f64,
    color: (f64, f64, f64),
    glyph: &str,
) {
    let (red, green, blue) = color;
    let (bg_red, bg_green, bg_blue) = theme::rgb(Token::ChartBg);
    // A fresh path per badge: cairo connects an arc to whatever current point
    // the previous label left behind, which would draw a line between badges.
    cr.new_path();
    cr.set_source_rgba(bg_red, bg_green, bg_blue, 0.94);
    cr.arc(x, y, BADGE_RADIUS, 0.0, std::f64::consts::TAU);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(red, green, blue, 1.0);
    cr.set_line_width(1.8);
    let _ = cr.stroke();
    cr.new_path();
    painter.text_ink_centered(cr, x, y, glyph, color, 9);
    cr.new_path();
}

/// The badges on the current chart, with the event set they came from.
fn current_badges(
    state: &AppState,
    width: f64,
    height: f64,
) -> Option<(Vec<Badge>, DateTime<Utc>)> {
    if !marker_timeframe(state) {
        return None;
    }
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    let all = series(state, &key)?;
    let (view, layout) = super::geometry::chart_view(state, all, width, height)?;
    let set = state.chart_events.current(&state.selection.symbol)?;
    let bars = all.get(view.start..view.start + view.data_len)?;
    let badges = badge_positions(
        &layout,
        bars,
        view.start,
        state.selection.timeframe,
        &set.markers,
    );
    Some((badges, set.fetched_at))
}

fn hit(badge: &Badge, x: f64, y: f64) -> bool {
    (badge.x - x).abs() <= BADGE_RADIUS + 4.0 && (badge.y - y).abs() <= BADGE_RADIUS + 4.0
}

/// The events behind one badge, with the observation time for the detail.
fn badge_markers(
    state: &AppState,
    badge: &Badge,
    fetched_at: DateTime<Utc>,
) -> (Vec<ChartMarker>, DateTime<Utc>) {
    let markers = state
        .chart_events
        .current(&state.selection.symbol)
        .map(|set| {
            badge
                .markers
                .iter()
                .filter_map(|index| set.markers.get(*index).cloned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    (markers, fetched_at)
}

/// The event's figures with its name in bold, so the first line reads as a
/// title without repeating it below.
fn detail_markup(marker: &ChartMarker, fetched_at: DateTime<Utc>) -> String {
    let detail = marker.detail(fetched_at);
    let (head, tail) = match detail.split_once(" · ") {
        Some((head, tail)) => (head, Some(tail)),
        None => (detail.as_str(), None),
    };
    let escaped = gtk4::glib::markup_escape_text(head);
    match tail {
        Some(tail) => format!(
            "<b>{escaped}</b> · {}",
            gtk4::glib::markup_escape_text(tail)
        ),
        None => format!("<b>{escaped}</b>"),
    }
}

fn show_popover(
    area: &gtk4::DrawingArea,
    markers: &[ChartMarker],
    fetched_at: DateTime<Utc>,
    x: f64,
    y: f64,
) {
    if markers.is_empty() {
        return;
    }
    let popover = gtk4::Popover::new();
    popover.set_parent(area);
    popover.add_css_class("context-menu");
    popover.add_css_class("chart-event-popover");
    popover.set_has_arrow(true);
    // The badge is near the bottom of the chart, so the details open upward.
    popover.set_position(gtk4::PositionType::Top);
    let body = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
    body.set_margin_top(8);
    body.set_margin_bottom(8);
    body.set_margin_start(10);
    body.set_margin_end(10);
    for marker in markers {
        let text = detail_markup(marker, fetched_at);
        let label = gtk4::Label::new(None);
        label.set_markup(&text);
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_max_width_chars(38);
        label.add_css_class("chart-event-detail");
        body.append(&label);
    }
    popover.set_child(Some(&body));
    popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(
        x.round() as i32,
        y.round() as i32,
        1,
        1,
    )));
    popover.popup();
    // One popover at a time; replacing it drops the previous one.
    POPOVER.with(|slot| *slot.borrow_mut() = Some(popover));
}

/// Open the badge under the pointer, if the click landed on one.
pub(crate) fn badge_click(
    state: &Rc<RefCell<AppState>>,
    area: &gtk4::DrawingArea,
    x: f64,
    y: f64,
) -> bool {
    // The drawing scales its context, so hit testing works in the same
    // logical coordinates the badges were placed in.
    let width = area_width(area);
    let height = area_height(area);
    let shown = {
        let state = state.borrow();
        let Some((badges, fetched_at)) = current_badges(&state, width, height) else {
            return false;
        };
        let Some(badge) = badges.iter().find(|badge| hit(badge, x, y)) else {
            return false;
        };
        let (markers, fetched_at) = badge_markers(&state, badge, fetched_at);
        (markers, fetched_at, badge.x, badge.y)
    };
    let scale = theme::ui_factor();
    show_popover(area, &shown.0, shown.1, shown.2 * scale, shown.3 * scale);
    true
}

/// Developer action: click the badge at `index` without pointer input.
///
/// It runs the same hit test as a real click, so the check covers the geometry
/// and the popover together.
pub(crate) fn dev_open_badge(state: &Rc<RefCell<AppState>>, index: usize) -> bool {
    let Some(area) = AREA.with(|slot| slot.borrow().as_ref().and_then(glib::WeakRef::upgrade))
    else {
        return false;
    };
    let width = area_width(&area);
    let height = area_height(&area);
    let center = {
        let state = state.borrow();
        let Some((badges, _)) = current_badges(&state, width, height) else {
            return false;
        };
        badges.get(index).map(|badge| (badge.x, badge.y))
    };
    let Some((x, y)) = center else {
        return false;
    };
    badge_click(state, &area, x, y)
}

/// Close an open badge detail popover.
pub(crate) fn close_popover() {
    POPOVER.with(|slot| {
        if let Some(popover) = slot.borrow().as_ref() {
            popover.popdown();
        }
    });
}

/// Window-relative widget coordinates for a real pointer interaction.
pub(crate) fn badge_centers(state: &AppState) -> Option<Vec<[f64; 2]>> {
    let area = AREA.with(|slot| slot.borrow().as_ref().and_then(glib::WeakRef::upgrade))?;
    let window = area.root().and_downcast::<gtk4::Window>()?;
    let origin = area.compute_bounds(&window)?;
    let (badges, _) = current_badges(state, area_width(&area), area_height(&area))?;
    let scale = theme::ui_factor();
    Some(
        badges
            .iter()
            .map(|badge| {
                [
                    f64::from(origin.x()) + badge.x * scale,
                    f64::from(origin.y()) + badge.y * scale,
                ]
            })
            .collect(),
    )
}

/// Badges in the last paint, for the developer status snapshot.
pub(crate) fn badge_count() -> usize {
    PAINTED.with(Cell::get)
}

/// Whether a badge detail popover is open.
pub(crate) fn popover_open() -> bool {
    POPOVER.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(gtk4::prelude::WidgetExt::is_visible)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::chart_events::{ChartMarker, MarkerBody};
    use chrono::{NaiveDate, TimeZone, Utc};
    use rust_decimal::Decimal;

    fn weekly_layout(bars: &[alpa_domain::Bar]) -> ChartLayout {
        alpa_chart::layout(bars, 900.0, 600.0, Timeframe::Week1)
    }

    #[test]
    fn badges_merge_events_that_share_a_weekly_candle() {
        let bars = vec![bar("2026-10-26"), bar("2026-11-02"), bar("2026-11-09")];
        let layout = weekly_layout(&bars);
        let markers = vec![
            event_on("2026-11-03"),
            ChartMarker {
                id: "split-fixture".to_string(),
                date: "2026-11-05".parse().unwrap(),
                body: MarkerBody::Split {
                    ratio: Some("4:1".to_string()),
                    announced: None,
                },
            },
        ];
        let badges = badge_positions(&layout, &bars, 0, Timeframe::Week1, &markers);
        assert_eq!(badges.len(), 1, "one week is one badge");
        assert_eq!(badges[0].markers, vec![0, 1], "both events stay reachable");
    }

    #[test]
    fn a_marker_without_a_visible_bar_gets_no_badge() {
        let bars = vec![bar("2026-10-26"), bar("2026-11-02")];
        let layout = weekly_layout(&bars);
        let markers = vec![event_on("2026-12-15")];
        assert!(badge_positions(&layout, &bars, 0, Timeframe::Week1, &markers).is_empty());
    }

    #[test]
    fn a_click_only_counts_inside_the_badge() {
        let badge = Badge {
            x: 100.0,
            y: 50.0,
            markers: vec![0],
        };
        assert!(hit(&badge, 100.0, 50.0));
        assert!(hit(&badge, 100.0 + BADGE_RADIUS + 3.0, 50.0));
        assert!(!hit(&badge, 100.0 + BADGE_RADIUS + 6.0, 50.0));
        assert!(!hit(&badge, 100.0, 50.0 + BADGE_RADIUS + 6.0));
    }

    fn bar(date: &str) -> alpa_domain::Bar {
        let date: NaiveDate = date.parse().unwrap();
        let time = Utc.from_utc_datetime(&date.and_hms_opt(20, 0, 0).unwrap());
        alpa_domain::Bar {
            time,
            open: Decimal::ONE,
            high: Decimal::ONE,
            low: Decimal::ONE,
            close: Decimal::ONE,
            volume: 0,
            trade_count: None,
            vwap: None,
        }
    }

    fn event_on(date: &str) -> ChartMarker {
        event(date)
    }

    fn event(date: &str) -> ChartMarker {
        ChartMarker {
            id: "earnings-fixture".to_string(),
            date: date.parse().unwrap(),
            body: MarkerBody::Earnings {
                fiscal_year: 2026,
                fiscal_quarter: 3,
                reported: true,
                actual_eps: Some(0.07),
            },
        }
    }

    #[test]
    fn a_daily_marker_only_lands_on_its_own_session() {
        let bars = vec![bar("2026-11-04"), bar("2026-11-05")];
        assert_eq!(
            marker_bar(&bars, Timeframe::Day1, "2026-11-05".parse().unwrap()),
            Some(1)
        );
        // A date with no session (a weekend release) is not attached to the
        // latest candle.
        assert!(marker_bar(&bars, Timeframe::Day1, "2026-11-07".parse().unwrap()).is_none());
    }

    #[test]
    fn a_weekly_marker_uses_its_own_week_either_stamp() {
        // Friday-stamped weeks and Monday-stamped weeks both resolve.
        let fridays = vec![bar("2026-10-30"), bar("2026-11-06"), bar("2026-11-13")];
        assert_eq!(
            marker_bar(&fridays, Timeframe::Week1, "2026-11-05".parse().unwrap()),
            Some(1)
        );
        let mondays = vec![bar("2026-10-26"), bar("2026-11-02"), bar("2026-11-09")];
        assert_eq!(
            marker_bar(&mondays, Timeframe::Week1, "2026-11-05".parse().unwrap()),
            Some(1)
        );
    }

    #[test]
    fn a_week_without_a_bar_does_not_borrow_its_neighbour() {
        // Monday 2026-11-02 with the 2026-11-02 week missing: the previous
        // Friday is only three days away and must not be used.
        let bars = vec![bar("2026-10-30"), bar("2026-11-13")];
        assert!(marker_bar(&bars, Timeframe::Week1, "2026-11-02".parse().unwrap()).is_none());
    }

    #[test]
    fn a_monday_event_does_not_land_on_the_previous_week() {
        let bars = vec![bar("2026-10-30"), bar("2026-11-02")];
        // Monday 2026-11-02 belongs to the week of 2026-11-02, not 10-26.
        assert_eq!(
            marker_bar(&bars, Timeframe::Week1, "2026-11-02".parse().unwrap()),
            Some(1)
        );
        // A Monday event whose own week has no bar falls through to nothing.
        let bars = vec![bar("2026-10-30")];
        assert!(marker_bar(&bars, Timeframe::Week1, "2026-11-02".parse().unwrap()).is_none());
    }

    #[test]
    fn a_weekly_hover_finds_the_marker_in_its_week() {
        let mut events = crate::gui::chart_events::ChartEvents::default();
        // The event is midweek; the bar is stamped at the end of that week.
        events.inject("AAPL", vec![event("2026-11-05")], Utc::now());
        let friday = bar("2026-11-06");
        let detail = events
            .event_for_bar("AAPL", Timeframe::Week1, &friday)
            .expect("weekly detail");
        assert!(detail.contains("FY2026 Q3"));
        assert!(detail.contains("05 Nov 2026"), "{detail}");
        // The following week has no event.
        let next = bar("2026-11-13");
        assert!(events
            .event_for_bar("AAPL", Timeframe::Week1, &next)
            .is_none());
    }

    #[test]
    fn intraday_charts_have_no_earnings_markers() {
        let bars = vec![bar("2026-11-05")];
        assert!(marker_bar(&bars, Timeframe::Hour1, "2026-11-05".parse().unwrap()).is_none());
    }

    #[test]
    fn hover_detail_names_the_quarter() {
        let mut events = crate::gui::chart_events::ChartEvents::default();
        events.inject("AAPL", vec![event("2026-11-05")], Utc::now());
        let bars = [bar("2026-11-05"), bar("2026-11-06")];
        let detail = events
            .event_for_bar("AAPL", Timeframe::Day1, &bars[0])
            .expect("detail");
        assert!(detail.contains("FY2026 Q3"));
        assert!(detail.contains("reported"));
        assert!(events
            .event_for_bar("AAPL", Timeframe::Day1, &bars[1])
            .is_none());
    }

    #[test]
    fn a_scheduled_marker_is_not_given_an_actual_result() {
        let scheduled = ChartMarker {
            date: "2027-02-24".parse().unwrap(),
            body: MarkerBody::Earnings {
                fiscal_year: 2026,
                fiscal_quarter: 4,
                reported: false,
                actual_eps: None,
            },
            ..event("2027-02-24")
        };
        let detail = scheduled.detail(Utc::now());
        assert!(detail.contains("scheduled"));
        assert!(!detail.contains("EPS"));
    }
}
