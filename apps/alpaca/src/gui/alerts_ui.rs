//! Price-alert dialog and notification handling.

use super::alerts::{self, AlertCondition, AlertEvent, ReminderLead};
use super::{chrome, AppState};
use crate::gui::{components, scroll_window, theme};
use alpa_client::ResolveOptions;
use chrono::Utc;
use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Button, Entry, Label, Orientation};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tracing::warn;

const USD: &str = "$";

pub(super) fn observe_trade(
    ui: &super::Ui,
    state: &Rc<RefCell<AppState>>,
    symbol: &str,
    price: Option<rust_decimal::Decimal>,
    observed_at: Option<chrono::DateTime<Utc>>,
) {
    let (Some(price), Some(observed_at)) = (price, observed_at) else {
        return;
    };
    let triggered = {
        let mut state = state.borrow_mut();
        if state.alerts.active.is_empty() {
            return;
        }
        let events = alerts::check(
            &mut state.alerts,
            symbol,
            alpa_chart::to_f64(price),
            observed_at,
            Utc::now(),
        );
        if events.is_empty() {
            return;
        }
        if let Err(error) = alerts::save(&ui.options, &state.alerts) {
            warn!(%error, "saving alerts failed");
        }
        events
    };

    tracing::debug!(
        symbol,
        %price,
        count = triggered.len(),
        "price alerts triggered"
    );
    for event in &triggered {
        if let Err(error) = notify(event) {
            warn!(%error, symbol = %event.symbol, "alert notification not shown");
        }
    }
    let first = &triggered[0];
    let message = if triggered.len() == 1 {
        format!(
            "{} {} {USD}{:.2} · last {USD}{:.2}",
            first.symbol,
            first.condition.label(),
            first.target,
            first.price
        )
    } else {
        format!(
            "{} alerts triggered · {} {} {USD}{:.2}",
            triggered.len(),
            first.symbol,
            first.condition.label(),
            first.target
        )
    };
    ui.status.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::warning_hex(),
        glib::markup_escape_text(&message)
    ));
}

/// Check watchlist earnings once a minute and notify inside the lead window.
pub fn install_earnings_reminders(
    state: &Rc<RefCell<AppState>>,
    status: &Label,
    options: &ResolveOptions,
) {
    REMIND_NOW.with(|slot| {
        *slot.borrow_mut() = Some(Rc::new({
            let state = state.clone();
            let status = status.clone();
            let options = options.clone();
            move || check_reminders(&state, &status, &options)
        }));
    });
    let state = state.clone();
    let status = status.clone();
    let options = options.clone();
    glib::timeout_add_seconds_local(60, move || {
        check_reminders(&state, &status, &options);
        glib::ControlFlow::Continue
    });
}

/// Both reminder kinds share one clock and one persisted delivery record.
fn check_reminders(state: &Rc<RefCell<AppState>>, status: &Label, options: &ResolveOptions) {
    check_earnings_reminders(state, status, options);
    check_dividend_reminders(state, status, options);
}

