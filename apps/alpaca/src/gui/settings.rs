//! Settings dialog and layout helpers.

use super::*;
use crate::gui::dev_actions;
use crate::gui::theme;

pub(crate) fn open_settings(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    let frame = chrome::dialog(parent, "Settings", 480, 760, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Settings"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let (feed, market_data, refresh_secs) = {
        let state = state.borrow();
        (state.feed, state.market_data, state.refresh_secs)
    };

    body.append(&section_label("MARKET DATA"));

    let source_dd = DropDown::from_strings(&["Alpaca", "TradingView (unofficial)"]);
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
            if state.market_data == next {
                return;
            }
            state.market_data = next;
            state.loading = true;
            state.measure = None;
            state.bars.clear();
            state.chart_bars.clear();
            state.quotes.clear();
            state.dirty_quotes.clear();
            let feed = state.feed;
            let refresh_secs = state.refresh_secs;
            let account_refresh_secs = state.account_refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: next,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Source",
        "TradingView guest data is unofficial and may be delayed. Account, positions, orders, and equity stay on Alpaca.",
        &source_dd,
    ));

    let tv_account = state
        .borrow()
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
                        state.tv_account = session.as_ref().map(|session| session.label());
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
            state.tv_account = session.as_ref().map(|session| session.label());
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
                state.tv_account = None;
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

    let feed_dd = DropDown::from_strings(&["IEX", "SIP"]);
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
            if state.feed == next {
                return;
            }
            state.feed = next;
            state.loading = true;
            state.measure = None;
            state.bars.clear();
            state.chart_bars.clear();
            let refresh_secs = state.refresh_secs;
            let account_refresh_secs = state.account_refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed: next,
                market_data: state.market_data,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Feed",
        "IEX is free. SIP requires a paid market-data subscription. Used only by the Alpaca source.",
        &feed_dd,
    ));

    let refresh_dd =
        DropDown::from_strings(&["10 seconds", "20 seconds", "30 seconds", "60 seconds"]);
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
            if state.refresh_secs == secs {
                return;
            }
            state.refresh_secs = secs;
            let feed = state.feed;
            let account_refresh_secs = state.account_refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.market_data,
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
        (state.account_refresh_secs, state.quote_refresh_secs)
    };
    let account_dd = DropDown::from_strings(&[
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
            if state.account_refresh_secs == secs {
                return;
            }
            state.account_refresh_secs = secs;
            let feed = state.feed;
            let refresh_secs = state.refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.market_data,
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

    let quote_dd = DropDown::from_strings(&[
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
            if state.quote_refresh_secs == secs {
                return;
            }
            state.quote_refresh_secs = secs;
            let feed = state.feed;
            let refresh_secs = state.refresh_secs;
            let account_refresh_secs = state.account_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                market_data: state.market_data,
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

    let scale_dd = DropDown::from_strings(&["100%", "110%", "125%", "150%"]);
    scale_dd.set_valign(gtk4::Align::Center);
    let current_scale = state.borrow().text_scale;
    let scale_index = ui_state::TEXT_SCALES
        .iter()
        .position(|value| *value == current_scale)
        .unwrap_or(0);
    scale_dd.set_selected(scale_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        scale_dd.connect_selected_notify(move |dropdown| {
            let Some(scale) = ui_state::TEXT_SCALES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.text_scale == scale {
                return;
            }
            state.text_scale = scale;
            drop(state);
            theme::install(&theme::active(), scale);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales app text immediately. Icons and chart drawing labels keep their fixed size.",
        &scale_dd,
    ));

    body.append(&theme_settings::appearance(parent, &dialog, state, options));

    body.append(&section_label("NEWS"));
    let news_settings = Button::with_label("Feeds and notifications…");
    news_settings.set_valign(gtk4::Align::Center);
    {
        let parent = parent.clone();
        let st = state.clone();
        let opts = options.clone();
        news_settings.connect_clicked(move |_| {
            super::news_settings::open(&parent, &st, &opts);
        });
    }
    body.append(&settings_row(
        "News",
        "RSS/Atom feeds, background refresh, and opt-in desktop notifications.",
        &news_settings,
    ));

    body.append(&section_label("CACHE"));
    let cache = alpa_client::BarsCache::discover();
    let cache_summary = Label::new(Some(&cache_stats_text(&cache)));
    cache_summary.add_css_class("settings-row-detail");
    cache_summary.set_xalign(0.0);
    cache_summary.set_wrap(true);
    cache_summary.set_max_width_chars(50);

    let clear_cache = Button::with_label("Clear");
    clear_cache.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Historical bars",
        "On-disk bars. The open chart stays loaded.",
        &clear_cache,
    ));
    body.append(&cache_summary);
    if let Some(root) = cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = cache.clone();
        let stats = cache_summary.clone();
        clear_cache.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    let equity_cache = alpa_client::EquityCache::discover();
    let equity_summary = Label::new(Some(&equity_cache_stats_text(&equity_cache)));
    equity_summary.add_css_class("settings-row-detail");
    equity_summary.set_xalign(0.0);
    equity_summary.set_wrap(true);
    equity_summary.set_max_width_chars(50);

    let clear_equity = Button::with_label("Clear");
    clear_equity.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Account equity",
        "Account-scoped, stored 0600. Clear to remove.",
        &clear_equity,
    ));
    body.append(&equity_summary);
    if let Some(root) = equity_cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = equity_cache.clone();
        let stats = equity_summary.clone();
        clear_equity.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    body.append(&section_label("WINDOW"));
    let decorations = if std::env::var("ALPA_NATIVE_DECORATIONS").as_deref() == Ok("1") {
        "Using the system title bar."
    } else {
        "Borderless chrome. Relaunch with ALPA_NATIVE_DECORATIONS=1 for system title bars."
    };
    let decorations_label = Label::new(Some(decorations));
    decorations_label.add_css_class("settings-row-detail");
    decorations_label.set_xalign(0.0);
    decorations_label.set_wrap(true);
    decorations_label.set_max_width_chars(50);
    body.append(&decorations_label);

    body.append(&section_label("KEYBINDS"));

    let keybind_status = Label::new(Some("Click a binding, then press the new key combination."));
    keybind_status.add_css_class("settings-row-detail");
    keybind_status.set_xalign(0.0);
    keybind_status.set_wrap(true);
    keybind_status.set_max_width_chars(54);
    body.append(&keybind_status);

    let capture: Rc<StdCell<Option<keybinds::Action>>> = Rc::new(StdCell::new(None));
    let keybind_buttons: Rc<RefCell<Vec<(keybinds::Action, Button)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let refresh_bindings: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let buttons = Rc::downgrade(&keybind_buttons);
        move || {
            let Some(buttons) = buttons.upgrade() else {
                return;
            };
            let state = state.borrow();
            for (action, button) in buttons.borrow().iter() {
                button.set_label(&state.keybinds.display(*action));
            }
        }
    });

    for action in keybinds::ALL_ACTIONS {
        let row = gtk4::Box::new(Orientation::Horizontal, 8);
        row.add_css_class("settings-row");

        let label = Label::new(Some(action.label()));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_wrap(true);
        label.set_max_width_chars(28);

        let binding = Button::with_label(&state.borrow().keybinds.display(*action));
        binding.add_css_class("flat");
        binding.add_css_class("shortcut-key");
        binding.set_tooltip_text(Some("Click, then press a new key combination"));
        binding.set_size_request(150, -1);
        {
            let capture = capture.clone();
            let status = keybind_status.clone();
            let refresh = refresh_bindings.clone();
            binding.connect_clicked(move |button| {
                refresh();
                capture.set(Some(*action));
                button.set_label("Press keys…");
                status.set_text(&format!(
                    "Press a new binding for {}. Esc cancels.",
                    action.label()
                ));
            });
        }

        let reset = Button::from_icon_name("edit-undo-symbolic");
        reset.add_css_class("flat");
        reset.set_tooltip_text(Some("Reset this binding"));
        {
            let st = state.clone();
            let options = options.clone();
            let status = keybind_status.clone();
            let refresh = refresh_bindings.clone();
            reset.connect_clicked(move |_| {
                st.borrow_mut().keybinds.reset(*action);
                persist(&options, &st);
                refresh();
                status.set_text(&format!("Reset {}.", action.label()));
            });
        }

        keybind_buttons
            .borrow_mut()
            .push((*action, binding.clone()));
        row.append(&label);
        row.append(&binding);
        row.append(&reset);
        body.append(&row);
    }

    let reset_all = Button::with_label("Reset all");
    reset_all.set_halign(gtk4::Align::End);
    {
        let st = state.clone();
        let options = options.clone();
        let status = keybind_status.clone();
        let refresh = refresh_bindings.clone();
        reset_all.connect_clicked(move |_| {
            st.borrow_mut().keybinds.reset_all();
            persist(&options, &st);
            refresh();
            status.set_text("All bindings reset to defaults.");
        });
    }
    let reset_row = gtk4::Box::new(Orientation::Horizontal, 0);
    reset_row.set_halign(gtk4::Align::End);
    reset_row.append(&reset_all);
    body.append(&reset_row);

    body.append(&section_label("FIXED SHORTCUTS"));
    for (keys, action) in [
        ("Esc", "Close dialogs"),
        ("Delete", "Remove focused watchlist symbol"),
        ("Scroll", "Zoom the price chart"),
    ] {
        body.append(&shortcut_row(keys, action));
    }

    let done = Button::with_label("Done");
    done.add_css_class("suggested-action");
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }

    let footer = gtk4::Box::new(Orientation::Horizontal, 0);
    footer.add_css_class("settings-footer");
    footer.set_margin_top(8);
    footer.set_margin_bottom(14);
    footer.set_margin_start(20);
    footer.set_margin_end(20);
    footer.set_halign(gtk4::Align::End);
    footer.append(&done);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    scroll.set_vexpand(true);

    let outer = gtk4::Box::new(Orientation::Vertical, 0);
    outer.append(&scroll);
    outer.append(&gtk4::Separator::new(Orientation::Horizontal));
    outer.append(&footer);
    frame.content.append(&outer);

    {
        let dialog_for_keys = dialog.clone();
        let capture_for_keys = capture.clone();
        let state_for_keys = state.clone();
        let options_for_keys = options.clone();
        let status_for_keys = keybind_status.clone();
        let refresh_for_keys = refresh_bindings.clone();
        let keybind_owner = keybind_buttons.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let _ = &keybind_owner;
            if let Some(action) = capture_for_keys.get() {
                if key == gtk4::gdk::Key::Escape {
                    capture_for_keys.set(None);
                    refresh_for_keys();
                    status_for_keys.set_text("Binding cancelled.");
                    return glib::Propagation::Stop;
                }
                let Some(binding) = keybinds::Binding::from_event(key, modifiers) else {
                    return glib::Propagation::Stop;
                };
                let result = {
                    let mut state = state_for_keys.borrow_mut();
                    state.keybinds.set_binding(action, binding.clone())
                };
                match result {
                    Ok(()) => {
                        persist(&options_for_keys, &state_for_keys);
                        status_for_keys.set_text(&format!(
                            "{} set to {}.",
                            action.label(),
                            binding.display()
                        ));
                    }
                    Err(other) => status_for_keys.set_text(&format!(
                        "{} is already used by {}.",
                        binding.display(),
                        other.label()
                    )),
                }
                capture_for_keys.set(None);
                refresh_for_keys();
                return glib::Propagation::Stop;
            }
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dev_actions::register_settings(dialog.clone());
    dialog.connect_destroy(|_| dev_actions::clear_settings());

    dialog.present();
}

