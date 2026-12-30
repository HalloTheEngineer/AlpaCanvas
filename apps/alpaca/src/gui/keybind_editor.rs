//! Keybind editor with up to three keys per action.

use crate::gui::persist::persist;
use crate::gui::{components, AppState};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use super::keybinds::{self, Action, Binding, BindingError, MAX_BINDINGS};
use super::settings::section_label;
use gtk4::gdk::{Key, ModifierType};
use gtk4::pango;

#[derive(Clone, Copy)]
enum CaptureSlot {
    Replace(usize),
    Append,
}

#[derive(Clone, Copy)]
struct Capture {
    action: Action,
    slot: CaptureSlot,
}

struct SlotWidgets {
    container: gtk4::Box,
    label: Label,
    remove: Button,
}

struct ActionWidgets {
    action: Action,
    slots: Vec<SlotWidgets>,
    add: Button,
}

struct EditorState {
    state: Rc<RefCell<AppState>>,
    options: ResolveOptions,
    capture: Rc<StdCell<Option<Capture>>>,
    status: Label,
    actions: RefCell<Vec<ActionWidgets>>,
}

impl EditorState {
    fn render(&self) {
        let state = self.state.borrow();
        let actions = self.actions.borrow();
        for row in actions.iter() {
            let bindings = state.settings.keybinds.get(row.action);
            for (index, slot) in row.slots.iter().enumerate() {
                if let Some(binding) = bindings.get(index) {
                    slot.container.set_visible(true);
                    slot.label.set_text(&binding.display());
                    slot.remove.set_visible(true);
                } else {
                    slot.container.set_visible(false);
                }
            }
            row.add.set_visible(bindings.len() < MAX_BINDINGS);
        }
    }

    fn cancel(&self) {
        self.capture.set(None);
        self.render();
        self.status.set_text("Binding cancelled.");
    }

    fn persist(&self) {
        persist(&self.options, &self.state);
    }
}

#[derive(Clone)]
pub(crate) struct KeybindEditor {
    inner: Rc<EditorState>,
}

impl KeybindEditor {
    pub(crate) fn handle_key(&self, key: Key, modifiers: ModifierType) -> bool {
        let Some(capture) = self.inner.capture.get() else {
            return false;
        };
        if key == Key::Escape {
            self.inner.cancel();
            return true;
        }
        let Some(binding) = Binding::from_event(key, modifiers) else {
            return true;
        };
        let result = {
            let mut state = self.inner.state.borrow_mut();
            match capture.slot {
                CaptureSlot::Replace(index) => state.settings.keybinds.replace_binding_at(
                    capture.action,
                    index,
                    binding.clone(),
                ),
                CaptureSlot::Append => state
                    .settings
                    .keybinds
                    .add_binding(capture.action, binding.clone()),
            }
        };
        match result {
            Ok(()) => {
                self.inner.persist();
                self.inner.status.set_text(&format!(
                    "{} set to {}.",
                    capture.action.label(),
                    binding.display()
                ));
            }
            Err(BindingError::Conflict(other)) => {
                self.inner.status.set_text(&format!(
                    "{} is already used by {}.",
                    binding.display(),
                    other.label()
                ));
            }
            Err(BindingError::Limit) => {
                self.inner.status.set_text(&format!(
                    "At most {MAX_BINDINGS} keys can be bound to one action."
                ));
            }
            Err(BindingError::Missing) => {
                self.inner
                    .status
                    .set_text("That binding no longer exists. Try again.");
            }
        }
        self.inner.capture.set(None);
        self.inner.render();
        true
    }
}

