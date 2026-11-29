//! Price-alert dialog and notification handling.

use super::alerts::{self, AlertCondition, AlertEvent};
use super::AppState;
use alpa_client::ResolveOptions;
use chrono::Utc;
use gtk4::gio::prelude::ApplicationExt as _;
use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Button, DropDown, Entry, Label, Orientation, ScrolledWindow};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tracing::warn;

const USD: &str = "$";

pub fn check(ui: &super::Ui, state: &Rc<RefCell<AppState>>, symbol: &str, price: f64) {
    let triggered = {
        let mut state = state.borrow_mut();
        if state.alerts.active.is_empty() {
            return;
        }
        let events = alerts::check(&mut state.alerts, symbol, price, Utc::now());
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
        price,
        count = triggered.len(),
        "price alerts triggered"
    );
    for event in &triggered {
        let _ = notify(event);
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
        "<span foreground=\"#f5b544\">{}</span>",
        glib::markup_escape_text(&message)
    ));
}

fn notify(event: &AlertEvent) -> bool {
    let app = gtk4::Application::default();
    if !app.is_registered() {
        return false;
    }
    let title = format!("{} {}", event.symbol, event.condition.label());
    let body = format!(
        "Price {USD}{:.2} crossed {USD}{:.2}",
        event.price, event.target
    );
    send_notification(
        &app,
        &format!("alpacanvas-alert-{}", event.id),
        &title,
        &body,
    );
    true
}

fn notify_test(symbol: &str, price: f64) -> bool {
    let app = gtk4::Application::default();
    if !app.is_registered() {
        return false;
    }
    let body = format!("{symbol} at {USD}{price:.2}. Notifications are working.");
    send_notification(
        &app,
        "alpacanvas-alert-test",
        "AlpaCanvas test alert",
        &body,
    );
    true
}

fn send_notification(app: &gtk4::Application, id: &str, title: &str, body: &str) {
    let notification = gtk4::gio::Notification::new(title);
    notification.set_body(Some(body));
    app.send_notification(Some(id), &notification);
}

pub fn open(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>, options: &ResolveOptions) {
    let mut builder = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Price alerts")
        .default_width(560)
        .default_height(640);
    if let Some(app) = parent.application() {
        builder = builder.application(&app);
    }
    let dialog = builder.build();
    dialog.add_css_class("settings-window");

    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Price alerts"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let detail = Label::new(Some(
        "Alerts trigger once when the last price crosses the target. They are checked on live trades and quote refreshes.",
    ));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    body.append(&detail);

    body.append(&super::section_label("NEW ALERT"));
    let form = gtk4::Box::new(Orientation::Horizontal, 8);
    let symbol_entry = Entry::new();
    symbol_entry.set_width_chars(8);
    symbol_entry.set_text(&state.borrow().selected);
    let condition = DropDown::from_strings(&["Above", "Below"]);
    condition.set_valign(gtk4::Align::Center);
    let price_entry = Entry::new();
    price_entry.set_width_chars(12);
    price_entry.set_placeholder_text(Some("Price"));
    if let Some(price) = seed_price(state) {
        price_entry.set_text(&format!("{price:.2}"));
    }
    let add = Button::with_label("Add alert");
    add.add_css_class("suggested-action");
    form.append(&symbol_entry);
    form.append(&condition);
    form.append(&price_entry);
    form.append(&add);
    body.append(&form);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_visible(false);
    body.append(&error);

    body.append(&super::section_label("ACTIVE"));
    let active_list = gtk4::Box::new(Orientation::Vertical, 4);
    let active_scroll = ScrolledWindow::new();
    active_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    active_scroll.set_min_content_height(110);
    active_scroll.set_child(Some(&active_list));
    body.append(&active_scroll);

    body.append(&super::section_label("TRIGGERED"));
    let history_list = gtk4::Box::new(Orientation::Vertical, 4);
    let history_scroll = ScrolledWindow::new();
    history_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    history_scroll.set_min_content_height(150);
    history_scroll.set_child(Some(&history_list));
    body.append(&history_scroll);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let test = Button::with_label("Test alert");
    test.add_css_class("flat");
    test.set_tooltip_text(Some("Send a test desktop notification"));
    let clear = Button::with_label("Clear history");
    clear.add_css_class("flat");
    let close = Button::with_label("Close");
    actions.append(&test);
    actions.append(&clear);
    actions.append(&close);
    body.append(&actions);

    let test_status = Label::new(None);
    test_status.add_css_class("settings-row-detail");
    test_status.set_xalign(0.0);
    test_status.set_visible(false);
    body.append(&test_status);
    dialog.set_child(Some(&body));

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
                let key = (state.selected.clone(), state.timeframe);
                let price = state
                    .bars
                    .get(&key)
                    .and_then(|bars| bars.last())
                    .map(|bar| alpa_chart::to_f64(bar.close))
                    .unwrap_or(0.0);
                (state.selected.clone(), price)
            };
            let delivered = notify_test(&symbol, price);
            tracing::debug!(delivered, "test alert notification");
            test_status.set_markup(if delivered {
                "<span foreground=\"#34d399\">Test notification sent.</span>"
            } else {
                "<span foreground=\"#f5b544\">No desktop notification service in this session.</span>"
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
            let symbol = symbol_entry.text().to_string().trim().to_ascii_uppercase();
            if symbol.is_empty()
                || symbol.len() > 16
                || !symbol.chars().all(|character| {
                    character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
                })
            {
                show_error(&error, "Enter a valid symbol.");
                return;
            }
            let in_watchlist = st
                .borrow()
                .watchlists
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
    let key = (state.selected.clone(), state.timeframe);
    state
        .bars
        .get(&key)
        .and_then(|bars| bars.last())
        .map(|bar| alpa_chart::to_f64(bar.close))
}

fn show_error(label: &Label, message: &str) {
    label.set_markup(&format!(
        "<span foreground=\"#f87171\">{}</span>",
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
