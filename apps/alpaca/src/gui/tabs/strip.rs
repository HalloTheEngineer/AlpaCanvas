//! Tab strip buttons and their active/title updates.

use super::model::Tab;
use crate::gui::scroll_window;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Image, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

struct TabButton {
    activate: Button,
    label: Label,
}

pub(crate) struct TabStrip {
    row: GtkBox,
    save_warning: Label,
    buttons: RefCell<Vec<TabButton>>,
    plus: RefCell<Option<Button>>,
}

impl TabStrip {
    pub(crate) fn new(slot: GtkBox) -> Self {
        while let Some(child) = slot.first_child() {
            slot.remove(&child);
        }
        let row = GtkBox::new(Orientation::Horizontal, 2);
        row.add_css_class("tab-buttons");
        let scroll = scroll_window();
        crate::gui::scroll_motion::probe(&scroll, "tab-strip");
        scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
        scroll.set_hexpand(true);
        scroll.set_child(Some(&row));
        scroll.add_css_class("tab-scroll");
        slot.add_css_class("tab-strip");
        slot.append(&scroll);
        let save_warning = Label::new(Some("Workspace not saved"));
        save_warning.add_css_class("warning");
        save_warning.set_visible(false);
        slot.append(&save_warning);
        Self {
            row,
            save_warning,
            buttons: RefCell::new(Vec::new()),
            plus: RefCell::new(None),
        }
    }

    pub(super) fn set_save_error(&self, error: Option<&str>) {
        self.save_warning.set_tooltip_text(error);
        self.save_warning.set_visible(error.is_some());
    }

    pub(super) fn has_save_error(&self) -> bool {
        self.save_warning.is_visible()
    }

    pub(crate) fn connect_scroll(&self, select: impl Fn(f64) + 'static) {
        crate::gui::widgets::scroll_to_tabs(&self.row, select);
    }

    pub(crate) fn rebuild(
        &self,
        tabs: &[Tab],
        active: usize,
        on_activate: &Rc<dyn Fn(usize)>,
        on_close: &Rc<dyn Fn(usize)>,
        on_new: &Rc<dyn Fn()>,
    ) {
        while let Some(child) = self.row.first_child() {
            self.row.remove(&child);
        }
        let mut buttons = Vec::new();
        for (index, tab) in tabs.iter().enumerate() {
            let title = tab.title();
            // The activate and close buttons are siblings. Nesting a button in
            // another button stops the inner one from receiving clicks in GTK4.
            let container = GtkBox::new(Orientation::Horizontal, 0);
            container.add_css_class("tab-button");
            if index == active {
                container.add_css_class("tab-active");
            }

            let activate = Button::new();
            activate.add_css_class("tab-activate");
            activate.set_tooltip_text(Some(&format!("{title} — middle-click to close")));
            let content = GtkBox::new(Orientation::Horizontal, 5);
            let icon = Image::from_icon_name(tab.kind.icon());
            icon.add_css_class("tab-icon");
            content.append(&icon);
            let label = Label::new(Some(&title));
            label.add_css_class("tab-title");
            label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            label.set_max_width_chars(24);
            content.append(&label);
            activate.set_child(Some(&content));
            {
                let on_activate = on_activate.clone();
                activate.connect_clicked(move |_| on_activate(index));
            }
            container.append(&activate);

            let close = Button::from_icon_name("window-close-symbolic");
            close.add_css_class("flat");
            close.add_css_class("tab-close");
            close.set_focus_on_click(false);
            close.set_tooltip_text(Some("Close tab (Ctrl+W or middle-click)"));
            {
                let on_close = on_close.clone();
                close.connect_clicked(move |_| on_close(index));
            }
            container.append(&close);

            let on_close = on_close.clone();
            crate::gui::widgets::on_middle_click(&container, move |_, _| {
                on_close(index);
            });
            self.row.append(&container);
            buttons.push(TabButton { activate, label });
        }

        let plus = Button::from_icon_name("list-add-symbolic");
        plus.add_css_class("flat");
        plus.add_css_class("tab-plus");
        plus.set_tooltip_text(Some("New tab (Ctrl+T)"));
        let on_new = on_new.clone();
        plus.connect_clicked(move |_| on_new());
        self.row.append(&plus);
        *self.plus.borrow_mut() = Some(plus);
        *self.buttons.borrow_mut() = buttons;
    }

    pub(crate) fn status(&self) -> serde_json::Value {
        let plus = self.plus.borrow();
        let plus = plus.as_ref();
        let last_tab_right = plus
            .and_then(|button| button.prev_sibling())
            .map(|widget| widget.allocation().x() + widget.allocation().width())
            .unwrap_or(0);
        serde_json::json!({
            "plus_x": plus.map(|button| button.allocation().x()).unwrap_or(-1),
            "plus_width": plus.map(|button| button.allocation().width()).unwrap_or(0),
            "plus_mapped": plus.is_some_and(|button| button.is_mapped()),
            "last_tab_right": last_tab_right,
            "row_width": self.row.width(),
        })
    }

    pub(crate) fn update_title(&self, index: usize, title: &str) {
        if let Some(button) = self.buttons.borrow().get(index) {
            if button.label.text() != title {
                button.label.set_text(title);
                button
                    .activate
                    .set_tooltip_text(Some(&format!("{title} — middle-click to close")));
            }
        }
    }
}
