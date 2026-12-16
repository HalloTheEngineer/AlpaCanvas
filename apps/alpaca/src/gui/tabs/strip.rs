//! Tab strip buttons and their active/title updates.

use super::model::Tab;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Image, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

struct TabButton {
    button: Button,
    label: Label,
}

pub(crate) struct TabStrip {
    slot: GtkBox,
    row: GtkBox,
    buttons: RefCell<Vec<TabButton>>,
}

impl TabStrip {
    pub(crate) fn new(slot: GtkBox) -> Self {
        while let Some(child) = slot.first_child() {
            slot.remove(&child);
        }
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.add_css_class("tab-buttons");
        let scroll = gtk4::ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        scroll.set_hexpand(true);
        scroll.set_child(Some(&row));
        scroll.add_css_class("tab-scroll");
        slot.add_css_class("tab-strip");
        slot.append(&scroll);
        Self {
            slot,
            row,
            buttons: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn slot(&self) -> &GtkBox {
        &self.slot
    }

    pub(crate) fn rebuild(
        &self,
        tabs: &[Tab],
        active: usize,
        on_activate: &Rc<dyn Fn(usize)>,
        on_close: &Rc<dyn Fn(usize)>,
    ) {
        while let Some(child) = self.row.first_child() {
            self.row.remove(&child);
        }
        let mut buttons = Vec::new();
        for (index, tab) in tabs.iter().enumerate() {
            let title = tab.title();
            let button = Button::new();
            button.add_css_class("tab-button");
            if index == active {
                button.add_css_class("tab-active");
            }
            button.set_tooltip_text(Some(&title));
            let content = GtkBox::new(Orientation::Horizontal, 5);
            let icon = Image::from_icon_name(tab.kind.icon());
            icon.add_css_class("tab-icon");
            content.append(&icon);
            let label = Label::new(Some(&title));
            label.add_css_class("tab-title");
            label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            label.set_max_width_chars(24);
            content.append(&label);
            let close = Button::from_icon_name("window-close-symbolic");
            close.add_css_class("flat");
            close.add_css_class("tab-close");
            close.set_focus_on_click(false);
            close.set_tooltip_text(Some("Close tab (Ctrl+W)"));
            {
                let on_close = on_close.clone();
                close.connect_clicked(move |_| on_close(index));
            }
            content.append(&close);
            button.set_child(Some(&content));
            {
                let on_activate = on_activate.clone();
                button.connect_clicked(move |_| on_activate(index));
            }
            self.row.append(&button);
            buttons.push(TabButton { button, label });
        }
        *self.buttons.borrow_mut() = buttons;
    }

    pub(crate) fn update_title(&self, index: usize, title: &str) {
        if let Some(button) = self.buttons.borrow().get(index) {
            if button.label.text() != title {
                button.label.set_text(title);
                button.button.set_tooltip_text(Some(title));
            }
        }
    }
}
