//! Earnings, dividend, and split markers drawn over the price candles.

use super::*;
use crate::gui::chart_events::{labelled, marker_bar, MarkerKind};
use alpa_domain::Timeframe;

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
    let timeframe = state.timeframe;
    if !matches!(timeframe, Timeframe::Day1 | Timeframe::Week1) {
        return;
    }
    let Some(set) = state.chart_events.current(&state.selected) else {
        return;
    };
    let mut markers: Vec<(f64, MarkerKind, bool, String)> = Vec::new();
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
    if markers.is_empty() {
        return;
    }
    markers.sort_by(|left, right| left.0.total_cmp(&right.0));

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::chart_events::{ChartMarker, MarkerBody};
    use chrono::{NaiveDate, TimeZone, Utc};
    use rust_decimal::Decimal;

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
