//! Shared status bar, error page, and root stack for the main window.

use crate::gui::AppState;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation, Stack};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct LayoutChrome {
    pub(crate) stack: Stack,
    pub(crate) overlay: gtk4::Overlay,
    pub(crate) workspace: Stack,
    pub(crate) tab_slot: gtk4::Box,
    pub(crate) error_body: Label,
    pub(crate) error_sign_in: Button,
    pub(crate) retry: Button,
}

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    shell: &gtk4::Box,
    strip: &gtk4::Box,
    status: &Label,
    tradingview: bool,
) -> LayoutChrome {
    let clock = Label::new(Some(""));
    clock.add_css_class("dim-label");
    clock.set_margin_end(14);

    let status_bar = gtk4::Box::new(Orientation::Horizontal, 8);
    status_bar.add_css_class("statusbar");
    status_bar.append(status);
    status_bar.append(&clock);
    {
        let clock_state = state.clone();
        glib::timeout_add_seconds_local(1, move || {
            let feed = clock_state.borrow().settings.feed;
            clock.set_text(&format!(
                "{} ET · {}",
                alpa_chart::et_now_hms(),
                feed.as_api().to_uppercase()
            ));
            glib::ControlFlow::Continue
        });
    }

    let separator = gtk4::Separator::new(Orientation::Horizontal);

    let workspace = Stack::new();
    workspace.add_named(shell, Some("workspace"));
    // Cached tabs must not make the visible chart as wide as a hidden News,
    // screener, or heatmap page. Each page still fills the allocated workspace.
    workspace.set_hhomogeneous(false);
    workspace.set_vhomogeneous(false);
    workspace.set_vexpand(true);

    let tab_slot = gtk4::Box::new(Orientation::Horizontal, 0);
    tab_slot.add_css_class("tab-slot");
    tab_slot.set_hexpand(true);

    let content = gtk4::Box::new(Orientation::Vertical, 0);
    content.add_css_class("app-content");
    if !tradingview {
        content.append(strip);
        content.append(&separator);
    }
    content.append(&tab_slot);
    content.append(&workspace);
    content.append(&status_bar);

    let error_title = Label::new(None);
    error_title.set_markup("<span size=\"x-large\" weight=\"bold\">Authentication required</span>");
    let error_body = Label::new(Some(
        "Sign in with Alpaca API keys or browser OAuth to load your account. You can also run `alpa login` from a terminal.",
    ));
    error_body.set_wrap(true);
    error_body.set_max_width_chars(72);
    error_body.set_justify(gtk4::Justification::Center);

    let retry = Button::with_label("Retry");
    let error_sign_in = Button::with_label("Sign in…");
    error_sign_in.add_css_class("suggested-action");

    let error_actions = gtk4::Box::new(Orientation::Horizontal, 8);
    error_actions.set_halign(gtk4::Align::Center);
    error_actions.append(&error_sign_in);
    error_actions.append(&retry);

    let error_inner = gtk4::Box::new(Orientation::Vertical, 12);
    error_inner.add_css_class("auth-page");
    error_inner.set_halign(gtk4::Align::Center);
    error_inner.set_valign(gtk4::Align::Center);
    error_inner.set_vexpand(true);
    error_inner.append(&error_title);
    error_inner.append(&error_body);
    error_inner.append(&error_actions);

    let stack = Stack::new();
    stack.add_named(&content, Some("main"));
    stack.add_named(&error_inner, Some("error"));
    stack.set_visible_child_name("main");
    let overlay = gtk4::Overlay::new();
    overlay.set_child(Some(&stack));
    overlay.set_vexpand(true);

    LayoutChrome {
        stack,
        overlay,
        workspace,
        tab_slot,
        error_body,
        error_sign_in,
        retry,
    }
}
