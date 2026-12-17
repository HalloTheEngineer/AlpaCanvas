//! Settings dialog and layout helpers.

use super::*;
use crate::gui::dev_actions;
use crate::gui::theme;

pub(crate) fn open_settings(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    let frame = chrome::dialog(parent, "Settings", 560, 840, true, true, false);
    // The keybind editor consumes Escape to cancel a capture first.
    frame.set_escape_closes(false);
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

    let fundamentals_labels = ui_state::FundamentalsSource::ALL.map(|source| source.label());
    let fundamentals_dd = DropDown::from_strings(&fundamentals_labels);
    fundamentals_dd.set_valign(gtk4::Align::Center);
    fundamentals_dd.set_selected(
        ui_state::FundamentalsSource::ALL
            .iter()
            .position(|source| *source == state.borrow().local_fundamentals)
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
            if state.local_fundamentals == next {
                return;
            }
            state.local_fundamentals = next;
            drop(state);
            persist(&options, &st);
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
            }
            Err(error) => label.set_text(&format!("Clear failed: {error}")),
        });
    }
    body.append(&settings_row(
        "Finnhub API key",
        "Stored in the configured secret backend; FINNHUB_API_KEY overrides it. The free plan allows 60 calls a minute, so the first scan of a page is slower and then cached.",
        &key_row,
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
            theme::install(&theme::active(), scale, st.borrow().look);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales app text immediately. Icons and chart drawing labels keep their fixed size.",
        &scale_dd,
    ));

    let font_dd = DropDown::from_strings(&ui_state::FontPreset::ALL.map(|preset| preset.label()));
    font_dd.set_valign(gtk4::Align::Center);
    font_dd.set_selected(
        ui_state::FontPreset::ALL
            .iter()
            .position(|preset| *preset == state.borrow().font)
            .unwrap_or(0) as u32,
    );
    let family = state.borrow().font.ui_family();
    let font_preview = font_settings::preview_label("Markets now · AlpaCanvas 123", family);
    let font_field = gtk4::Box::new(Orientation::Vertical, 4);
    font_field.append(&font_dd);
    font_field.append(&font_preview);
    {
        let st = state.clone();
        let options = options.clone();
        let preview = font_preview.clone();
        font_dd.connect_selected_notify(move |dropdown| {
            let Some(preset) = ui_state::FontPreset::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().font == preset {
                return;
            }
            let scale = st.borrow().text_scale;
            let look = st.borrow().look;
            {
                let mut state = st.borrow_mut();
                state.font = preset;
            }
            fonts::set(preset);
            font_settings::set_preview_family(&preview, preset.ui_family());
            theme::install(&theme::active(), scale, look);
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Font",
        "Bundled fonts apply immediately to interface text and symbols. The sample updates with the chosen family.",
        &font_field,
    ));
    body.append(&font_settings::numeric_row(state, options));

    let logo_dd =
        DropDown::from_strings(&ui_state::LogoProvider::ALL.map(|provider| provider.label()));
    logo_dd.set_valign(gtk4::Align::Center);
    logo_dd.set_selected(
        ui_state::LogoProvider::ALL
            .iter()
            .position(|provider| *provider == state.borrow().logo_provider)
            .unwrap_or(0) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        logo_dd.connect_selected_notify(move |dropdown| {
            let Some(provider) = ui_state::LogoProvider::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().logo_provider == provider {
                return;
            }
            {
                let mut state = st.borrow_mut();
                state.logo_provider = provider;
            }
            logos::set_provider(provider);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Ticker logos",
        "Elbstream returns PNG logos. TradingView resolves ticker logoids and caches its SVG logos locally.",
        &logo_dd,
    ));

    body.append(&watch_settings::appearance(state, options));

    let (theme_section, refresh_theme) =
        theme_settings::appearance(parent, &dialog, state, options);
    body.append(&chart_settings::appearance(state, options));
    body.append(&motion_settings::appearance(state, options, parent));
    body.append(&look_settings::appearance(state, options, refresh_theme));
    body.append(&theme_section);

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

    let keybind_editor = super::keybind_editor::build(&body, state, options);

    body.append(&section_label("FIXED SHORTCUTS"));
    for (keys, action) in [("Esc", "Close dialogs"), ("Scroll", "Zoom the price chart")] {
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
        let editor_for_keys = keybind_editor.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if editor_for_keys.handle_key(key, modifiers) {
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
