//! Generated controls for script input declarations.

use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use alpa_indicators::ScriptInputValue;
use alpa_pine::{InputDef, InputKind, INPUT_SOURCES};
use std::collections::BTreeMap;

#[derive(Clone)]
pub(crate) struct ScriptInputs {
    root: gtk4::Box,
    list: gtk4::Box,
    fields: Rc<RefCell<Vec<Field>>>,
    defs: Rc<RefCell<Vec<InputDef>>>,
}

struct Field {
    def: InputDef,
    control: InputControl,
}

enum InputControl {
    Int(gtk4::SpinButton),
    Float(gtk4::SpinButton),
    Bool(gtk4::CheckButton),
    Source(gtk4::DropDown),
}

impl ScriptInputs {
    pub(crate) fn new() -> Self {
        let root = gtk4::Box::new(Orientation::Vertical, 4);
        let heading = Label::new(Some("Inputs"));
        heading.add_css_class("settings-row-title");
        heading.set_xalign(0.0);
        let hint = Label::new(Some("Values are saved with this indicator."));
        hint.add_css_class("settings-row-detail");
        hint.set_xalign(0.0);
        hint.set_wrap(true);
        let list = gtk4::Box::new(Orientation::Vertical, 4);
        root.append(&heading);
        root.append(&hint);
        root.append(&list);
        Self {
            root,
            list,
            fields: Rc::new(RefCell::new(Vec::new())),
            defs: Rc::new(RefCell::new(Vec::new())),
        }
    }

    pub(crate) fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    /// Rebuild controls when the compiled input declarations change.
    pub(crate) fn sync(&self, inputs: &[InputDef]) {
        let previous = self.values();
        self.rebuild(inputs, &previous);
    }

    /// Build the initial controls from saved values.
    pub(crate) fn load(&self, inputs: &[InputDef], values: &BTreeMap<String, ScriptInputValue>) {
        self.rebuild(inputs, values);
    }

    fn rebuild(&self, inputs: &[InputDef], previous: &BTreeMap<String, ScriptInputValue>) {
        self.root.set_visible(!inputs.is_empty());
        if self.defs.borrow().as_slice() == inputs {
            return;
        }
        *self.defs.borrow_mut() = inputs.to_vec();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let mut fields = Vec::new();
        for def in inputs {
            let value = previous
                .get(&def.name)
                .and_then(|value| def.normalize(value))
                .unwrap_or_else(|| def.default.clone());
            let control = build_control(def, &value);
            let widget: gtk4::Widget = match &control {
                InputControl::Int(spin) => spin.clone().upcast(),
                InputControl::Float(spin) => spin.clone().upcast(),
                InputControl::Bool(check) => check.clone().upcast(),
                InputControl::Source(dropdown) => dropdown.clone().upcast(),
            };
            let row = gtk4::Box::new(Orientation::Horizontal, 12);
            row.add_css_class("settings-row");
            let label = Label::new(Some(&def.title));
            label.add_css_class("settings-row-title");
            label.set_xalign(0.0);
            label.set_hexpand(true);
            label.set_ellipsize(pango::EllipsizeMode::End);
            label.set_tooltip_text(Some(&format!(
                "{} · input.{} · {}",
                def.title,
                def.kind.id(),
                def.name
            )));
            row.append(&label);
            row.append(&widget);
            self.list.append(&row);
            fields.push(Field {
                def: def.clone(),
                control,
            });
        }
        *self.fields.borrow_mut() = fields;
    }

    /// Current values, including defaults for newly added declarations.
    pub(crate) fn values_for(&self, inputs: &[InputDef]) -> BTreeMap<String, ScriptInputValue> {
        let current = self.values();
        inputs
            .iter()
            .map(|def| {
                let value = current
                    .get(&def.name)
                    .and_then(|value| def.normalize(value))
                    .unwrap_or_else(|| def.default.clone());
                (def.name.clone(), value)
            })
            .collect()
    }

    fn values(&self) -> BTreeMap<String, ScriptInputValue> {
        self.fields
            .borrow()
            .iter()
            .map(|field| (field.def.name.clone(), field.control.value()))
            .collect()
    }
}

impl InputControl {
    fn value(&self) -> ScriptInputValue {
        match self {
            Self::Int(spin) => ScriptInputValue::Int(spin.value().round() as i64),
            Self::Float(spin) => ScriptInputValue::Float(spin.value()),
            Self::Bool(check) => ScriptInputValue::Bool(check.is_active()),
            Self::Source(dropdown) => {
                let name = usize::try_from(dropdown.selected())
                    .ok()
                    .and_then(|index| INPUT_SOURCES.get(index))
                    .copied()
                    .unwrap_or(INPUT_SOURCES[0]);
                ScriptInputValue::Source(name.to_string())
            }
        }
    }
}

fn build_control(def: &InputDef, value: &ScriptInputValue) -> InputControl {
    match (def.kind, value) {
        (InputKind::Int, ScriptInputValue::Int(value)) => {
            InputControl::Int(numeric_control(def, *value as f64, 0))
        }
        (InputKind::Float, ScriptInputValue::Float(value)) => {
            let step = def.step.unwrap_or(0.1);
            InputControl::Float(numeric_control(def, *value, float_digits(step)))
        }
        (InputKind::Bool, ScriptInputValue::Bool(value)) => {
            let check = crate::gui::widgets::check_button();
            check.set_active(*value);
            InputControl::Bool(check)
        }
        (InputKind::Source, ScriptInputValue::Source(value)) => {
            let labels = INPUT_SOURCES
                .iter()
                .map(|name| (*name).to_string())
                .collect::<Vec<_>>();
            let refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
            let dropdown = crate::gui::widgets::custom_drop_down(&refs);
            let selected = INPUT_SOURCES
                .iter()
                .position(|name| name == value)
                .unwrap_or(0) as u32;
            dropdown.set_selected(selected);
            InputControl::Source(dropdown)
        }
        _ => InputControl::Bool(crate::gui::widgets::check_button()),
    }
}

fn numeric_control(def: &InputDef, value: f64, digits: u32) -> gtk4::SpinButton {
    let step = def.step.unwrap_or(if digits == 0 { 1.0 } else { 0.1 });
    let mut min = def.min.unwrap_or(-1_000_000.0);
    let mut max = def.max.unwrap_or(1_000_000.0);
    if value < min {
        min = value;
    }
    if value > max {
        max = value;
    }
    let spin = gtk4::SpinButton::with_range(min, max, step);
    spin.set_digits(digits);
    spin.set_value(value);
    spin.set_numeric(true);
    spin.set_width_chars(10);
    spin
}

fn float_digits(step: f64) -> u32 {
    if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else if step >= 0.01 {
        2
    } else {
        4
    }
}
