//! custom range.

use crate::gui::engine::Command;
use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::{chrome, components, AppState};
use alpa_client::ResolveOptions;
use alpa_domain::{EquityRange, IntradayReporting, PortfolioRange};
use chrono::{Datelike, NaiveDate};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Label, Orientation, ToggleButton};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn equity_reporting(extended_hours: bool) -> IntradayReporting {
    if extended_hours {
        IntradayReporting::ExtendedHours
    } else {
        IntradayReporting::MarketHours
    }
}

pub(crate) fn apply_custom_range(
    range: EquityRange,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    range_buttons: &[(PortfolioRange, ToggleButton)],
    custom_label: &Label,
) {
    {
        let mut state = state.borrow_mut();
        state.equity_view.range = range;
        state.account.equity = None;
        state.viewport.measure = None;
        state.account.benchmark = None;
        state.account.benchmark_loading = false;
        state.account.benchmark_error = None;
        state.equity_view.error = None;
        let visible = state.viewport.view == ui_state::ChartView::Equity;
        state.equity_view.loading = visible;
        let reporting = equity_reporting(state.equity_view.extended_hours);
        let benchmark = state.equity_view.benchmark;
        let _ = state.commands.try_send(Command::SetEquityView {
            visible,
            range,
            reporting,
            benchmark,
        });
    }
    for (_, button) in range_buttons {
        button.set_active(false);
    }
    custom_label.set_text(&range.description());
    custom_label.set_visible(true);
    persist(options, state);
}

pub(crate) fn calendar_for(date: NaiveDate) -> gtk4::Calendar {
    let calendar = gtk4::Calendar::new();
    if let Ok(datetime) = glib::DateTime::from_local(
        date.year(),
        date.month() as i32,
        date.day() as i32,
        0,
        0,
        0.0,
    ) {
        calendar.select_day(&datetime);
    }
    calendar
}

pub(crate) fn calendar_date(calendar: &gtk4::Calendar) -> Option<NaiveDate> {
    let date = calendar.date();
    NaiveDate::from_ymd_opt(date.year(), date.month() as u32, date.day_of_month() as u32)
}

pub(crate) fn open_custom_range(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    range_buttons: &[(PortfolioRange, ToggleButton)],
    custom_label: &Label,
) {
    let today = chrono::Utc::now().date_naive();
    let (start, end) = match state.borrow().equity_view.range {
        EquityRange::Custom { start, end } => (start, end),
        _ => (today - chrono::Duration::days(30), today),
    };

    let frame = chrome::dialog(parent, "Custom equity range", 680, 420, true, true, false);
    let dialog = frame.window.clone();

    let body = components::form_body();
    body.append(&components::dialog_title("Custom equity range"));

    let start_calendar = calendar_for(start);
    start_calendar.set_hexpand(true);
    let end_calendar = calendar_for(end);
    end_calendar.set_hexpand(true);

    let calendars = gtk4::Box::new(Orientation::Horizontal, 18);
    for (label, calendar) in [("Start", &start_calendar), ("End", &end_calendar)] {
        let column = gtk4::Box::new(Orientation::Vertical, 6);
        column.append(&components::label(label, "settings-section"));
        column.append(calendar);
        calendars.append(&column);
    }
    body.append(&calendars);

    let error = components::dialog_error();
    body.append(&error);

    let (actions, cancel, apply) =
        components::dialog_form_actions("Cancel", "Apply", components::ButtonTone::Primary);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        let st = state.clone();
        let options = options.clone();
        let buttons = range_buttons.to_vec();
        let label = custom_label.clone();
        let start_calendar = start_calendar.clone();
        let end_calendar = end_calendar.clone();
        let error = error.clone();
        apply.connect_clicked(move |_| {
            let Some(start) = calendar_date(&start_calendar) else {
                error.set_text("Choose a valid start date.");
                error.set_visible(true);
                return;
            };
            let Some(end) = calendar_date(&end_calendar) else {
                error.set_text("Choose a valid end date.");
                error.set_visible(true);
                return;
            };
            if start > end {
                error.set_text("Start date must be on or before end date.");
                error.set_visible(true);
                return;
            }
            if end > today {
                error.set_text("End date cannot be in the future.");
                error.set_visible(true);
                return;
            }
            let range = EquityRange::Custom { start, end };
            apply_custom_range(range, &st, &options, &buttons, &label);
            dialog.close();
        });
    }
    dialog.present();
}
