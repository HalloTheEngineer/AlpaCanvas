//! Settings for RSS feeds, notifications, and subscriptions.

use crate::gui::engine::Command;
use crate::gui::persist::persist;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::{chrome, AppState};
use alpa_client::ResolveOptions;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Button, Label, Orientation};

use super::news::{NewsPrefs, NewsScope};
use super::settings::{section_label, settings_row};
use alpa_feeds::FeedConfig;
use gtk4::glib::WeakRef;
use gtk4::Entry;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static DIALOG: RefCell<Option<WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
}

type RebuildSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

const POLL_OPTIONS: [(u64, &str); 5] = [
    (120, "2 min"),
    (300, "5 min"),
    (600, "10 min"),
    (900, "15 min"),
    (1800, "30 min"),
];

fn commit(state: &Rc<RefCell<AppState>>, options: &ResolveOptions, prefs: &NewsPrefs) {
    let prefs = prefs.clone().normalize();
    {
        let mut state = state.borrow_mut();
        state.news.prefs = prefs.clone();
        let _ = state.commands.try_send(Command::SetNews { prefs });
    }
    persist(options, state);
}

fn label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-row-title");
    label.set_xalign(0.0);
    label
}

fn detail(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-row-detail");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

pub(crate) fn open(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    if super::settings::focus_news_page() {
        return;
    }
    let existing = DIALOG.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()));
    if let Some(dialog) = existing.filter(|dialog| dialog.is_visible()) {
        dialog.present();
        return;
    }
    DIALOG.with(|slot| *slot.borrow_mut() = None);
    let frame = chrome::dialog(
        parent,
        "News feeds and notifications",
        560,
        720,
        true,
        true,
        false,
    );
    let dialog = frame.window.clone();
    DIALOG.with(|slot| {
        let weak = WeakRef::new();
        weak.set(Some(&dialog));
        *slot.borrow_mut() = Some(weak);
    });
    dialog.connect_close_request(|_| {
        DIALOG.with(|slot| *slot.borrow_mut() = None);
        glib::Propagation::Proceed
    });
    dialog.connect_destroy(|_| DIALOG.with(|slot| *slot.borrow_mut() = None));

    let body = content(state, options);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let done = Button::with_label("Done");
    done.add_css_class("suggested-action");
    done.set_halign(gtk4::Align::End);
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }
    body.append(&done);

    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    scroll.set_vexpand(true);
    frame.content.append(&scroll);
    dialog.present();
}

/// Close the standalone editor before embedding its form in Settings.
pub(crate) fn close_standalone() {
    let dialog = DIALOG.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()));
    if let Some(dialog) = dialog {
        dialog.close();
    }
    DIALOG.with(|slot| *slot.borrow_mut() = None);
}

