//! The Calendar tab: watchlist events in one date order, plus an opt-in
//! U.S.-wide earnings window.
//!
//! Display-only by construction. Rows may be activated into the chart, but
//! nothing here writes a quote, an alert, a score, or a valuation.

use super::calendar;
use super::calendar_dividends;
use super::calendar_rows::{DividendRow, SplitRow, UsRow};
use super::calendar_splits;
use super::calendar_tables::{
    dividend_factory, split_factory, us_factory, DIVIDEND_COLUMNS, SPLIT_COLUMNS, US_COLUMNS,
};
use super::calendar_us::{self, CalendarView};
use super::search::SearchActivation;
use crate::gui::{symbol_filter, AppState};
use gtk4::glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::{
    gio, Button, ColumnView, ColumnViewColumn, Label, ListBox, ListBoxRow, Orientation, Stack,
    ToggleButton,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Watchlist column widths, in characters. The header and every row read the
/// same numbers, so a date that names its year cannot shift the columns after
/// it — GTK treats a width in characters as a minimum.
const WATCH_DATE_CHARS: i32 = 15;
const WATCH_SYMBOL_CHARS: i32 = 8;
const WATCH_EVENT_CHARS: i32 = 12;

thread_local! {
    /// Rows the tab last painted for each view. A smoke can then check that an
    /// answer repainted the view, not only that it reached the state.
    static PAINT: std::cell::Cell<(usize, usize, usize, usize)> =
        const { std::cell::Cell::new((0, 0, 0, 0)) };
    static PAINT_VIEW: std::cell::RefCell<&'static str> = const { std::cell::RefCell::new("") };
    /// Set while the render syncs the buttons to the view, so a programmatic
    /// `set_active` cannot read back as a click and change the view again.
    static SYNCING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The real buttons, so a check reads the control rather than the state.
    static TOGGLES: std::cell::RefCell<Option<ToggleRow>> = const { std::cell::RefCell::new(None) };
}

type ToggleRow = (ToggleButton, ToggleButton, ToggleButton, ToggleButton);
/// The render callback, filled in once the closure that uses it exists.
type FilterRender = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// (watchlist, U.S. earnings, U.S. splits, U.S. dividends) rows as last drawn.
pub(crate) fn painted() -> (usize, usize, usize, usize) {
    PAINT.with(std::cell::Cell::get)
}

/// The view the tab last drew, which a toggle change alone does not move.
pub(crate) fn painted_view() -> &'static str {
    PAINT_VIEW.with(|view| *view.borrow())
}

/// Which button is pressed, read from the widgets themselves.
pub(crate) fn toggle_active() -> Option<(bool, bool, bool, bool)> {
    TOGGLES.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|(watchlist, us, splits, dividends)| {
                (
                    watchlist.is_active(),
                    us.is_active(),
                    splits.is_active(),
                    dividends.is_active(),
                )
            })
    })
}

/// Stop mirroring the feeds when the tab closes.
pub(crate) fn close_panel() {
    crate::gui::watch_earnings::set_listener(None);
    crate::gui::watch_dividends::set_listener(None);
    calendar_us::set_listener(None);
    TOGGLES.with(|slot| *slot.borrow_mut() = None);
}

