//! Window top bar and its buttons.

use crate::gui::engine::StreamState;
use crate::gui::state as ui_state;
use crate::gui::theme::app_icon_name;
use crate::gui::updates::set_connection;
use crate::gui::{about, chrome};
use alpa_domain::Market;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Button, Image, Label, Orientation, Stack, WindowHandle};

use crate::gui::theme;

pub(crate) struct Topbar {
    pub(crate) topbar: gtk4::Box,
    pub(crate) subtitle: Label,
    pub(crate) badge: Label,
    pub(crate) warning: Label,
    pub(crate) connection: Label,
    pub(crate) search: Button,
    pub(crate) refresh: Button,
    pub(crate) refresh_stack: Stack,
    pub(crate) refresh_spinner: gtk4::Spinner,
    pub(crate) alerts_button: Button,
    pub(crate) sign_in: Button,
    pub(crate) settings_button: Button,
    pub(crate) devtools_button: Button,
}

pub(crate) fn build_topbar(
    window: &ApplicationWindow,
    borderless: bool,
    refresh_secs: u64,
    account_secs: u64,
    market: Market,
    look: ui_state::Look,
    strip: &gtk4::Box,
) -> Topbar {
    let title = Label::new(Some("AlpaCanvas"));
    title.add_css_class("app-title");
    title.set_xalign(0.0);
    let subtitle = Label::new(Some("starting…"));
    subtitle.add_css_class("app-subtitle");
    subtitle.set_xalign(0.0);
    subtitle.set_ellipsize(pango::EllipsizeMode::End);
    subtitle.set_width_chars(12);
    subtitle.set_max_width_chars(42);
    subtitle.set_hexpand(true);
    let title_box = gtk4::Box::new(Orientation::Vertical, 1);
    title_box.set_valign(gtk4::Align::Center);
    title_box.set_hexpand(true);
    title_box.append(&title);
    title_box.append(&subtitle);

    let badge = Label::new(None);
    badge.add_css_class("mode-badge");
    badge.set_markup(&format!(
        "<span foreground=\"{}\" weight=\"bold\">PAPER</span>",
        theme::up_hex()
    ));

    let warning = Label::new(None);
    warning.add_css_class("warning-label");
    warning.set_markup(&format!(
        "<span foreground=\"{}\" weight=\"bold\">⚠</span>",
        theme::warning_hex()
    ));
    warning.set_visible(false);

    let connection = Label::new(None);
    connection.add_css_class("connection-label");
    connection.set_ellipsize(pango::EllipsizeMode::End);
    connection.set_width_chars(8);
    connection.set_max_width_chars(16);
    set_connection(
        &connection,
        &StreamState::Connecting,
        refresh_secs,
        account_secs,
        market,
    );

    let search = Button::new();
    search.set_widget_name("asset-search-trigger");
    search.add_css_class("symbol-search");
    search.add_css_class("asset-search-trigger");
    search.set_hexpand(false);
    search.set_halign(gtk4::Align::Center);
    search.set_valign(gtk4::Align::Center);
    search.set_tooltip_text(Some("Search assets (Ctrl+F or /)"));
    let search_content = gtk4::Box::new(Orientation::Horizontal, 8);
    let search_icon = Image::from_icon_name("system-search-symbolic");
    crate::gui::ui_scale::pixel_size(&search_icon, 16);
    search_content.append(&search_icon);
    let search_label = Label::new(Some("Search"));
    search_label.set_xalign(0.0);
    search_label.set_hexpand(false);
    search_label.set_ellipsize(pango::EllipsizeMode::End);
    search_content.append(&search_label);
    let search_shortcut = Label::new(Some("/"));
    search_shortcut.add_css_class("asset-search-trigger-key");
    search_content.append(&search_shortcut);
    search.set_child(Some(&search_content));
    crate::gui::ui_scale::width_request(&search, 160);

    let refresh_icon = Image::from_icon_name("view-refresh-symbolic");
    let refresh_spinner = gtk4::Spinner::new();
    crate::gui::ui_scale::size_request(&refresh_spinner, 16, 16);
    let refresh_stack = gtk4::Stack::new();
    refresh_stack.add_named(&refresh_icon, Some("icon"));
    refresh_stack.add_named(&refresh_spinner, Some("spin"));
    refresh_stack.set_visible_child_name("icon");
    let refresh = Button::new();
    refresh.set_child(Some(&refresh_stack));
    refresh.add_css_class("toolbar-button");
    refresh.set_tooltip_text(Some("Refresh now"));

    let alerts_button = Button::from_icon_name("alarm-symbolic");
    alerts_button.add_css_class("toolbar-button");
    alerts_button.set_tooltip_text(Some("Price alerts"));

    let sign_in = Button::from_icon_name("avatar-default-symbolic");
    sign_in.add_css_class("toolbar-button");
    sign_in.set_tooltip_text(Some("Sign in or switch account"));

    let settings_button = Button::from_icon_name("emblem-system-symbolic");
    settings_button.add_css_class("toolbar-button");
    settings_button.set_tooltip_text(Some("Settings (Ctrl+,)"));
    let devtools_button = Button::from_icon_name("utilities-terminal-symbolic");
    devtools_button.add_css_class("toolbar-button");
    devtools_button.set_tooltip_text(Some("Developer network panel (Ctrl+Shift+D)"));

    let about_button = Button::from_icon_name("help-about-symbolic");
    about_button.add_css_class("toolbar-button");
    about_button.set_tooltip_text(Some("About AlpaCanvas"));

    let account = (look == ui_state::Look::TradingView).then(|| {
        let button = gtk4::MenuButton::new();
        button.set_icon_name("view-grid-symbolic");
        button.set_has_frame(false);
        button.add_css_class("toolbar-button");
        button.set_tooltip_text(Some("Account summary"));
        let body = gtk4::Box::new(Orientation::Vertical, 8);
        body.add_css_class("tv-account-popover");
        let heading = Label::new(Some("ACCOUNT"));
        heading.add_css_class("settings-section");
        heading.set_xalign(0.0);
        body.append(&heading);
        while let Some(child) = strip.first_child() {
            strip.remove(&child);
            body.append(&child);
        }
        let popover = gtk4::Popover::new();
        popover.set_child(Some(&body));
        button.set_popover(Some(&popover));
        button
    });

    let app_icon = Image::from_icon_name(app_icon_name());
    crate::gui::ui_scale::pixel_size(&app_icon, 28);
    app_icon.add_css_class("app-icon");

    let drag_box = gtk4::Box::new(Orientation::Horizontal, 10);
    drag_box.set_valign(gtk4::Align::Center);
    drag_box.set_hexpand(true);
    drag_box.append(&app_icon);
    drag_box.append(&title_box);

    let drag_handle = WindowHandle::new();
    drag_handle.add_css_class("title-drag");
    drag_handle.set_hexpand(true);
    drag_handle.set_child(Some(&drag_box));

    let topbar = gtk4::Box::new(Orientation::Horizontal, 10);
    topbar.add_css_class("topbar");
    topbar.append(&drag_handle);
    topbar.append(&connection);
    topbar.append(&warning);
    topbar.append(&badge);
    topbar.append(&search);
    topbar.append(&refresh);
    topbar.append(&alerts_button);
    topbar.append(&about_button);
    if let Some(account) = account {
        topbar.append(&account);
    }
    topbar.append(&settings_button);
    topbar.append(&devtools_button);
    topbar.append(&sign_in);
    {
        let parent = window.clone();
        about_button.connect_clicked(move |_| about::open(&parent));
    }

    if borderless {
        let minimize = chrome::window_control("−", "Minimize");
        let maximize = chrome::window_control("□", "Maximize");
        let close = chrome::window_control("×", "Close");
        close.add_css_class("window-close");

        {
            let window = window.clone();
            minimize.connect_clicked(move |_| window.minimize());
        }
        {
            let window_for_click = window.clone();
            let window_for_notify = window.clone();
            let maximize = maximize.clone();
            maximize.connect_clicked(move |_| {
                if window_for_click.is_maximized() {
                    window_for_click.unmaximize();
                } else {
                    window_for_click.maximize();
                }
            });
            window_for_notify.connect_maximized_notify(move |window| {
                maximize.set_label(if window.is_maximized() { "❐" } else { "□" });
            });
        }
        {
            let window = window.clone();
            close.connect_clicked(move |_| window.close());
        }

        let controls = gtk4::Box::new(Orientation::Horizontal, 2);
        controls.add_css_class("window-controls");
        controls.append(&minimize);
        controls.append(&maximize);
        controls.append(&close);
        topbar.append(&controls);
    }

    Topbar {
        topbar,
        subtitle,
        badge,
        warning,
        connection,
        search,
        refresh,
        refresh_stack,
        refresh_spinner,
        alerts_button,
        sign_in,
        settings_button,
        devtools_button,
    }
}