fn check_dividend_reminders(
    state: &Rc<RefCell<AppState>>,
    status: &Label,
    options: &ResolveOptions,
) {
    let (events, infos) = {
        let mut st = state.borrow_mut();
        if !st.alerts.dividend_reminders.enabled {
            return;
        }
        let now = Utc::now();
        // A date fetched too long ago may have moved, so it is never announced.
        let known = st.calendar.watch_dividends.reminder_candidates(now);
        if known.is_empty() {
            return;
        }
        let infos = known
            .iter()
            .filter_map(|(symbol, _, _, _)| {
                st.calendar
                    .watch_dividends
                    .next
                    .get(symbol)
                    .map(|info| (symbol.clone(), info.clone()))
            })
            .collect::<std::collections::HashMap<_, _>>();
        let events = alerts::due_dividend_reminders(
            &mut st.alerts,
            known
                .iter()
                .map(|(symbol, listing, id, date)| (symbol.as_str(), *listing, id.as_str(), *date)),
            now,
        );
        if events.is_empty() {
            return;
        }
        if let Err(error) = alerts::save(options, &st.alerts) {
            warn!(%error, "saving dividend reminders failed");
        }
        (events, infos)
    };
    tracing::debug!(count = events.len(), "dividend reminders due");
    let mut failure = None;
    let mut unsent = Vec::new();
    for event in &events {
        if let Err(error) = notify_dividend(event, infos.get(&event.symbol)) {
            warn!(%error, symbol = %event.symbol, "dividend reminder not shown");
            failure.get_or_insert(error);
            unsent.push(event.clone());
        }
    }
    if !unsent.is_empty() {
        // Not shown means not delivered: the next check may try again.
        let mut st = state.borrow_mut();
        alerts::forget_reminders(&mut st.alerts, &unsent);
        if let Err(error) = alerts::save(options, &st.alerts) {
            warn!(%error, "saving dividend reminders failed");
        }
        drop(st);
        status.set_markup(&format!(
            "<span foreground=\"{}\">Reminder not shown: {}</span>",
            theme::warning_hex(),
            glib::markup_escape_text(&failure.unwrap_or_default())
        ));
        return;
    }
    let first = &events[0];
    let cash = infos
        .get(&first.symbol)
        .map(|info| info.cash_label())
        .unwrap_or_else(|| "dividend".to_string());
    let message = format!(
        "{} dividend {} · ex {}",
        first.symbol, cash, first.release_date
    );
    status.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::warning_hex(),
        glib::markup_escape_text(&message)
    ));
}

fn notify_dividend(
    event: &alerts::ReminderEvent,
    info: Option<&crate::gui::watch_dividends::DividendInfo>,
) -> Result<u32, String> {
    let title = format!("{} dividend reminder", event.symbol);
    let body = match info {
        Some(info) => format!(
            "Ex-date {} · {}{}",
            info.ex_date,
            info.cash_label(),
            info.currency
                .as_deref()
                .map(|currency| format!(" per share ({currency})"))
                .unwrap_or_else(|| " per share".to_string())
        ),
        None => format!("Ex-date {}", event.release_date),
    };
    crate::gui::desktop_notify::send(&title, &body)
}

type RemindNow = Rc<dyn Fn()>;

thread_local! {
    static REMIND_NOW: RefCell<Option<RemindNow>> = const { RefCell::new(None) };
}

/// Run the reminder check immediately, for the developer status action.
pub(crate) fn reminders_now() -> bool {
    let callback = REMIND_NOW.with(|slot| slot.borrow().clone());
    match callback {
        Some(callback) => {
            callback();
            true
        }
        None => false,
    }
}

fn check_earnings_reminders(
    state: &Rc<RefCell<AppState>>,
    status: &Label,
    options: &ResolveOptions,
) {
    let (events, infos) = {
        let mut st = state.borrow_mut();
        if !st.alerts.earnings_reminders.enabled {
            return;
        }
        // Cached dates stay in the column as context, but only a recent fetch
        // is trustworthy enough to announce: the report may have moved.
        let now = Utc::now();
        let known = st
            .calendar
            .watch_earnings
            .next
            .iter()
            .filter(|(_, info)| info.can_remind(now))
            .map(|(symbol, info)| (symbol.clone(), info.release_date))
            .collect::<Vec<_>>();
        if known.is_empty() {
            return;
        }
        let infos = known
            .iter()
            .filter_map(|(symbol, _)| {
                st.calendar
                    .watch_earnings
                    .info(symbol)
                    .map(|info| (symbol.clone(), info.clone()))
            })
            .collect::<std::collections::HashMap<_, _>>();
        let events = alerts::due_reminders(
            &mut st.alerts,
            known.iter().map(|(symbol, date)| (symbol.as_str(), *date)),
            Utc::now(),
        );
        if events.is_empty() {
            return;
        }
        if let Err(error) = alerts::save(options, &st.alerts) {
            warn!(%error, "saving earnings reminders failed");
        }
        (events, infos)
    };
    tracing::debug!(count = events.len(), "earnings reminders due");
    let mut failure = None;
    let mut unsent = Vec::new();
    for event in &events {
        if let Err(error) = notify_earnings(event, infos.get(&event.symbol)) {
            warn!(%error, symbol = %event.symbol, "earnings reminder not shown");
            failure.get_or_insert(error);
            unsent.push(event.clone());
        }
    }
    if !unsent.is_empty() {
        // Not shown means not delivered: the next check may try again.
        let mut st = state.borrow_mut();
        alerts::forget_reminders(&mut st.alerts, &unsent);
        if let Err(error) = alerts::save(options, &st.alerts) {
            warn!(%error, "saving earnings reminders failed");
        }
        drop(st);
        status.set_markup(&format!(
            "<span foreground=\"{}\">Reminder not shown: {}</span>",
            theme::warning_hex(),
            glib::markup_escape_text(&failure.unwrap_or_default())
        ));
        return;
    }
    let first = &events[0];
    let message = match infos.get(&first.symbol) {
        Some(info) => format!("{} reports {}", first.symbol, info.release_date),
        None => format!("{} reports {}", first.symbol, first.release_date),
    };
    status.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::warning_hex(),
        glib::markup_escape_text(&message)
    ));
}

