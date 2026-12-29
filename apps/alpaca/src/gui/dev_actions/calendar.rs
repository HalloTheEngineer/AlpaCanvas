//! Calendar actions and status for offline checks.

use super::{simple_action, string_action, with_handles};
use crate::gui::{calendar_dividends, calendar_splits};
use crate::gui::{calendar_us, tabs, watch_dividends, watch_earnings, AppState};
use gtk4::Application;

/// Both views as a viewer would read them: watchlist events derived from the
/// watchlist feeds, and the opt-in U.S. window with its coverage.
pub(super) fn status(state: &AppState) -> serde_json::Value {
    let now = chrono::Utc::now();
    let rows = crate::gui::calendar::entries(
        alpa_chart::et_date(now),
        now,
        &state.calendar.watch_earnings,
        &state.calendar.watch_dividends,
    );
    let us = &state.calendar.us;
    let (watchlist_painted, us_painted, splits_painted, dividends_painted) =
        crate::gui::calendar_ui::painted();
    serde_json::json!({
        "view": us.view.key(),
        "rows": rows.len(),
        // What the tab last drew, which only a repaint moves.
        "painted": {
            "watchlist": watchlist_painted,
            "us": us_painted,
            "splits": splits_painted,
            "dividends": dividends_painted,
            "view": crate::gui::calendar_ui::painted_view(),
        },
        // The buttons themselves, so a check reads the control and not state.
        "toggles": crate::gui::calendar_ui::toggle_active().map(
            |(watchlist, us, splits, dividends)| serde_json::json!({
                "watchlist": watchlist,
                "us": us,
                "splits": splits,
                "dividends": dividends,
            }),
        ),
        "first": rows.first().map(|row| serde_json::json!({
            "symbol": row.symbol,
            "date": row.date,
            "kind": row.kind.label(),
            "detail": row.detail,
            "stale": row.stale,
        })),
        // The watchlist feeds as they stand, so a failure is visible without
        // reading the panel's status text.
        "watchlist": {
            "loading": state.calendar.watch_earnings.loading || state.calendar.watch_dividends.loading,
            "earnings_error": state.calendar.watch_earnings.error,
            "dividends_error": state.calendar.watch_dividends.error,
            "split_error": state.calendar.watch_dividends.split_error,
            "splits": state.calendar.watch_dividends.splits.len(),
            "dividends": state.calendar.watch_dividends.next.len(),
        },
        "dividends": {
            "offset": state.calendar.dividends.offset,
            "date": state.calendar.dividends.date,
            "rows": state.calendar.dividends.rows.len(),
            "pages": state.calendar.dividends.pages,
            "complete": state.calendar.dividends.complete,
            "stop": state.calendar.dividends.stop,
            "skipped": state.calendar.dividends.skipped,
            "loading": state.calendar.dividends.loading,
            "error": state.calendar.dividends.error,
            "fetched_at": state.calendar.dividends.fetched_at,
            "first": state.calendar.dividends.rows.first().map(|row| serde_json::json!({
                "symbol": row.symbol,
                "listing": row.listing,
                "source": row.source,
                "exchange": row.exchange,
                "ex_date": row.ex_date,
                "amount": row.amount_label(),
                "pay_date": row.pay_date,
                "id": row.id,
            })),
        },
        "splits": {
            "range_days": state.calendar.splits.range_days,
            "rows": state.calendar.splits.rows.len(),
            "pages": state.calendar.splits.pages,
            "complete": state.calendar.splits.complete,
            "stop": state.calendar.splits.stop,
            "skipped": state.calendar.splits.skipped,
            "loading": state.calendar.splits.loading,
            "error": state.calendar.splits.error,
            "fetched_at": state.calendar.splits.fetched_at,
            "first": state.calendar.splits.rows.first().map(|row| serde_json::json!({
                "symbol": row.symbol,
                "listing": row.listing,
                "source": row.source,
                "exchange": row.exchange,
                "date": row.effective_date,
                "ratio": row.ratio_label(),
            })),
        },
        "us": {
            "view": us.view.key(),
            "range_days": us.range_days,
            "filter": us.filter,
            "rows": us.events.len(),
            "pages": us.pages,
            "complete": us.complete,
            "stop": us.stop,
            "skipped": us.skipped,
            "loading": us.loading,
            "error": us.error,
            "fetched_at": us.fetched_at,
            // The exact listing the first row names, so a check can prove the
            // window kept listing identity instead of collapsing to a symbol.
            "first": us.events.first().map(|row| serde_json::json!({
                "symbol": row.symbol,
                "listing": row.listing,
                "source": row.source,
                "exchange": row.exchange,
                "date": row.release_date,
                "range_end": row.release_end,
                "tentative": row.tentative(),
                "quarter": row.label(),
            })),
        },
    })
}