pub(crate) fn build_panel(
    state: &Rc<RefCell<AppState>>,
    activation: &SearchActivation,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 9);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title_row = gtk4::Box::new(Orientation::Horizontal, 10);
    let title = Label::new(Some("Calendar"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title_row.append(&title);

    let views = gtk4::Box::new(Orientation::Horizontal, 0);
    views.add_css_class("linked");
    let watch_toggle = ToggleButton::with_label(CalendarView::Watchlist.label());
    let us_toggle = ToggleButton::with_label(CalendarView::UnitedStates.label());
    let splits_toggle = ToggleButton::with_label(CalendarView::Splits.label());
    let dividends_toggle = ToggleButton::with_label(CalendarView::Dividends.label());
    us_toggle.set_group(Some(&watch_toggle));
    splits_toggle.set_group(Some(&watch_toggle));
    dividends_toggle.set_group(Some(&watch_toggle));
    watch_toggle.set_active(true);
    views.append(&watch_toggle);
    views.append(&us_toggle);
    views.append(&splits_toggle);
    views.append(&dividends_toggle);
    TOGGLES.with(|slot| {
        *slot.borrow_mut() = Some((
            watch_toggle.clone(),
            us_toggle.clone(),
            splits_toggle.clone(),
            dividends_toggle.clone(),
        ))
    });
    title_row.append(&views);
    body.append(&title_row);

    let note = Label::new(Some(
        "Earnings, ex-dividend, and splits · each row names its source",
    ));
    note.add_css_class("settings-row-detail");
    note.set_xalign(0.0);
    note.set_wrap(true);
    body.append(&note);

    let refresh = Button::with_label("Refresh");
    let range =
        crate::gui::widgets::custom_drop_down(&["Next 7 days", "Next 14 days", "Next 30 days"]);
    range.set_selected(range_index(state.borrow().calendar.us.range_days));
    range.set_visible(false);
    // Dividends are read one ex-date at a time, so this view has its own picker.
    let day_labels = calendar_dividends::DAY_CHOICES
        .iter()
        .map(|offset| {
            calendar_dividends::date_for(*offset, chrono::Utc::now())
                .format("%a %d %b")
                .to_string()
        })
        .collect::<Vec<_>>();
    let day_labels = day_labels.iter().map(String::as_str).collect::<Vec<_>>();
    let day = crate::gui::widgets::custom_drop_down(&day_labels);
    day.set_visible(false);
    // The same symbol filter the Screener uses. It narrows the rows on
    // screen; the provider is still asked for the whole window.
    let filter_render: FilterRender = Rc::new(RefCell::new(None));
    let filter = symbol_filter::bar("Filter symbols", {
        let state = state.clone();
        let render = filter_render.clone();
        Rc::new(move |text: String| {
            state.borrow_mut().calendar.us.filter = text;
            if let Some(render) = render.borrow().clone() {
                render();
            }
        })
    });
    filter.widget.set_visible(false);
    let status = Label::new(None);
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_hexpand(true);
    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    controls.append(&refresh);
    controls.append(&range);
    controls.append(&day);
    controls.append(&filter.widget);
    controls.append(&status);
    body.append(&controls);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    // Watchlist events, in one date order.
    let list = ListBox::new();
    list.add_css_class("screener-results");
    list.set_selection_mode(gtk4::SelectionMode::None);
    let watch_scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&watch_scroll, "calendar-results");
    watch_scroll.set_hexpand(true);
    watch_scroll.set_vexpand(true);
    watch_scroll.set_child(Some(&list));
    // A header strip, so this view reads like the U.S. tables below it.
    let watch_page = gtk4::Box::new(Orientation::Vertical, 0);
    watch_page.append(&watchlist_header());
    watch_page.append(&watch_scroll);
    stack.add_named(&watch_page, Some(CalendarView::Watchlist.key()));

    // The U.S.-wide window, one row per reporting listing.
    let model = gio::ListStore::new::<BoxedAnyObject>();
    let view = ColumnView::new(Some(gtk4::NoSelection::new(Some(model.clone()))));
    view.add_css_class("screener-results");
    view.set_show_row_separators(true);
    view.set_single_click_activate(true);
    view.set_reorderable(false);
    view.connect_activate({
        let model = model.clone();
        let activation = activation.clone();
        move |_, position| {
            if let Some(item) = model.item(position).and_downcast::<BoxedAnyObject>() {
                let row = item.borrow::<UsRow>().clone();
                // The exact listing the calendar named, then the chart symbol.
                match row.instrument() {
                    Some(listing) => {
                        crate::gui::search_webull::remember(&listing);
                        activation.activate(&listing.symbol);
                    }
                    None => activation.activate(&row.symbol),
                }
            }
        }
    });
    for (text, spec) in US_COLUMNS {
        let column = ColumnViewColumn::new(Some(text), Some(us_factory(spec)));
        column.set_expand(spec.expand());
        view.append_column(&column);
    }
    let us_scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&us_scroll, "calendar-us-results");
    us_scroll.set_hexpand(true);
    us_scroll.set_vexpand(true);
    us_scroll.set_child(Some(&view));
    stack.add_named(&us_scroll, Some(CalendarView::UnitedStates.key()));

    // The U.S.-wide split window, one row per announced split.
    let split_model = gio::ListStore::new::<BoxedAnyObject>();
    let split_view = ColumnView::new(Some(gtk4::NoSelection::new(Some(split_model.clone()))));
    split_view.add_css_class("screener-results");
    split_view.set_show_row_separators(true);
    split_view.set_single_click_activate(true);
    split_view.set_reorderable(false);
    split_view.connect_activate({
        let split_model = split_model.clone();
        let activation = activation.clone();
        move |_, position| {
            if let Some(item) = split_model.item(position).and_downcast::<BoxedAnyObject>() {
                let row = item.borrow::<SplitRow>().clone();
                match row.instrument() {
                    Some(listing) => {
                        crate::gui::search_webull::remember(&listing);
                        activation.activate(&listing.symbol);
                    }
                    None => activation.activate(&row.symbol),
                }
            }
        }
    });
    for (text, spec) in SPLIT_COLUMNS {
        let column = ColumnViewColumn::new(Some(text), Some(split_factory(spec)));
        column.set_expand(spec.expand());
        split_view.append_column(&column);
    }
    let split_scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&split_scroll, "calendar-splits-results");
    split_scroll.set_hexpand(true);
    split_scroll.set_vexpand(true);
    split_scroll.set_child(Some(&split_view));
    stack.add_named(&split_scroll, Some(CalendarView::Splits.key()));

    // The U.S.-wide dividend ex-date, one row per distribution.
    let dividend_model = gio::ListStore::new::<BoxedAnyObject>();
    let dividend_view = ColumnView::new(Some(gtk4::NoSelection::new(Some(dividend_model.clone()))));
    dividend_view.add_css_class("screener-results");
    dividend_view.set_show_row_separators(true);
    dividend_view.set_single_click_activate(true);
    dividend_view.set_reorderable(false);
    dividend_view.connect_activate({
        let dividend_model = dividend_model.clone();
        let activation = activation.clone();
        move |_, position| {
            if let Some(item) = dividend_model
                .item(position)
                .and_downcast::<BoxedAnyObject>()
            {
                let row = item.borrow::<DividendRow>().clone();
                match row.instrument() {
                    Some(listing) => {
                        crate::gui::search_webull::remember(&listing);
                        activation.activate(&listing.symbol);
                    }
                    None => activation.activate(&row.symbol),
                }
            }
        }
    });
    for (text, spec) in DIVIDEND_COLUMNS {
        let column = ColumnViewColumn::new(Some(text), Some(dividend_factory(spec)));
        column.set_expand(spec.expand());
        dividend_view.append_column(&column);
    }
    let dividend_scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&dividend_scroll, "calendar-dividends-results");
    dividend_scroll.set_hexpand(true);
    dividend_scroll.set_vexpand(true);
    dividend_scroll.set_child(Some(&dividend_view));
    stack.add_named(&dividend_scroll, Some(CalendarView::Dividends.key()));
    body.append(&stack);

    let render: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let list = list.clone();
        let model = model.clone();
        let stack = stack.clone();
        let range = range.clone();
        let status = status.clone();
        let watch_button = watch_toggle.clone();
        let us_button = us_toggle.clone();
        let splits_button = splits_toggle.clone();
        let dividends_button = dividends_toggle.clone();
        let day_drop = day.clone();
        let filter_bar = filter.widget.clone();
        move || {
            let view = state.borrow().calendar.us.view;
            let days = window_range_days(&state, view);
            stack.set_visible_child_name(view.key());
            range.set_visible(view.is_window());
            range.set_selected(range_index(days));
            day_drop.set_visible(view == CalendarView::Dividends);
            filter_bar.set_visible(view == CalendarView::UnitedStates);
            day_drop.set_selected(day_index(state.borrow().calendar.dividends.offset));
            // The buttons follow the view, so the pressed one is always the one
            // on screen. The sync is not a click and must not be read as one.
            SYNCING.with(|flag| flag.set(true));
            watch_button.set_active(view == CalendarView::Watchlist);
            us_button.set_active(view == CalendarView::UnitedStates);
            splits_button.set_active(view == CalendarView::Splits);
            dividends_button.set_active(view == CalendarView::Dividends);
            SYNCING.with(|flag| flag.set(false));
            PAINT_VIEW.with(|painted| *painted.borrow_mut() = view.key());
            match view {
                CalendarView::Watchlist => render_watchlist(&state, &list, &status),
                CalendarView::UnitedStates => render_us(&state, &model, &status),
                CalendarView::Splits => render_splits(&state, &split_model, &status),
                CalendarView::Dividends => render_dividends(&state, &dividend_model, &status),
            }
        }
    });

    *filter_render.borrow_mut() = Some(render.clone());

    // Feeds repaint this tab when a request starts and when it lands, so the
    // view never polls and a slow answer still reaches it.
    crate::gui::watch_earnings::set_listener(Some(render.clone()));
    crate::gui::watch_dividends::set_listener(Some(render.clone()));
    calendar_us::set_listener(Some(render.clone()));

    refresh.connect_clicked({
        let state = state.clone();
        move |_| match state.borrow().calendar.us.view {
            CalendarView::Watchlist => {
                crate::gui::watch_earnings::refresh_soon();
                crate::gui::watch_dividends::request(&state, true);
            }
            CalendarView::UnitedStates => calendar_us::request(&state, true),
            CalendarView::Splits => calendar_splits::request(&state, true),
            CalendarView::Dividends => calendar_dividends::request(&state, true),
        }
    });

    range.connect_selected_notify({
        let state = state.clone();
        let render = render.clone();
        move |range| {
            let days = calendar_us::RANGE_CHOICES
                .get(range.selected() as usize)
                .copied()
                .unwrap_or(calendar_us::RANGE_CHOICES[0]);
            let view = state.borrow().calendar.us.view;
            // The picker is synced from the view, so an unchanged value is a
            // repaint rather than a new request.
            if days == window_range_days(&state, view) {
                return;
            }
            match view {
                CalendarView::Splits => {
                    state.borrow_mut().calendar.splits.set_range(days);
                    render();
                    calendar_splits::request(&state, true);
                }
                _ => {
                    state.borrow_mut().calendar.us.set_range(days);
                    render();
                    calendar_us::request(&state, true);
                }
            }
        }
    });

    day.connect_selected_notify({
        let state = state.clone();
        let render = render.clone();
        move |day| {
            let offset = calendar_dividends::DAY_CHOICES
                .get(day.selected() as usize)
                .copied()
                .unwrap_or(calendar_dividends::DAY_CHOICES[0]);
            let view = state.borrow().calendar.us.view;
            // The picker is synced from the view, so an unchanged day is a
            // repaint rather than a new request.
            if view != CalendarView::Dividends || offset == state.borrow().calendar.dividends.offset
            {
                return;
            }
            state.borrow_mut().calendar.dividends.set_offset(offset);
            render();
            calendar_dividends::request(&state, true);
        }
    });

    for (toggle, view) in [
        (&watch_toggle, CalendarView::Watchlist),
        (&us_toggle, CalendarView::UnitedStates),
        (&splits_toggle, CalendarView::Splits),
        (&dividends_toggle, CalendarView::Dividends),
    ] {
        toggle.connect_toggled({
            let state = state.clone();
            let render = render.clone();
            move |toggle| {
                if SYNCING.with(std::cell::Cell::get) || !toggle.is_active() {
                    return;
                }
                if state.borrow().calendar.us.view == view {
                    return;
                }
                state.borrow_mut().calendar.us.select(view);
                render();
                // A U.S. window is read on first use, so a watchlist viewer
                // never asks about listings they do not follow.
                match view {
                    CalendarView::UnitedStates if state.borrow().calendar.us.events.is_empty() => {
                        calendar_us::request(&state, false);
                    }
                    CalendarView::Splits if state.borrow().calendar.splits.rows.is_empty() => {
                        calendar_splits::request(&state, false);
                    }
                    CalendarView::Dividends
                        if state.borrow().calendar.dividends.rows.is_empty() =>
                    {
                        calendar_dividends::request(&state, false);
                    }
                    _ => {}
                }
            }
        });
    }

    render();
    // Watchlist dates arrive from the feeds the rest of the app already uses.
    crate::gui::watch_earnings::refresh_soon();
    crate::gui::watch_dividends::request(state, false);
    match state.borrow().calendar.us.view {
        CalendarView::UnitedStates => calendar_us::request(state, false),
        CalendarView::Splits => calendar_splits::request(state, false),
        CalendarView::Dividends => calendar_dividends::request(state, false),
        CalendarView::Watchlist => {}
    }

    let page_scroll = crate::gui::scroll_window();
    page_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    page_scroll.set_hexpand(true);
    page_scroll.set_vexpand(true);
    page_scroll.set_child(Some(&body));
    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.append(&page_scroll);
    page
}

