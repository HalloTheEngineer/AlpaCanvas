//! About panel and credits.

use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Button, Image, Label, LinkButton, Orientation};

pub fn open(parent: &ApplicationWindow) {
    let mut builder = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("About AlpaCanvas")
        .default_width(460)
        .default_height(560);
    if let Some(app) = parent.application() {
        builder = builder.application(&app);
    }
    let dialog = builder.build();
    dialog.add_css_class("settings-window");

    let body = gtk4::Box::new(Orientation::Vertical, 12);
    body.add_css_class("settings-body");
    body.set_margin_top(24);
    body.set_margin_bottom(18);
    body.set_margin_start(24);
    body.set_margin_end(24);

    let icon = Image::from_icon_name(super::app_icon_name());
    icon.set_pixel_size(72);
    icon.set_halign(gtk4::Align::Center);
    body.append(&icon);

    let title = Label::new(Some("AlpaCanvas"));
    title.add_css_class("about-title");
    title.set_halign(gtk4::Align::Center);
    body.append(&title);

    let version = Label::new(Some(&format!("Version {}", env!("CARGO_PKG_VERSION"))));
    version.add_css_class("settings-row-detail");
    version.set_halign(gtk4::Align::Center);
    body.append(&version);

    let description = Label::new(Some(
        "A native, read-only Alpaca trading dashboard for Linux. Rust and GTK4, no webview.",
    ));
    description.add_css_class("settings-row-detail");
    description.set_wrap(true);
    description.set_justify(gtk4::Justification::Center);
    description.set_halign(gtk4::Align::Center);
    body.append(&description);

    body.append(&gtk4::Separator::new(Orientation::Horizontal));
    body.append(&super::section_label("CREDITS"));

    let credits = gtk4::Box::new(Orientation::Vertical, 6);
    credits.append(&credit_row(
        "Market data and trading API",
        "Alpaca",
        "https://alpaca.markets",
    ));
    credits.append(&credit_row(
        "Ticker logos",
        "Elbstream",
        "https://elbstream.com/logos",
    ));
    credits.append(&credit_row(
        "Application",
        "Rust, GTK4, and Cairo",
        "https://www.gtk.org",
    ));
    body.append(&credits);

    let links = gtk4::Box::new(Orientation::Horizontal, 12);
    links.set_halign(gtk4::Align::Center);
    links.append(&LinkButton::with_label(
        "https://github.com/HalloTheEngineer/AlpaCanvas",
        "GitHub",
    ));
    links.append(&LinkButton::with_label(
        "https://github.com/HalloTheEngineer/AlpaCanvas/blob/main/LICENSE",
        "MIT License",
    ));
    body.append(&links);

    let close = Button::with_label("Close");
    close.set_halign(gtk4::Align::End);
    body.append(&close);
    dialog.set_child(Some(&body));

    {
        let dialog = dialog.clone();
        close.connect_clicked(move |_| dialog.close());
    }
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

fn credit_row(title: &str, value: &str, url: &str) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 8);
    let title = Label::new(Some(title));
    title.add_css_class("settings-row-detail");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let link = LinkButton::with_label(url, value);
    row.append(&title);
    row.append(&link);
    row
}