pub(super) fn install(app: &Application) {
    simple_action(app, "dev-open-calendar", || {
        tabs::open_calendar();
    });
    simple_action(app, "dev-calendar-refresh", || {
        with_handles(|handles| {
            // Copied out first: a borrow held across the request would panic
            // when the request takes its own.
            let view = handles.state.borrow().calendar.us.view;
            match view {
                crate::gui::calendar_us::CalendarView::Watchlist => {
                    watch_earnings::refresh_soon();
                    watch_dividends::request(&handles.state, true);
                }
                crate::gui::calendar_us::CalendarView::UnitedStates => {
                    calendar_us::request(&handles.state, true);
                }
                crate::gui::calendar_us::CalendarView::Splits => {
                    calendar_splits::request(&handles.state, true);
                }
                crate::gui::calendar_us::CalendarView::Dividends => {
                    calendar_dividends::request(&handles.state, true);
                }
            }
        });
    });
    // Empty both feeds without touching the network, so a delayed answer can
    // be watched repopulating the open tab.
    simple_action(app, "dev-calendar-clear", || {
        with_handles(|handles| {
            {
                let mut st = handles.state.borrow_mut();
                st.calendar.watch_earnings.next.clear();
                st.calendar.watch_dividends.next.clear();
                st.calendar.watch_dividends.splits.clear();
                st.calendar.watch_dividends.split_error = None;
            }
            watch_earnings::notify();
            watch_dividends::notify();
        });
    });
    string_action(app, "dev-calendar-view", |value| {
        let Some(view) = crate::gui::calendar_us::CalendarView::parse(value) else {
            return;
        };
        with_handles(move |handles| {
            handles.state.borrow_mut().calendar.us.select(view);
            // The tab repaints from the listener, so the switch is visible even
            // when this action does not open the tab itself.
            calendar_us::notify();
            match view {
                crate::gui::calendar_us::CalendarView::UnitedStates => {
                    calendar_us::request(&handles.state, false)
                }
                crate::gui::calendar_us::CalendarView::Splits => {
                    calendar_splits::request(&handles.state, false)
                }
                crate::gui::calendar_us::CalendarView::Dividends => {
                    calendar_dividends::request(&handles.state, false)
                }
                crate::gui::calendar_us::CalendarView::Watchlist => {}
            }
        });
    });
    // Windows the panel offers: 7, 14, or 30 days.
    string_action(app, "dev-calendar-day", |value| {
        let Ok(offset) = value.trim().parse::<u32>() else {
            return;
        };
        if !calendar_dividends::DAY_CHOICES.contains(&offset) {
            return;
        }
        with_handles(move |handles| {
            handles
                .state
                .borrow_mut()
                .calendar
                .dividends
                .set_offset(offset);
            calendar_us::notify();
            calendar_dividends::request(&handles.state, true);
        });
    });
    string_action(app, "dev-calendar-filter", |value| {
        with_handles(move |handles| {
            handles.state.borrow_mut().calendar.us.filter = value.trim().to_string();
            calendar_us::notify();
        });
    });
    string_action(app, "dev-calendar-range", |value| {
        let Ok(days) = value.trim().parse::<u32>() else {
            return;
        };
        if !calendar_us::RANGE_CHOICES.contains(&days) {
            return;
        }
        with_handles(move |handles| {
            let view = handles.state.borrow().calendar.us.view;
            if view == crate::gui::calendar_us::CalendarView::Splits {
                handles.state.borrow_mut().calendar.splits.set_range(days);
                calendar_us::notify();
                calendar_splits::request(&handles.state, true);
            } else {
                handles.state.borrow_mut().calendar.us.set_range(days);
                calendar_us::notify();
                calendar_us::request(&handles.state, true);
            }
        });
    });
}