pub(crate) fn build(
    body: &gtk4::Box,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> KeybindEditor {
    body.append(&section_label("CUSTOM SHORTCUTS"));

    let status = Label::new(Some(
        "Click a binding to replace it; use + to add up to three.",
    ));
    status.add_css_class(components::ROW_DETAIL_CLASS);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_max_width_chars(54);
    body.append(&status);

    let inner = Rc::new(EditorState {
        state: state.clone(),
        options: options.clone(),
        capture: Rc::new(StdCell::new(None)),
        status: status.clone(),
        actions: RefCell::new(Vec::new()),
    });

    for action in keybinds::ALL_ACTIONS {
        append_action(body, &inner, *action);
    }

    let reset_all = components::button("Reset all", components::ButtonTone::Secondary);
    reset_all.set_halign(gtk4::Align::End);
    {
        let inner = inner.clone();
        reset_all.connect_clicked(move |_| {
            inner.state.borrow_mut().settings.keybinds.reset_all();
            inner.persist();
            inner.capture.set(None);
            inner.render();
            inner.status.set_text("All bindings reset to defaults.");
        });
    }
    let reset_row = components::action_row();
    reset_row.append(&reset_all);
    body.append(&reset_row);

    let editor = KeybindEditor {
        inner: inner.clone(),
    };
    inner.render();
    editor
}

fn append_action(body: &gtk4::Box, inner: &Rc<EditorState>, action: Action) {
    let row = gtk4::Box::new(Orientation::Vertical, 6);
    row.add_css_class(components::ROW_CLASS);

    let header = gtk4::Box::new(Orientation::Horizontal, 8);
    let label = Label::new(Some(action.label()));
    label.add_css_class(components::ROW_TITLE_CLASS);
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_wrap(true);
    label.set_max_width_chars(36);
    let reset = components::icon_button("edit-undo-symbolic", "Reset this action to its defaults");
    {
        let inner = inner.clone();
        reset.connect_clicked(move |_| {
            inner.state.borrow_mut().settings.keybinds.reset(action);
            inner.persist();
            inner.capture.set(None);
            inner.render();
            inner
                .status
                .set_text(&format!("{} reset to defaults.", action.label()));
        });
    }
    header.append(&label);
    header.append(&reset);

    let chips = gtk4::Box::new(Orientation::Horizontal, 6);
    let mut slots = Vec::new();
    for index in 0..MAX_BINDINGS {
        let container = gtk4::Box::new(Orientation::Horizontal, 0);
        let chip = Button::new();
        chip.add_css_class("flat");
        chip.add_css_class("shortcut-key");
        crate::gui::ui_scale::size_request(&chip, 100, -1);
        let chip_label = Label::new(None);
        chip_label.set_ellipsize(pango::EllipsizeMode::End);
        chip_label.set_max_width_chars(14);
        chip.set_child(Some(&chip_label));
        chip.set_tooltip_text(Some("Click to replace this binding"));
        let remove = components::icon_button("window-close-symbolic", "Remove this binding");
        crate::gui::ui_scale::size_request(&remove, 22, -1);
        container.append(&chip);
        container.append(&remove);
        chips.append(&container);
        {
            let inner = inner.clone();
            let chip_label = chip_label.clone();
            chip.connect_clicked(move |_| {
                inner.capture.set(None);
                inner.render();
                inner.capture.set(Some(Capture {
                    action,
                    slot: CaptureSlot::Replace(index),
                }));
                chip_label.set_text("Press keys…");
                inner.status.set_text(&format!(
                    "Press a new binding for {}. Esc cancels.",
                    action.label()
                ));
            });
        }
        {
            let inner = inner.clone();
            remove.connect_clicked(move |_| {
                inner.capture.set(None);
                let removed = inner
                    .state
                    .borrow_mut()
                    .settings
                    .keybinds
                    .remove_binding_at(action, index);
                inner.persist();
                inner.render();
                if let Some(binding) = removed {
                    inner
                        .status
                        .set_text(&format!("Removed {}.", binding.display()));
                }
            });
        }
        slots.push(SlotWidgets {
            container,
            label: chip_label,
            remove,
        });
    }

    let add = components::icon_button("list-add-symbolic", "Add a binding");
    {
        let inner = inner.clone();
        add.connect_clicked(move |_| {
            inner.capture.set(None);
            inner.render();
            let next = inner.state.borrow().settings.keybinds.get(action).len();
            inner.capture.set(Some(Capture {
                action,
                slot: CaptureSlot::Append,
            }));
            {
                let actions = inner.actions.borrow();
                if let Some(row) = actions.iter().find(|row| row.action == action) {
                    if let Some(slot) = row.slots.get(next) {
                        slot.container.set_visible(true);
                        slot.label.set_text("Press keys…");
                        slot.remove.set_visible(false);
                    }
                    row.add.set_visible(false);
                }
            }
            inner.status.set_text(&format!(
                "Press a new binding for {}. Esc cancels.",
                action.label()
            ));
        });
    }
    chips.append(&add);

    row.append(&header);
    row.append(&chips);
    body.append(&row);
    inner
        .actions
        .borrow_mut()
        .push(ActionWidgets { action, slots, add });
}