fn notify_earnings(
    event: &alerts::ReminderEvent,
    info: Option<&crate::gui::watch_earnings::EarningsInfo>,
) -> Result<u32, String> {
    let title = format!("{} earnings reminder", event.symbol);
    let body = match info {
        Some(info) => format!(
            "Reports {} · est EPS {} · est revenue ${:.1}M",
            info.release_date,
            info.eps_estimate
                .map(|value| format!("{value:+.2}"))
                .unwrap_or_else(|| "n/a".to_string()),
            info.revenue_estimate.unwrap_or(0.0) / 1e6
        ),
        None => format!("Reports {}", event.release_date),
    };
    crate::gui::desktop_notify::send(&title, &body)
}

fn notify(event: &AlertEvent) -> Result<u32, String> {
    let title = format!("{} {}", event.symbol, event.condition.label());
    let body = format!(
        "Price {USD}{:.2} crossed {USD}{:.2}",
        event.price, event.target
    );
    crate::gui::desktop_notify::send(&title, &body)
}

fn notify_test(symbol: &str, price: f64) -> Result<u32, String> {
    let body = format!("{symbol} at {USD}{price:.2}. Notifications are working.");
    crate::gui::desktop_notify::send("AlpaCanvas test alert", &body)
}

pub fn open(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>, options: &ResolveOptions) {
    let frame = chrome::dialog(parent, "Price alerts", 560, 680, true, true, false);
    let dialog = frame.window.clone();

    let body = components::settings_body();
    body.append(&components::dialog_title("Price alerts"));
    body.append(&components::wrapped_text(
        "Alerts trigger once when the last price crosses the target. They are checked on live trades and quote refreshes.",
        components::ROW_DETAIL_CLASS,
    ));

    body.append(&super::section_label("NEW ALERT"));
    let form = gtk4::Box::new(Orientation::Horizontal, 8);
    let symbol_entry = Entry::new();
    symbol_entry.set_width_chars(8);
    symbol_entry.set_text(&state.borrow().selection.symbol);
    let condition = crate::gui::widgets::custom_drop_down(&["Above", "Below"]);
    condition.set_valign(gtk4::Align::Center);
    let price_entry = Entry::new();
    price_entry.set_width_chars(12);
    price_entry.set_placeholder_text(Some("Price"));
    if let Some(price) = seed_price(state) {
        price_entry.set_text(&format!("{price:.2}"));
    }
    let add = components::button("Add alert", components::ButtonTone::Primary);
    form.append(&symbol_entry);
    form.append(&condition);
    form.append(&price_entry);
    form.append(&add);
    body.append(&form);

    let error = components::dialog_error();
    body.append(&error);

    body.append(&super::section_label("EARNINGS REMINDERS"));
    let reminders_on = crate::gui::widgets::switch();
    reminders_on.set_valign(gtk4::Align::Center);
    reminders_on.set_active(state.borrow().alerts.earnings_reminders.enabled);
    let reminder_lead =
        crate::gui::widgets::custom_drop_down(&ReminderLead::ALL.map(ReminderLead::label));
    reminder_lead.set_valign(gtk4::Align::Center);
    reminder_lead.set_selected(
        ReminderLead::ALL
            .iter()
            .position(|lead| *lead == state.borrow().alerts.earnings_reminders.lead)
            .unwrap_or(0) as u32,
    );
    reminder_lead.set_sensitive(state.borrow().alerts.earnings_reminders.enabled);
    let reminders_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let reminders_text = components::wrapped_text(
        "Notify once for each watchlist symbol before its scheduled earnings report. The Webull guest calendar supplies the date.",
        components::ROW_DETAIL_CLASS,
    );
    reminders_text.set_hexpand(true);
    reminders_row.append(&reminders_text);
    reminders_row.append(&reminder_lead);
    reminders_row.append(&reminders_on);
    body.append(&reminders_row);
    {
        let st = state.clone();
        let options = options.clone();
        let lead = reminder_lead.clone();
        reminders_on.connect_active_notify(move |control| {
            let enabled = control.is_active();
            lead.set_sensitive(enabled);
            let mut st = st.borrow_mut();
            if st.alerts.earnings_reminders.enabled == enabled {
                return;
            }
            st.alerts.earnings_reminders.enabled = enabled;
            if let Err(error) = alerts::save(&options, &st.alerts) {
                warn!(%error, "saving earnings reminders failed");
            }
        });
    }
    {
        let st = state.clone();
        let options = options.clone();
        reminder_lead.connect_selected_notify(move |dropdown| {
            let Some(lead) = ReminderLead::ALL.get(dropdown.selected() as usize).copied() else {
                return;
            };
            let mut st = st.borrow_mut();
            if st.alerts.earnings_reminders.lead == lead {
                return;
            }
            st.alerts.earnings_reminders.lead = lead;
            if let Err(error) = alerts::save(&options, &st.alerts) {
                warn!(%error, "saving earnings reminders failed");
            }
        });
    }

    body.append(&super::section_label("DIVIDEND REMINDERS"));
    let dividends_on = crate::gui::widgets::switch();
    dividends_on.set_valign(gtk4::Align::Center);
    dividends_on.set_active(state.borrow().alerts.dividend_reminders.enabled);
    let dividend_lead =
        crate::gui::widgets::custom_drop_down(&ReminderLead::ALL.map(ReminderLead::label));
    dividend_lead.set_valign(gtk4::Align::Center);
    dividend_lead.set_selected(
        ReminderLead::ALL
            .iter()
            .position(|lead| *lead == state.borrow().alerts.dividend_reminders.lead)
            .unwrap_or(0) as u32,
    );
    dividend_lead.set_sensitive(state.borrow().alerts.dividend_reminders.enabled);
    let dividends_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let dividends_text = components::wrapped_text(
        "Notify once for each watchlist symbol before its next dividend ex-date. The Webull guest calendar supplies the date; a revised date is announced on its new schedule.",
        components::ROW_DETAIL_CLASS,
    );
    dividends_text.set_hexpand(true);
    dividends_row.append(&dividends_text);
    dividends_row.append(&dividend_lead);
    dividends_row.append(&dividends_on);
    body.append(&dividends_row);
    {
        let st = state.clone();
        let options = options.clone();
        let lead = dividend_lead.clone();
        let state_request = state.clone();
        dividends_on.connect_active_notify(move |control| {
            let enabled = control.is_active();
            lead.set_sensitive(enabled);
            let changed = {
                let mut st = st.borrow_mut();
                if st.alerts.dividend_reminders.enabled == enabled {
                    false
                } else {
                    st.alerts.dividend_reminders.enabled = enabled;
                    if let Err(error) = alerts::save(&options, &st.alerts) {
                        warn!(%error, "saving dividend reminders failed");
                    }
                    true
                }
            };
            if changed && enabled {
                // Fetch the calendar only now that a reminder needs it.
                crate::gui::watch_dividends::request(&state_request, true);
            }
        });
    }
    {
        let st = state.clone();
        let options = options.clone();
        dividend_lead.connect_selected_notify(move |dropdown| {
            let Some(lead) = ReminderLead::ALL.get(dropdown.selected() as usize).copied() else {
                return;
            };
            let mut st = st.borrow_mut();
            if st.alerts.dividend_reminders.lead == lead {
                return;
            }
            st.alerts.dividend_reminders.lead = lead;
            if let Err(error) = alerts::save(&options, &st.alerts) {
                warn!(%error, "saving dividend reminders failed");
            }
        });
    }

    body.append(&super::section_label("ACTIVE"));
    let active_list = gtk4::Box::new(Orientation::Vertical, 4);
    let active_scroll = scroll_window();
    active_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    active_scroll.set_min_content_height(110);
    active_scroll.set_child(Some(&active_list));
    body.append(&active_scroll);

    body.append(&super::section_label("TRIGGERED"));
    let history_list = gtk4::Box::new(Orientation::Vertical, 4);
    let history_scroll = scroll_window();
    history_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    history_scroll.set_min_content_height(150);
    history_scroll.set_child(Some(&history_list));
    body.append(&history_scroll);

    let actions = components::action_row();
    let test = components::button("Test alert", components::ButtonTone::Ghost);
    test.set_tooltip_text(Some("Send a test desktop notification"));
    let clear = components::button("Clear history", components::ButtonTone::Ghost);
    let close = components::button("Close", components::ButtonTone::Secondary);
    actions.append(&test);
    actions.append(&clear);
    actions.append(&close);
    body.append(&actions);

    let test_status = components::label("", components::ROW_DETAIL_CLASS);
    test_status.set_visible(false);
    body.append(&test_status);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        close.connect_clicked(move |_| dialog.close());
    }
    {
        let st = state.clone();
        let test_status = test_status.clone();
        test.connect_clicked(move |_| {
            let (symbol, price) = {
                let state = st.borrow();
                let key = (state.selection.symbol.clone(), state.selection.timeframe);
                let price = state
                    .series
                    .bars
                    .get(&key)
                    .and_then(|bars| bars.last())
                    .map(|bar| alpa_chart::to_f64(bar.close))
                    .unwrap_or(0.0);
                (state.selection.symbol.clone(), price)
            };
            let sent = notify_test(&symbol, price);
            tracing::debug!(?sent, "test alert notification");
            test_status.set_markup(&match sent {
                Ok(id) => format!(
                    "<span foreground=\"{}\">Test notification sent (id {id}).</span>",
                    theme::up_hex()
                ),
                Err(error) => format!(
                    "<span foreground=\"{}\">Could not show a notification: {}</span>",
                    theme::warning_hex(),
                    glib::markup_escape_text(&error)
                ),
            });
            test_status.set_visible(true);
        });
    }
    {
        let st = state.clone();
        let options = options.clone();
        let active_list = active_list.clone();
        let history_list = history_list.clone();
        clear.connect_clicked(move |_| {
            {
                let mut state = st.borrow_mut();
                state.alerts.clear_history();
                if let Err(error) = alerts::save(&options, &state.alerts) {
                    warn!(%error, "saving alerts failed");
                }
            }
            rebuild_lists(&active_list, &history_list, &st, &options);
        });
    }
    {
        let add_for_entry = add.clone();
        price_entry.connect_activate(move |_| add_for_entry.emit_clicked());
    }
    {
        let st = state.clone();
        let options = options.clone();
        let active_list = active_list.clone();
        let history_list = history_list.clone();
        let error = error.clone();
        let price_entry = price_entry.clone();
        add.connect_clicked(move |_| {
            let Some(symbol) = super::state::clean_symbol(&symbol_entry.text()) else {
                show_error(&error, "Enter a valid symbol.");
                return;
            };
            let in_watchlist = st
                .borrow()
                .watchlist
                .lists
                .iter()
                .any(|list| list.symbols.iter().any(|value| value == &symbol));
            if !in_watchlist {
                show_error(&error, "Add the symbol to a watchlist first.");
                return;
            }
            let Ok(price) = price_entry.text().to_string().trim().parse::<f64>() else {
                show_error(&error, "Enter a numeric price.");
                return;
            };
            if !price.is_finite() || price <= 0.0 {
                show_error(&error, "Price must be greater than zero.");
                return;
            }
            let condition = if condition.selected() == 1 {
                AlertCondition::Below
            } else {
                AlertCondition::Above
            };
            {
                let mut state = st.borrow_mut();
                state.alerts.add(&symbol, condition, price, Utc::now());
                if let Err(error) = alerts::save(&options, &state.alerts) {
                    warn!(%error, "saving alerts failed");
                }
            }
            error.set_visible(false);
            rebuild_lists(&active_list, &history_list, &st, &options);
        });
    }

    rebuild_lists(&active_list, &history_list, state, options);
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
    let alive = Rc::new(Cell::new(true));
    {
        let alive = alive.clone();
        dialog.connect_close_request(move |_| {
            alive.set(false);
            glib::Propagation::Proceed
        });
    }
    {
        let active_list = active_list.clone();
        let history_list = history_list.clone();
        let st = state.clone();
        let options = options.clone();
        glib::timeout_add_seconds_local(2, move || {
            if !alive.get() {
                return glib::ControlFlow::Break;
            }
            rebuild_lists(&active_list, &history_list, &st, &options);
            glib::ControlFlow::Continue
        });
    }
    dialog.present();
    price_entry.grab_focus();
}

