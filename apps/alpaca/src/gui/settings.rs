//! Settings dialog and layout helpers.

use super::*;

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

    let (feed, refresh_secs) = {
        let state = state.borrow();
        (state.feed, state.refresh_secs)
    };

    body.append(&section_label("MARKET DATA"));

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
        "IEX is free. SIP requires a paid market-data subscription.",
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
        "REST reconciliation for chart bars. Live WebSocket trades still update the chart continuously.",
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
        "Watchlist snapshot cadence when WebSocket trades are unavailable. Cached batches are reused.",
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
            install_css(scale);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales app text immediately. Icons and chart drawing labels keep their fixed size.",
        &scale_dd,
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

    body.append(&section_label("SHORTCUTS"));
    for (keys, action) in [
        ("Ctrl+F  /", "Focus symbol search"),
        ("Ctrl+R  F5", "Refresh chart and quotes"),
        ("Ctrl+E", "Toggle Chart / Equity"),
        ("1 – 6", "Timeframes · equity ranges"),
        ("Delete", "Remove selected watchlist symbol"),
        ("Ctrl+,  F1", "Open settings"),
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