/// The window length the active U.S. view is showing.
fn window_range_days(state: &Rc<RefCell<AppState>>, view: CalendarView) -> u32 {
    let st = state.borrow();
    match view {
        CalendarView::Splits => st.calendar.splits.range_days,
        _ => st.calendar.us.range_days,
    }
}

fn range_index(days: u32) -> u32 {
    calendar_us::RANGE_CHOICES
        .iter()
        .position(|choice| *choice == days)
        .unwrap_or(0) as u32
}

/// Watchlist earnings, ex-dividend, and split dates.
fn render_watchlist(state: &Rc<RefCell<AppState>>, list: &ListBox, status: &Label) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let now = chrono::Utc::now();
    let rows = {
        let st = state.borrow();
        calendar::entries(
            alpa_chart::et_date(now),
            now,
            &st.calendar.watch_earnings,
            &st.calendar.watch_dividends,
        )
    };
    for entry in &rows {
        list.append(&row_widget(entry));
    }
    PAINT.with(|paint| {
        let (_, us, splits, dividends) = paint.get();
        paint.set((rows.len(), us, splits, dividends));
    });
    let (earnings_error, dividends_error, split_error, loading) = {
        let st = state.borrow();
        (
            st.calendar.watch_earnings.error.clone(),
            st.calendar.watch_dividends.error.clone(),
            st.calendar.watch_dividends.split_error.clone(),
            st.calendar.watch_earnings.loading || st.calendar.watch_dividends.loading,
        )
    };
    if rows.is_empty() && !loading {
        status.set_text("No upcoming events for this watchlist");
        return;
    }
    let mut parts = vec![format!("{} watchlist events", rows.len())];
    if loading {
        parts.push("refreshing…".to_string());
    }
    if let Some(error) = earnings_error {
        parts.push(format!("earnings: {error}"));
    }
    if let Some(error) = dividends_error {
        parts.push(format!("dividends: {error}"));
    }
    if let Some(error) = split_error {
        parts.push(format!("splits: {error}"));
    }
    status.set_text(&parts.join(" · "));
}

