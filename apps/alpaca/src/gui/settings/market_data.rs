//! Market data, account, fundamentals, and refresh settings.

use crate::gui::engine::Command;
use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use alpa_domain::Feed;
use gtk4::prelude::*;
use gtk4::{glib, Button, Entry, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use super::{section_label, settings_row};

pub(crate) fn build(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    let (feed, market_data, refresh_secs) = {
        let state = state.borrow();
        (
            state.settings.feed,
            state.settings.market_data,
            state.settings.refresh_secs,
        )
    };

    body.append(&section_label("SOURCE"));

    let source_dd = crate::gui::widgets::custom_drop_down(&["Alpaca", "TradingView (unofficial)"]);
    source_dd.set_valign(gtk4::Align::Center);
    source_dd.set_selected(if market_data == ui_state::MarketDataSource::TradingView {
        1
    } else {
        0
    });
    {
        let st = state.clone();
        let options = options.clone();
        source_dd.connect_selected_notify(move |dropdown| {
            let next = if dropdown.selected() == 1 {
                ui_state::MarketDataSource::TradingView
            } else {
                ui_state::MarketDataSource::Alpaca
            };
            let mut state = st.borrow_mut();
            if state.settings.market_data == next {
                return;
            }
            crate::gui::replay::exit_context(&mut state);
            state.settings.market_data = next;
            state.loading = true;
            state.viewport.measure = None;
            state.series.bars.clear();
            state.chart_bars.clear();
            state.series.quotes.clear();
            state.series.dirty.clear();
            let feed = state.settings.feed;
            let refresh_secs = state.settings.refresh_secs;
            let account_refresh_secs = state.settings.account_refresh_secs;
            let quote_refresh_secs = state.settings.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: next,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
            crate::gui::watch_sort_data::refresh_soon(true);
        });
    }
    body.append(&settings_row(
        "Source",
        "TradingView guest data is unofficial and may be delayed. Account, positions, orders, and equity stay on Alpaca.",
        &source_dd,
    ));

    body.append(&section_label("FUNDAMENTALS"));

    let fundamentals_labels = ui_state::FundamentalsSource::ALL.map(|source| source.label());
    let fundamentals_dd = crate::gui::widgets::custom_drop_down(&fundamentals_labels);
    fundamentals_dd.set_valign(gtk4::Align::Center);
    fundamentals_dd.set_selected(
        ui_state::FundamentalsSource::ALL
            .iter()
            .position(|source| *source == state.borrow().settings.local_fundamentals)
            .unwrap_or(0) as u32,
    );
    let key_status = Label::new(Some(&crate::fundamentals::status(options)));
    key_status.add_css_class("settings-row-detail");
    key_status.set_xalign(1.0);
    {
        let st = state.clone();
        let options = options.clone();
        let key_status = key_status.clone();
        fundamentals_dd.connect_selected_notify(move |dropdown| {
            let Some(next) = ui_state::FundamentalsSource::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.settings.local_fundamentals == next {
                return;
            }
            state.settings.local_fundamentals = next;
            drop(state);
            persist(&options, &st);
            crate::gui::watch_sort_data::refresh_soon(true);
            crate::gui::screener::refresh_open();
            key_status.set_text(&crate::fundamentals::status(&options));
        });
    }
    body.append(&settings_row(
        "Screener fundamentals",
        "Local screens derive price, volume, and indicators from Alpaca bars. Turning this on fills name, market cap, P/E, dividend yield, and sector. TradingView's public scanner is unofficial and delayed; Finnhub's free API needs your own key.",
        &fundamentals_dd,
    ));

    let key_entry = Entry::new();
    key_entry.set_placeholder_text(Some("Finnhub API key"));
    key_entry.set_input_purpose(gtk4::InputPurpose::Password);
    key_entry.set_visibility(false);
    key_entry.set_width_chars(14);
    let save_key = Button::with_label("Save");
    let clear_key = Button::with_label("Clear");
    let key_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    key_controls.append(&key_entry);
    key_controls.append(&save_key);
    key_controls.append(&clear_key);
    key_status.set_xalign(1.0);
    let key_row = gtk4::Box::new(Orientation::Vertical, 4);
    key_row.set_valign(gtk4::Align::Center);
    key_row.append(&key_controls);
    key_row.append(&key_status);
    {
        let options = options.clone();
        let entry = key_entry.clone();
        let label = key_status.clone();
        save_key.connect_clicked(move |_| {
            match crate::fundamentals::save_key(&options, &entry.text()) {
                Ok(()) => {
                    entry.set_text("");
                    label.set_text(&crate::fundamentals::status(&options));
                    crate::gui::watch_sort_data::refresh_soon(true);
                }
                Err(error) => label.set_text(&format!("Save failed: {error}")),
            }
        });
    }
    {
        let options = options.clone();
        let entry = key_entry.clone();
        let label = key_status.clone();
        clear_key.connect_clicked(move |_| match crate::fundamentals::clear_key(&options) {
            Ok(()) => {
                entry.set_text("");
                label.set_text(&crate::fundamentals::status(&options));
                crate::gui::watch_sort_data::refresh_soon(true);
            }
            Err(error) => label.set_text(&format!("Clear failed: {error}")),
        });
    }
    body.append(&settings_row(
        "Finnhub API key",
        "Stored in the configured secret backend; FINNHUB_API_KEY overrides it. The free plan allows 60 calls a minute, so the first scan of a page is slower and then cached.",
        &key_row,
    ));

    body.append(&section_label("ACCOUNT & FEED"));

    let tv_account = state
        .borrow()
        .account
        .tv_account
        .clone()
        .unwrap_or_else(|| "Guest".to_string());
    let tv_account_label = Label::new(Some(&tv_account));
    tv_account_label.add_css_class("settings-row-detail");
    tv_account_label.set_xalign(1.0);
    let sign_in = Button::with_label("Sign in");
    let reload = Button::with_label("Reload");
    let sign_out = Button::with_label("Sign out");
    {
        let st = state.clone();
        let options = options.clone();
        let label = tv_account_label.clone();
        sign_in.connect_clicked(move |_| {
            label.set_text("Waiting for browser…");
            let (tx, rx) = async_channel::bounded::<Result<(), String>>(1);
            let worker_options = options.clone();
            std::thread::spawn(move || {
                let _ = tx.send_blocking(crate::tv_login::run_login_subprocess(&worker_options));
            });
            let st = st.clone();
            let options = options.clone();
            let label = label.clone();
            glib::spawn_future_local(async move {
                let Ok(result) = rx.recv().await else {
                    return;
                };
                match result {
                    Ok(()) => {
                        let session = crate::tv_session::load(&options).ok().flatten();
                        let text = session
                            .as_ref()
                            .map(|session| session.label())
                            .unwrap_or_else(|| "Guest".to_string());
                        label.set_text(&text);
                        let mut state = st.borrow_mut();
                        state.account.tv_account = session.as_ref().map(|session| session.label());
                        let _ = state
                            .commands
                            .try_send(Command::ReloadTradingViewSession { session });
                    }
                    Err(error) => label.set_text(&format!("Sign-in failed: {error}")),
                }
            });
        });
    }
    {
        let st = state.clone();
        let options = options.clone();
        let label = tv_account_label.clone();
        reload.connect_clicked(move |_| {
            let session = crate::tv_session::load(&options).ok().flatten();
            let text = session
                .as_ref()
                .map(|session| session.label())
                .unwrap_or_else(|| "Guest".to_string());
            label.set_text(&text);
            let mut state = st.borrow_mut();
            state.account.tv_account = session.as_ref().map(|session| session.label());
            let _ = state
                .commands
                .try_send(Command::ReloadTradingViewSession { session });
        });
    }
    {
        let st = state.clone();
        let options = options.clone();
        let label = tv_account_label.clone();
        sign_out.connect_clicked(move |_| match crate::tv_session::clear(&options) {
            Ok(_) => {
                label.set_text("Guest");
                let mut state = st.borrow_mut();
                state.account.tv_account = None;
                let _ = state
                    .commands
                    .try_send(Command::ReloadTradingViewSession { session: None });
            }
            Err(error) => label.set_text(&format!("Sign-out failed: {error}")),
        });
    }
    let account_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    account_controls.set_valign(gtk4::Align::Center);
    account_controls.append(&tv_account_label);
    account_controls.append(&sign_in);
    account_controls.append(&reload);
    account_controls.append(&sign_out);
    body.append(&settings_row(
        "TradingView account",
        "Sign in through TradingView's browser page. Sessions are stored in the configured secret backend; Reload applies a session created from the CLI.",
        &account_controls,
    ));

    let feed_dd = crate::gui::widgets::custom_drop_down(&["IEX", "SIP"]);
    feed_dd.set_valign(gtk4::Align::Center);
    feed_dd.set_selected(if feed == Feed::Sip { 1 } else { 0 });
    {
        let st = state.clone();
        let options = options.clone();
        feed_dd.connect_selected_notify(move |dropdown| {
            let next = if dropdown.selected() == 1 {
                Feed::Sip
            } else {
                Feed::Iex
            };
            let mut state = st.borrow_mut();
            if state.settings.feed == next {
                return;
            }
            crate::gui::replay::exit_context(&mut state);
            state.settings.feed = next;
            state.loading = true;
            state.viewport.measure = None;
            state.series.bars.clear();
            state.chart_bars.clear();
            let refresh_secs = state.settings.refresh_secs;
            let account_refresh_secs = state.settings.account_refresh_secs;
            let quote_refresh_secs = state.settings.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed: next,
                market_data: state.settings.market_data,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
            crate::gui::watch_sort_data::refresh_soon(true);
        });
    }
    body.append(&settings_row(
        "Feed",
        "IEX is free. SIP requires a paid market-data subscription. Used only by the Alpaca source.",
        &feed_dd,
    ));

    body.append(&section_label("REFRESH"));

    let refresh_dd = crate::gui::widgets::custom_drop_down(&[
        "10 seconds",
        "20 seconds",
        "30 seconds",
        "60 seconds",
    ]);
    refresh_dd.set_valign(gtk4::Align::Center);
    let refresh_index = ui_state::REFRESH_OPTIONS
        .iter()
        .position(|value| *value == refresh_secs)
        .unwrap_or(2);
    refresh_dd.set_selected(refresh_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        refresh_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.settings.refresh_secs == secs {
                return;
            }
            state.settings.refresh_secs = secs;
            let feed = state.settings.feed;
            let account_refresh_secs = state.settings.account_refresh_secs;
            let quote_refresh_secs = state.settings.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.settings.market_data,
                refresh_secs: secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Chart refresh",
        "Chart polling interval. Alpaca reconciles REST with live trades; TradingView streams live bars and reconciles history in the background.",
        &refresh_dd,
    ));

    let (account_refresh_secs, quote_refresh_secs) = {
        let state = state.borrow();
        (
            state.settings.account_refresh_secs,
            state.settings.quote_refresh_secs,
        )
    };
    let account_dd = crate::gui::widgets::custom_drop_down(&[
        "5 seconds",
        "10 seconds",
        "20 seconds",
        "30 seconds",
        "60 seconds",
    ]);
    account_dd.set_valign(gtk4::Align::Center);
    account_dd.set_selected(
        ui_state::ACCOUNT_REFRESH_OPTIONS
            .iter()
            .position(|value| *value == account_refresh_secs)
            .unwrap_or(1) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        account_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::ACCOUNT_REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.settings.account_refresh_secs == secs {
                return;
            }
            state.settings.account_refresh_secs = secs;
            let feed = state.settings.feed;
            let refresh_secs = state.settings.refresh_secs;
            let quote_refresh_secs = state.settings.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.settings.market_data,
                refresh_secs,
                account_refresh_secs: secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Account refresh",
        "Positions, orders, account, and clock. Held-symbol prices also stream over WebSocket.",
        &account_dd,
    ));

    let quote_dd = crate::gui::widgets::custom_drop_down(&[
        "10 seconds",
        "15 seconds",
        "30 seconds",
        "60 seconds",
        "120 seconds",
    ]);
    quote_dd.set_valign(gtk4::Align::Center);
    quote_dd.set_selected(
        ui_state::QUOTE_REFRESH_OPTIONS
            .iter()
            .position(|value| *value == quote_refresh_secs)
            .unwrap_or(3) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        quote_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::QUOTE_REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.settings.quote_refresh_secs == secs {
                return;
            }
            state.settings.quote_refresh_secs = secs;
            let feed = state.settings.feed;
            let refresh_secs = state.settings.refresh_secs;
            let account_refresh_secs = state.settings.account_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.settings.market_data,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs: secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Quote fallback",
        "Watchlist quote cadence when an Alpaca live stream is unavailable. TradingView rows update from its guest stream while selected.",
        &quote_dd,
    ));

    body
}
