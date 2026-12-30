//! AI provider, model, and credential settings.

use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Entry, Label, Orientation};

use super::{section_label, settings_row};
use crate::gui::ai_selector::AiSelector;
use crate::gui::components;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    static ACTIVE: RefCell<Option<Rc<AiSelector>>> = const { RefCell::new(None) };
}

pub(crate) fn build(options: &ResolveOptions) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    let selector = AiSelector::new(options.clone(), true);
    body.append(&selector.root);
    ACTIVE.with(|slot| *slot.borrow_mut() = Some(selector));
    body.append(&section_label("RESEARCH"));
    let explanation = Label::new(Some(
        "Research uses this provider and model for every Cloud + Finnhub run. Public research data is sent to the selected provider; API keys are resolved separately from the secret backend or environment.",
    ));
    explanation.add_css_class("settings-row-detail");
    explanation.set_xalign(0.0);
    explanation.set_wrap(true);
    explanation.set_max_width_chars(80);
    body.append(&explanation);

    body.append(&section_label("WEB SEARCH"));
    let status = Label::new(Some(&crate::web_search::key_status(options)));
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_max_width_chars(72);
    let entry = Entry::new();
    entry.set_placeholder_text(Some("Brave Search API key"));
    entry.set_input_purpose(gtk4::InputPurpose::Password);
    entry.set_visibility(false);
    entry.set_width_chars(22);
    let save = components::button("Save key", components::ButtonTone::Primary);
    let clear = components::button("Clear key", components::ButtonTone::Ghost);
    let controls = gtk4::Box::new(Orientation::Horizontal, 6);
    controls.append(&entry);
    controls.append(&save);
    controls.append(&clear);
    let credential = gtk4::Box::new(Orientation::Vertical, 4);
    credential.append(&controls);
    credential.append(&status);
    body.append(&settings_row(
        "Brave Search",
        "Optional. Web search is off by default and enabled per cloud run; queries are sent to Brave and results are untrusted.",
        &credential,
    ));
    {
        let options = options.clone();
        let entry = entry.clone();
        let status = status.clone();
        save.connect_clicked(
            move |_| match crate::web_search::save_key(&options, &entry.text()) {
                Ok(()) => {
                    entry.set_text("");
                    status.set_text(&crate::web_search::key_status(&options));
                }
                Err(error) => status.set_text(&format!("Save failed: {error}")),
            },
        );
    }
    {
        let options = options.clone();
        let status = status.clone();
        clear.connect_clicked(move |_| match crate::web_search::clear_key(&options) {
            Ok(()) => status.set_text(&crate::web_search::key_status(&options)),
            Err(error) => status.set_text(&format!("Clear failed: {error}")),
        });
    }
    body
}

pub(crate) fn clear() {
    let selector = ACTIVE.with(|slot| slot.borrow_mut().take());
    if let Some(selector) = selector {
        selector.flush();
    }
}

fn active() -> Option<Rc<AiSelector>> {
    ACTIVE.with(|slot| slot.borrow().clone())
}

pub(crate) fn dev_status() -> serde_json::Value {
    active().map_or_else(
        || serde_json::json!({"present": false}),
        |selector| serde_json::json!({"present": true, "selector": selector.status_json()}),
    )
}

pub(crate) fn dev_set_base_url(value: &str) -> bool {
    active().is_some_and(|selector| selector.set_base_url(value.trim()))
}

pub(crate) fn dev_select_provider(value: &str) -> bool {
    active().is_some_and(|selector| selector.select_provider(value.trim()))
}

pub(crate) fn dev_select_model(value: &str) -> bool {
    active().is_some_and(|selector| selector.select_model(value.trim()))
}

pub(crate) fn dev_refresh() -> bool {
    if let Some(selector) = active() {
        selector.refresh_models();
        true
    } else {
        false
    }
}