/// The U.S.-wide window. The status says what was asked for and how much of it
/// the provider answered, so a capped read cannot pass as a complete one.
fn render_us(state: &Rc<RefCell<AppState>>, model: &gio::ListStore, status: &Label) {
    model.remove_all();
    let st = state.borrow();
    let us = &st.calendar.us;
    let query = symbol_filter::SymbolQuery::parse(&us.filter);
    let mut shown = 0;
    for event in &us.events {
        if !query.matches(&event.symbol, &event.name) {
            continue;
        }
        shown += 1;
        model.append(&BoxedAnyObject::new(event.clone()));
    }
    PAINT.with(|paint| {
        let (watchlist, _, splits, dividends) = paint.get();
        paint.set((watchlist, shown, splits, dividends));
    });
    if us.events.is_empty() && us.error.is_none() && !us.loading {
        status.set_text(&format!(
            "No U.S. reports in the {}",
            calendar_us::range_label(us.range_days)
        ));
        return;
    }
    let mut parts = vec![if query.is_empty() {
        format!(
            "{} U.S. reports · {}",
            us.events.len(),
            calendar_us::range_label(us.range_days)
        )
    } else {
        // A filter narrows the rows on screen, not the window that was read.
        format!(
            "{shown} of {} U.S. reports · filter \"{}\" · {}",
            us.events.len(),
            us.filter.trim(),
            calendar_us::range_label(us.range_days)
        )
    }];
    if us.loading {
        parts.push("reading…".to_string());
    }
    if us.pages > 1 {
        parts.push(format!("{} pages", us.pages));
    }
    if let Some(fetched) = us.fetched_at {
        parts.push(format!("fetched {} UTC", fetched.format("%H:%M")));
    }
    if us.skipped > 0 {
        parts.push(format!("{} rows unreadable", us.skipped));
    }
    if let Some(stop) = &us.stop {
        parts.push(format!("coverage incomplete · {stop}"));
    }
    if let Some(error) = &us.error {
        parts.push(error.clone());
    }
    status.set_text(&parts.join(" · "));
}