fn seed_price(state: &Rc<RefCell<AppState>>) -> Option<f64> {
    let state = state.borrow();
    let key = (state.selection.symbol.clone(), state.selection.timeframe);
    state
        .series
        .bars
        .get(&key)
        .and_then(|bars| bars.last())
        .map(|bar| alpa_chart::to_f64(bar.close))
}

fn show_error(label: &Label, message: &str) {
    label.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::down_hex(),
        glib::markup_escape_text(message)
    ));
    label.set_visible(true);
}

fn empty_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-row-detail");
    label.set_xalign(0.0);
    label
}

fn rebuild_lists(
    active_list: &gtk4::Box,
    history_list: &gtk4::Box,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    while let Some(child) = active_list.first_child() {
        active_list.remove(&child);
    }
    while let Some(child) = history_list.first_child() {
        history_list.remove(&child);
    }

    let (active, history) = {
        let state = state.borrow();
        (state.alerts.active.clone(), state.alerts.history.clone())
    };

    if active.is_empty() {
        active_list.append(&empty_label("No active alerts"));
    }
    for alert in active {
        let row = gtk4::Box::new(Orientation::Horizontal, 8);
        let label = Label::new(Some(&format!(
            "{} {} {USD}{:.2}",
            alert.symbol,
            alert.condition.glyph(),
            alert.price
        )));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        let remove = Button::with_label("Remove");
        remove.add_css_class("flat");
        let id = alert.id;
        let st = state.clone();
        let options = options.clone();
        let active_clone = active_list.clone();
        let history_clone = history_list.clone();
        remove.connect_clicked(move |_| {
            {
                let mut state = st.borrow_mut();
                if state.alerts.remove(id) {
                    if let Err(error) = alerts::save(&options, &state.alerts) {
                        warn!(%error, "saving alerts failed");
                    }
                }
            }
            rebuild_lists(&active_clone, &history_clone, &st, &options);
        });
        row.append(&label);
        row.append(&remove);
        active_list.append(&row);
    }

    if history.is_empty() {
        history_list.append(&empty_label("No triggered alerts"));
    }
    for event in history {
        let label = Label::new(Some(&format!(
            "{} {} {USD}{:.2} at {USD}{:.2} · {}",
            event.symbol,
            event.condition.label(),
            event.target,
            event.price,
            alpa_chart::et_hms(event.triggered_at)
        )));
        label.add_css_class("settings-row-detail");
        label.set_xalign(0.0);
        label.set_wrap(true);
        history_list.append(&label);
    }
}
