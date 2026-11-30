//! custom range.

use super::*;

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
        state.equity_range = range;
        state.equity = None;
        state.measure = None;
        state.benchmark = None;
        state.benchmark_loading = false;
        state.benchmark_error = None;
        state.equity_error = None;
        let visible = state.view == ui_state::ChartView::Equity;
        state.equity_loading = visible;
        let reporting = equity_reporting(state.equity_extended_hours);
        let benchmark = state.equity_benchmark;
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
    let (start, end) = match state.borrow().equity_range {
        EquityRange::Custom { start, end } => (start, end),
        _ => (today - chrono::Duration::days(30), today),
    };

    let frame = chrome::dialog(parent, "Custom equity range", 680, 420, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 12);
    body.set_margin_top(18);
    body.set_margin_bottom(18);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let title = Label::new(Some("Custom equity range"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let start_calendar = calendar_for(start);
    start_calendar.set_hexpand(true);
    let end_calendar = calendar_for(end);
    end_calendar.set_hexpand(true);

    let calendars = gtk4::Box::new(Orientation::Horizontal, 18);
    for (label, calendar) in [("Start", &start_calendar), ("End", &end_calendar)] {
        let column = gtk4::Box::new(Orientation::Vertical, 6);
        let heading = Label::new(Some(label));
        heading.add_css_class("settings-section");
        heading.set_xalign(0.0);
        column.append(&heading);
        column.append(calendar);
        calendars.append(&column);
    }
    body.append(&calendars);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_visible(false);
    body.append(&error);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let apply = Button::with_label("Apply");
    apply.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&apply);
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
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}