/// The U.S.-wide split window. Sparse rows, and a ratio the provider words
/// itself, so a reverse split keeps its direction.
fn render_splits(state: &Rc<RefCell<AppState>>, model: &gio::ListStore, status: &Label) {
    model.remove_all();
    let st = state.borrow();
    let splits = &st.calendar.splits;
    for split in &splits.rows {
        model.append(&BoxedAnyObject::new(split.clone()));
    }
    PAINT.with(|paint| {
        let (watchlist, us, _, dividends) = paint.get();
        paint.set((watchlist, us, splits.rows.len(), dividends));
    });
    if splits.rows.is_empty() && splits.error.is_none() && !splits.loading {
        status.set_text(&format!(
            "No U.S. splits in the {}",
            calendar_us::range_label(splits.range_days)
        ));
        return;
    }
    let mut parts = vec![format!(
        "{} U.S. splits · {}",
        splits.rows.len(),
        calendar_us::range_label(splits.range_days)
    )];
    if splits.loading {
        parts.push("reading…".to_string());
    }
    if splits.pages > 1 {
        parts.push(format!("{} pages", splits.pages));
    }
    if let Some(fetched) = splits.fetched_at {
        parts.push(format!("fetched {} UTC", fetched.format("%H:%M")));
    }
    if splits.skipped > 0 {
        parts.push(format!("{} rows unreadable", splits.skipped));
    }
    if let Some(stop) = &splits.stop {
        parts.push(format!("coverage incomplete · {stop}"));
    }
    if let Some(error) = &splits.error {
        parts.push(error.clone());
    }
    status.set_text(&parts.join(" · "));
}

