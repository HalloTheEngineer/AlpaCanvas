//! Chart indicator manager.

use crate::gui::persist::persist;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Button, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use super::indicator_editor::edit_indicator;
use crate::gui::{chrome, theme};
use alpa_indicators::Pane;

type RefreshSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub(crate) fn open(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    let frame = chrome::dialog(parent, "Indicators", 560, 730, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Chart indicators"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let detail = Label::new(Some(
        "Indicators use the displayed chart bars, including the Ext preference.",
    ));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    body.append(&detail);

    let list = gtk4::Box::new(Orientation::Vertical, 5);
    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&list));
    scroll.set_vexpand(true);
    body.append(&scroll);

    let refresh_slot: RefreshSlot = Rc::new(RefCell::new(None));
    let refresh: Rc<dyn Fn()> = Rc::new({
        let list = list.clone();
        let refresh_slot = refresh_slot.clone();
        let state = state.clone();
        let options = options.clone();
        let parent = parent.clone();
        move || {
            while let Some(row) = list.first_child() {
                list.remove(&row);
            }
            let Some(refresh) = refresh_slot.borrow().clone() else {
                return;
            };
            let indicators = state.borrow().settings.indicators.clone();
            if indicators.is_empty() {
                let empty = Label::new(Some("No indicators yet."));
                empty.add_css_class("settings-row-detail");
                empty.set_xalign(0.0);
                list.append(&empty);
                return;
            }
            for (index, config) in indicators.iter().enumerate() {
                let row = gtk4::Box::new(Orientation::Horizontal, 8);
                row.add_css_class("settings-row");

                let visible = crate::gui::widgets::check_button();
                visible.set_active(config.visible);
                visible.set_tooltip_text(Some("Show this indicator"));
                {
                    let state = state.clone();
                    let options = options.clone();
                    visible.connect_toggled(move |button| {
                        let active = button.is_active();
                        if active
                            && state
                                .borrow()
                                .settings
                                .indicators
                                .get(index)
                                .is_some_and(|config| config.pane() == Pane::Separate)
                        {
                            let used = state
                                .borrow()
                                .settings
                                .indicators
                                .iter()
                                .enumerate()
                                .filter(|(position, config)| {
                                    *position != index
                                        && config.visible
                                        && config.pane() == Pane::Separate
                                })
                                .count();
                            if used >= alpa_indicators::MAX_PANE_INDICATORS {
                                button.set_active(false);
                                return;
                            }
                        }
                        if let Some(config) = state.borrow_mut().settings.indicators.get_mut(index)
                        {
                            if config.visible == active {
                                return;
                            }
                            config.visible = active;
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                    });
                }

                let label = Label::new(Some(&config.label()));
                label.set_xalign(0.0);
                label.set_hexpand(true);
                label.set_ellipsize(pango::EllipsizeMode::End);

                let badge = Label::new(Some(if config.pane() == Pane::Separate {
                    "pane"
                } else {
                    "overlay"
                }));
                badge.add_css_class("shortcut-key");

                let edit = Button::with_label("Edit");
                edit.add_css_class("flat");
                {
                    let parent = parent.clone();
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    edit.connect_clicked(move |_| {
                        edit_indicator(&parent, &state, &options, Some(index), refresh.clone());
                    });
                }

                let up = Button::from_icon_name("go-up-symbolic");
                up.add_css_class("flat");
                up.set_sensitive(index > 0);
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    up.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index > 0 && index < state.settings.indicators.len() {
                                state.settings.indicators.swap(index, index - 1);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                let down = Button::from_icon_name("go-down-symbolic");
                down.add_css_class("flat");
                down.set_sensitive(index + 1 < indicators.len());
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    down.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index + 1 < state.settings.indicators.len() {
                                state.settings.indicators.swap(index, index + 1);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                let remove = Button::from_icon_name("user-trash-symbolic");
                remove.add_css_class("flat");
                remove.set_tooltip_text(Some("Remove indicator"));
                {
                    let state = state.clone();
                    let options = options.clone();
                    let refresh = refresh.clone();
                    remove.connect_clicked(move |_| {
                        {
                            let mut state = state.borrow_mut();
                            if index < state.settings.indicators.len() {
                                state.settings.indicators.remove(index);
                            }
                        }
                        persist(&options, &state);
                        theme::queue_redraw();
                        refresh();
                    });
                }

                row.append(&visible);
                row.append(&label);
                row.append(&badge);
                row.append(&edit);
                row.append(&up);
                row.append(&down);
                row.append(&remove);
                list.append(&row);
            }
        }
    });
    *refresh_slot.borrow_mut() = Some(refresh.clone());
    refresh();

    let add = Button::with_label("Add indicator…");
    add.add_css_class("suggested-action");
    {
        let parent = parent.clone();
        let state = state.clone();
        let options = options.clone();
        let refresh = refresh.clone();
        add.connect_clicked(move |_| {
            edit_indicator(&parent, &state, &options, None, refresh.clone());
        });
    }
    let done = Button::with_label("Done");
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }
    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    actions.append(&add);
    actions.append(&done);
    body.append(&actions);

    frame.content.append(&body);
    dialog.present();
}