pub(crate) fn section_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    label.set_margin_top(4);
    label
}

pub(crate) fn settings_row(
    title: &str,
    description: &str,
    control: &impl IsA<gtk4::Widget>,
) -> gtk4::Box {
    let text = gtk4::Box::new(Orientation::Vertical, 2);
    text.set_hexpand(true);
    let name = Label::new(Some(title));
    name.add_css_class("settings-row-title");
    name.set_xalign(0.0);
    let detail = Label::new(Some(description));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    detail.set_max_width_chars(42);
    text.append(&name);
    text.append(&detail);

    let row = gtk4::Box::new(Orientation::Horizontal, 12);
    row.add_css_class("settings-row");
    row.append(&text);
    row.append(control);
    row
}

pub(crate) fn shortcut_row(keys: &str, action: &str) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 12);
    let key = Label::new(Some(keys));
    key.add_css_class("shortcut-key");
    key.set_xalign(0.0);
    key.set_width_chars(12);
    let action = Label::new(Some(action));
    action.add_css_class("settings-row-detail");
    action.set_xalign(0.0);
    row.append(&key);
    row.append(&action);
    row
}

pub(crate) fn equity_cache_stats_text(cache: &alpa_client::EquityCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

pub(crate) fn cache_stats_text(cache: &alpa_client::BarsCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

pub(crate) fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}