/// The U.S.-wide dividend ex-date: one row per distribution, with the cash
/// amount in the currency the provider states.
fn render_dividends(state: &Rc<RefCell<AppState>>, model: &gio::ListStore, status: &Label) {
    model.remove_all();
    let st = state.borrow();
    let dividends = &st.calendar.dividends;
    for row in &dividends.rows {
        model.append(&BoxedAnyObject::new(row.clone()));
    }
    PAINT.with(|paint| {
        let (watchlist, us, splits, _) = paint.get();
        paint.set((watchlist, us, splits, dividends.rows.len()));
    });
    let date = dividends
        .date
        .map(|date| date.format("%a %d %b").to_string())
        .unwrap_or_else(|| {
            calendar_dividends::date_for(dividends.offset, chrono::Utc::now())
                .format("%a %d %b")
                .to_string()
        });
    if dividends.rows.is_empty() && dividends.error.is_none() && !dividends.loading {
        status.set_text(&format!("No ex-dividends on {date}"));
        return;
    }
    let mut parts = vec![format!(
        "{} U.S. ex-dividend · {date}",
        dividends.rows.len()
    )];
    if dividends.loading {
        parts.push("reading…".to_string());
    }
    if dividends.pages > 1 {
        parts.push(format!("{} pages", dividends.pages));
    }
    if let Some(fetched) = dividends.fetched_at {
        parts.push(format!("fetched {} UTC", fetched.format("%H:%M")));
    }
    if dividends.skipped > 0 {
        parts.push(format!("{} rows unreadable", dividends.skipped));
    }
    if let Some(stop) = &dividends.stop {
        parts.push(format!("coverage incomplete · {stop}"));
    }
    if let Some(error) = &dividends.error {
        parts.push(error.clone());
    }
    status.set_text(&parts.join(" · "));
}