/// Build the shared News form for the Settings page and standalone dialog.
pub(crate) fn content(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.append(&detail(
        "Feeds and news are refreshed while AlpaCanvas is open. Notifications are off until you enable them; quiet hours use your system time.",
    ));

    let prefs: Rc<RefCell<NewsPrefs>> =
        Rc::new(RefCell::new(state.borrow().news.prefs.clone().normalize()));

    body.append(&section_label("NOTIFICATIONS"));

    let notifications = crate::gui::widgets::switch();
    notifications.set_active(prefs.borrow().notifications);
    notifications.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        notifications.connect_active_notify(move |switch| {
            prefs.borrow_mut().notifications = switch.is_active();
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Desktop notifications",
        "Opt in to native notifications for new matching stories.",
        &notifications,
    ));

    let poll = crate::gui::widgets::custom_drop_down(
        &POLL_OPTIONS
            .iter()
            .map(|(_, text)| *text)
            .collect::<Vec<_>>(),
    );
    poll.set_valign(gtk4::Align::Center);
    let index = POLL_OPTIONS
        .iter()
        .position(|(secs, _)| *secs == prefs.borrow().poll_secs)
        .unwrap_or(1);
    poll.set_selected(index as u32);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        poll.connect_selected_notify(move |dropdown| {
            if let Some((secs, _)) = POLL_OPTIONS.get(dropdown.selected() as usize) {
                prefs.borrow_mut().poll_secs = *secs;
                commit(&st, &opts, &prefs.borrow());
            }
        });
    }
    body.append(&settings_row(
        "Refresh interval",
        "How often new headlines are fetched in the background.",
        &poll,
    ));

    let gap = gtk4::SpinButton::with_range(15.0, 900.0, 15.0);
    gap.set_value(prefs.borrow().gap_secs as f64);
    gap.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        gap.connect_value_changed(move |spin| {
            prefs.borrow_mut().gap_secs = spin.value() as u64;
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Minimum gap",
        "Seconds between notifications. Bursts are combined into one message.",
        &gap,
    ));

    let maximum = gtk4::SpinButton::with_range(1.0, 30.0, 1.0);
    maximum.set_value(prefs.borrow().max_per_hour as f64);
    maximum.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        maximum.connect_value_changed(move |spin| {
            prefs.borrow_mut().max_per_hour = spin.value() as u32;
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Hourly limit",
        "Maximum notifications in any rolling hour.",
        &maximum,
    ));

    let quiet = crate::gui::widgets::switch();
    quiet.set_active(prefs.borrow().quiet_enabled);
    quiet.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        quiet.connect_active_notify(move |switch| {
            prefs.borrow_mut().quiet_enabled = switch.is_active();
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Quiet hours",
        "Suppress notifications in the window below.",
        &quiet,
    ));

    let start = Entry::new();
    start.set_text(&prefs.borrow().quiet_start);
    start.set_width_chars(5);
    start.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        start.connect_changed(move |entry| {
            prefs.borrow_mut().quiet_start = entry.text().to_string();
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row("From", "Local time, 24-hour HH:MM.", &start));

    let end = Entry::new();
    end.set_text(&prefs.borrow().quiet_end);
    end.set_width_chars(5);
    end.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        end.connect_changed(move |entry| {
            prefs.borrow_mut().quiet_end = entry.text().to_string();
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row("To", "Local time, 24-hour HH:MM.", &end));

    let status = detail("");
    let test = Button::with_label("Send test notification");
    test.set_valign(gtk4::Align::Center);
    {
        let status = status.clone();
        test.connect_clicked(move |_| {
            let app = super::news_notify::application();
            if app.as_ref().is_none_or(|app| !app.is_registered()) {
                status.set_text("No application registration; notification unavailable.");
                return;
            }
            let notification = gtk4::gio::Notification::new("AlpaCanvas test news");
            notification.set_body(Some("Notifications are working."));
            if let Some(app) = app {
                app.send_notification(Some("alpacanvas-news-test"), &notification);
            }
            status.set_text("Test notification sent.");
        });
    }
    body.append(&settings_row(
        "Test",
        "Send a sample notification with the current settings.",
        &test,
    ));
    body.append(&status);

    body.append(&section_label("SUBSCRIPTIONS"));

    let scope = crate::gui::widgets::custom_drop_down(&[
        NewsScope::Selected.label(),
        NewsScope::Watchlist.label(),
    ]);
    scope.set_valign(gtk4::Align::Center);
    scope.set_selected(if prefs.borrow().scope == NewsScope::Watchlist {
        1
    } else {
        0
    });
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        scope.connect_selected_notify(move |dropdown| {
            prefs.borrow_mut().scope = if dropdown.selected() == 1 {
                NewsScope::Watchlist
            } else {
                NewsScope::Selected
            };
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Scope",
        "Which symbols can trigger a notification.",
        &scope,
    ));

    let keyword = Entry::new();
    keyword.set_text(&prefs.borrow().keyword);
    keyword.set_placeholder_text(Some("Optional keyword"));
    keyword.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let opts = options.clone();
        let prefs = prefs.clone();
        keyword.connect_changed(move |entry| {
            prefs.borrow_mut().keyword = entry.text().to_string();
            commit(&st, &opts, &prefs.borrow());
        });
    }
    body.append(&settings_row(
        "Keyword",
        "Only notify when the headline, summary, or symbol contains this text.",
        &keyword,
    ));

    for (name, description, which) in [
        ("Alpaca", "Headlines from the Alpaca news endpoint.", 0u8),
        ("TradingView", "Public TradingView headlines.", 1),
        ("RSS feeds", "Articles from the feeds below.", 2),
    ] {
        let switch = crate::gui::widgets::switch();
        let active = {
            let prefs = prefs.borrow();
            match which {
                0 => prefs.sources.alpaca,
                1 => prefs.sources.tradingview,
                _ => prefs.sources.rss,
            }
        };
        switch.set_active(active);
        switch.set_valign(gtk4::Align::Center);
        {
            let st = state.clone();
            let opts = options.clone();
            let prefs = prefs.clone();
            switch.connect_active_notify(move |control| {
                let enabled = control.is_active();
                {
                    let mut guard = prefs.borrow_mut();
                    match which {
                        0 => guard.sources.alpaca = enabled,
                        1 => guard.sources.tradingview = enabled,
                        _ => guard.sources.rss = enabled,
                    }
                }
                commit(&st, &opts, &prefs.borrow());
            });
        }
        body.append(&settings_row(name, description, &switch));
    }

    body.append(&section_label("FEEDS"));
    let feed_status = detail("");
    body.append(&feed_status);

    let feed_list = gtk4::Box::new(Orientation::Vertical, 8);
    feed_list.add_css_class("feed-list");
    body.append(&feed_list);

    let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
    let rebuild_slot_rows = rebuild_slot.clone();
    let feed_status_rows = feed_status.clone();
    let rebuild: Rc<dyn Fn()> = Rc::new({
        let feed_list = feed_list.clone();
        let prefs = prefs.clone();
        let st = state.clone();
        let opts = options.clone();
        move || {
            while let Some(child) = feed_list.first_child() {
                feed_list.remove(&child);
            }
            for (index, feed) in prefs.borrow().feeds.iter().enumerate() {
                let row = gtk4::Box::new(Orientation::Horizontal, 10);
                row.add_css_class("settings-row");
                row.add_css_class("feed-row");
                let badge = Label::new(Some("RSS"));
                badge.add_css_class("feed-badge");
                badge.set_valign(gtk4::Align::Center);
                row.append(&badge);
                let text = gtk4::Box::new(Orientation::Vertical, 2);
                text.set_hexpand(true);
                let title = label(&feed.title);
                let url = detail(&feed.url);
                url.set_ellipsize(pango::EllipsizeMode::Middle);
                url.set_max_width_chars(48);
                text.append(&title);
                text.append(&url);
                row.append(&text);

                let enabled = crate::gui::widgets::switch();
                enabled.set_active(feed.enabled);
                enabled.set_valign(gtk4::Align::Center);
                {
                    let prefs = prefs.clone();
                    let st = st.clone();
                    let opts = opts.clone();
                    let slot = rebuild_slot_rows.clone();
                    let rebuild: Rc<dyn Fn()> = Rc::new(move || {
                        if let Some(function) = slot.borrow().as_ref() {
                            function();
                        }
                    });
                    enabled.connect_active_notify(move |control| {
                        if let Some(feed) = prefs.borrow_mut().feeds.get_mut(index) {
                            feed.enabled = control.is_active();
                        }
                        commit(&st, &opts, &prefs.borrow());
                        rebuild();
                    });
                }
                row.append(&enabled);

                let remove = Button::with_label("Remove");
                remove.add_css_class("flat");
                remove.add_css_class("feed-remove");
                remove.set_valign(gtk4::Align::Center);
                remove.set_tooltip_text(Some("Remove this feed"));
                {
                    let prefs = prefs.clone();
                    let st = st.clone();
                    let opts = opts.clone();
                    let slot = rebuild_slot_rows.clone();
                    let rebuild: Rc<dyn Fn()> = Rc::new(move || {
                        if let Some(function) = slot.borrow().as_ref() {
                            function();
                        }
                    });
                    let status = feed_status_rows.clone();
                    remove.connect_clicked(move |_| {
                        prefs.borrow_mut().feeds.remove(index);
                        commit(&st, &opts, &prefs.borrow());
                        status.set_text("Feed removed.");
                        rebuild();
                    });
                }
                row.append(&remove);
                feed_list.append(&row);
            }
            if prefs.borrow().feeds.is_empty() {
                let empty = gtk4::Box::new(Orientation::Vertical, 4);
                empty.add_css_class("feed-empty");
                let title = label("No feeds configured yet");
                let hint = detail("Add an RSS or Atom URL below to include it in News.");
                empty.append(&title);
                empty.append(&hint);
                feed_list.append(&empty);
            }
        }
    });
    *rebuild_slot.borrow_mut() = Some(rebuild.clone());
    rebuild();

    let feed_url = Entry::new();
    feed_url.set_placeholder_text(Some("https://example.com/feed.xml"));
    feed_url.set_hexpand(true);
    let add = Button::with_label("Add feed");
    add.set_valign(gtk4::Align::Center);
    {
        let prefs = prefs.clone();
        let st = state.clone();
        let opts = options.clone();
        let slot = rebuild_slot.clone();
        let rebuild: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(function) = slot.borrow().as_ref() {
                function();
            }
        });
        let status = feed_status.clone();
        let entry = feed_url.clone();
        add.connect_clicked(move |_| match FeedConfig::from_url(&entry.text()) {
            Ok(feed) => {
                {
                    let mut guard = prefs.borrow_mut();
                    if guard.feeds.len() >= super::news::MAX_FEEDS {
                        status.set_text("Feed limit reached.");
                        return;
                    }
                    if guard.feeds.iter().any(|existing| existing.id == feed.id) {
                        status.set_text("That feed is already configured.");
                        return;
                    }
                    guard.feeds.push(feed);
                }
                commit(&st, &opts, &prefs.borrow());
                entry.set_text("");
                status.set_text("Feed added.");
                rebuild();
            }
            Err(error) => status.set_text(&format!("Invalid feed URL: {error}")),
        });
    }
    let add_row = gtk4::Box::new(Orientation::Horizontal, 8);
    add_row.add_css_class("feed-add-row");
    feed_url.add_css_class("feed-url");
    add_row.append(&feed_url);
    add_row.append(&add);
    body.append(&add_row);

    body
}