/// Which of the seven offered days is selected.
fn day_index(offset: u32) -> u32 {
    calendar_dividends::DAY_CHOICES
        .iter()
        .position(|choice| *choice == offset)
        .unwrap_or(0) as u32
}

/// The column strip above the watchlist rows.
///
/// The U.S. views get theirs from `ColumnView`; this list is a `ListBox`, so the
/// header is spelled out with the same cell classes and widths, which keeps the
/// two kinds of table looking like one.
fn watchlist_header() -> gtk4::Box {
    let header = gtk4::Box::new(Orientation::Vertical, 0);
    header.add_css_class("calendar-header");
    let line = gtk4::Box::new(Orientation::Horizontal, 0);
    for (text, width, expand) in [
        ("Date", WATCH_DATE_CHARS, false),
        ("Symbol", WATCH_SYMBOL_CHARS, false),
        ("Event", WATCH_EVENT_CHARS, false),
        ("Detail", 0, true),
    ] {
        let cell = Label::new(Some(text));
        cell.add_css_class("screener-cell");
        cell.set_xalign(0.0);
        cell.set_hexpand(expand);
        if width > 0 {
            cell.set_width_chars(width);
        }
        line.append(&cell);
    }
    let source = Label::new(Some("Source"));
    source.add_css_class("screener-cell");
    source.set_xalign(1.0);
    line.append(&source);
    header.append(&line);
    header
}

fn row_widget(entry: &calendar::CalendarEntry) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_activatable(false);
    // Cells pad themselves, so the row and the header line up without
    // per-widget margins that would drift from the styled tables.
    let line = gtk4::Box::new(Orientation::Horizontal, 0);

    let date = Label::new(Some(&super::calendar_rows::day_label(entry.date)));
    date.add_css_class("screener-cell");
    date.set_width_chars(WATCH_DATE_CHARS);
    date.set_xalign(0.0);
    line.append(&date);

    let symbol = Label::new(Some(&entry.symbol));
    symbol.add_css_class("screener-cell");
    symbol.add_css_class("screener-symbol");
    symbol.set_width_chars(WATCH_SYMBOL_CHARS);
    symbol.set_xalign(0.0);
    line.append(&symbol);

    let kind = Label::new(Some(entry.kind.label()));
    kind.add_css_class("screener-cell");
    kind.set_width_chars(WATCH_EVENT_CHARS);
    kind.set_xalign(0.0);
    line.append(&kind);

    let detail = Label::new(Some(&entry.detail));
    detail.add_css_class("screener-cell");
    detail.set_xalign(0.0);
    detail.set_hexpand(true);
    detail.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    line.append(&detail);

    // Each row says where it came from and when that observation was made.
    let source_text = if entry.stale {
        format!(
            "{} · {} UTC · stale",
            entry.source(),
            entry.fetched_at.format("%H:%M")
        )
    } else {
        format!(
            "{} · {} UTC",
            entry.source(),
            entry.fetched_at.format("%H:%M")
        )
    };
    let source = Label::new(Some(&source_text));
    source.add_css_class("screener-cell");
    source.add_css_class("ui-muted");
    source.set_xalign(1.0);
    line.append(&source);

    row.set_child(Some(&line));
    row
}
