use super::helpers::{control, mode_from_dropdown, section_heading, text_label};
use crate::gui::ai_selector::AiSelector;
use crate::gui::components::{self, Disclosure, Tone};
use crate::gui::widgets;
use crate::research::ResearchMode;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{
    pango, Box as GtkBox, Button, CheckButton, DropDown, Entry, Label, Orientation, SpinButton,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

pub(crate) struct ResearchConfig {
    pub root: GtkBox,
    pub symbol: Entry,
    /// Symbol control row; the step flow sets the symbol in step 1 instead.
    pub symbol_row: GtkBox,
    pub mode: DropDown,
    pub ai: Rc<AiSelector>,
    pub horizon: SpinButton,
    pub max_minutes: SpinButton,
    pub start: Button,
    engine: Disclosure,
    engine_label: Label,
    web_search: CheckButton,
    web_search_note: Label,
    web_search_available: bool,
    notices: Label,
    mode_note: Label,
    ai_summary: Label,
    busy: Cell<bool>,
}

impl ResearchConfig {
    pub fn new(options: ResolveOptions, initial_symbol: &str) -> Rc<Self> {
        let web_search_available = crate::web_search::configured(&options)
            .ok()
            .flatten()
            .is_some();
        let root = components::card_class("research-config");
        root.append(&section_heading("Start new run"));
        let content = GtkBox::new(Orientation::Vertical, 10);
        content.add_css_class("research-config-content");

        let symbol = Entry::new();
        symbol.set_placeholder_text(Some("Symbol · AAPL"));
        symbol.set_text(initial_symbol);
        symbol.set_width_chars(12);
        symbol.set_tooltip_text(Some(
            "Symbol for the next run; does not change the displayed report",
        ));
        let mode = widgets::custom_drop_down(&["Offline fixture", "Cloud + Finnhub"]);
        mode.set_selected(0);
        mode.set_tooltip_text(Some(
            "Fixture is offline and invented; cloud requires provider and Finnhub configuration",
        ));
        let horizon = SpinButton::with_range(1.0, 3650.0, 1.0);
        horizon.set_value(365.0);
        horizon.set_numeric(true);
        horizon.set_width_chars(8);
        let max_minutes = SpinButton::with_range(1.0, 30.0, 1.0);
        max_minutes.set_value(30.0);
        max_minutes.set_numeric(true);
        max_minutes.set_width_chars(8);
        max_minutes.set_tooltip_text(Some("Hard maximum, including reserved finalization time"));
        let start = components::button("Start research", components::ButtonTone::Primary);
        start.set_halign(gtk4::Align::End);

        let controls = GtkBox::new(Orientation::Horizontal, 10);
        controls.add_css_class("research-controls");
        let symbol_row = control("STOCK SYMBOL", &symbol.clone().upcast::<gtk4::Widget>());
        symbol_row.set_hexpand(true);
        controls.append(&symbol_row);
        for (label, widget) in [
            ("RESEARCH MODE", mode.clone().upcast::<gtk4::Widget>()),
            ("HORIZON DAYS", horizon.clone().upcast::<gtk4::Widget>()),
            (
                "MAX RUNTIME (MIN)",
                max_minutes.clone().upcast::<gtk4::Widget>(),
            ),
        ] {
            let field = control(label, &widget);
            field.set_hexpand(true);
            controls.append(&field);
        }
        mode.set_hexpand(true);
        content.append(&controls);

        let presets = GtkBox::new(Orientation::Horizontal, 6);
        presets.add_css_class("research-presets");
        for days in [90.0, 180.0, 365.0] {
            let preset = components::button(
                &format!("{days:.0} days"),
                components::ButtonTone::Secondary,
            );
            preset.add_css_class("research-preset");
            preset.set_tooltip_text(Some("Set the research horizon in days"));
            let horizon = horizon.clone();
            preset.connect_clicked(move |_| horizon.set_value(days));
            presets.append(&preset);
        }
        content.append(&presets);

        let mode_note = text_label("ui-notice research-mode-note");
        mode_note.set_max_width_chars(110);
        content.append(&mode_note);
        let web_search = CheckButton::with_label("Web search (Brave)");
        web_search.set_active(false);
        web_search.set_valign(gtk4::Align::Center);
        let web_search_note = text_label("ui-detail");
        web_search_note.set_text(if web_search_available {
            "Off by default. Sends the search query to Brave; results are untrusted evidence."
        } else {
            "Configure a Brave Search key in Settings → AI to enable web search."
        });
        web_search_note.set_wrap(true);
        web_search_note.set_max_width_chars(72);
        let search_row = GtkBox::new(Orientation::Horizontal, 8);
        search_row.append(&web_search);
        search_row.append(&web_search_note);
        content.append(&search_row);
        let ai = AiSelector::new(options, true);
        ai.set_sensitive(false);

        let engine_bar = GtkBox::new(Orientation::Horizontal, 8);
        engine_bar.add_css_class("research-engine-bar");
        let engine_caption = components::label("Engine", "ui-field-label");
        engine_caption.set_margin_end(4);
        engine_bar.append(&engine_caption);
        let engine_label = components::label("", "ui-detail");
        engine_label.set_hexpand(true);
        engine_label.set_wrap(false);
        engine_label.set_ellipsize(pango::EllipsizeMode::End);
        engine_bar.append(&engine_label);
        let edit_engine = components::button("Edit engine", components::ButtonTone::Secondary);
        edit_engine.add_css_class("research-engine-edit");
        engine_bar.append(&edit_engine);
        content.append(&engine_bar);

        let ai_summary = text_label("ui-detail");
        ai_summary.set_max_width_chars(110);
        let metadata = text_label("ui-detail");
        metadata.set_text(
            "Estimated cost: Not supplied · Context window and token limits: Not supplied\nMaximum runtime remains visible above. Refreshing models checks /models; it does not start research.",
        );
        metadata.set_max_width_chars(110);
        let engine_body = GtkBox::new(Orientation::Vertical, 8);
        engine_body.append(&ai_summary);
        engine_body.append(&ai.root);
        engine_body.append(&metadata);
        let engine = components::disclosure(
            "Provider, model & credentials",
            "used only for cloud runs",
            &engine_body,
        );
        engine.root.add_css_class("research-engine-settings");
        {
            let toggle = engine.toggle.clone();
            edit_engine.connect_clicked(move |_| toggle.set_active(!toggle.is_active()));
        }
        content.append(&engine.root);

        let actions = GtkBox::new(Orientation::Horizontal, 8);
        actions.add_css_class("research-run-actions");
        let hint = text_label("ui-muted");
        hint.set_text("Read-only research; the run is saved locally and never submits an order.");
        hint.set_hexpand(true);
        actions.append(&hint);
        actions.append(&start);
        content.append(&actions);

        let notices = text_label("ui-status");
        notices.set_max_width_chars(110);
        notices.set_visible(false);
        content.append(&notices);
        root.append(&content);

        let config = Rc::new(Self {
            root,
            symbol,
            symbol_row,
            mode,
            ai,
            horizon,
            max_minutes,
            start,
            engine,
            engine_label,
            web_search,
            web_search_note,
            web_search_available,
            notices,
            mode_note,
            ai_summary,
            busy: Cell::new(false),
        });
        config.wire();
        config.render_mode();
        config.refresh_ai_summary();
        config
    }

    fn wire(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.mode.connect_selected_notify(move |_| {
            if let Some(config) = weak.upgrade() {
                config.render_mode();
            }
        });
        let weak = Rc::downgrade(self);
        gtk4::glib::timeout_add_local(Duration::from_millis(400), move || {
            let Some(config) = weak.upgrade() else {
                return gtk4::glib::ControlFlow::Break;
            };
            config.refresh_ai_summary();
            gtk4::glib::ControlFlow::Continue
        });
    }

    pub fn mode(&self) -> ResearchMode {
        mode_from_dropdown(&self.mode)
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        self.apply_sensitivity();
    }

    pub fn set_notices(&self, notices: &[String]) {
        self.notices.set_text(&notices.join("\n"));
        self.notices.set_visible(!notices.is_empty());
    }

    pub fn flush(&self) {
        self.ai.flush();
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "horizon_days": self.horizon.value_as_int(),
            "mode_note": self.mode_note.text().to_string(),
            "ai_summary": self.ai_summary.text().to_string(),
            "web_search": self.web_search.is_active(),
            "web_search_available": self.web_search_available,
            "engine_summary": self.engine_label.text().to_string(),
            "engine_expanded": self.engine.is_expanded(),
            "start_visible": self.start.is_visible(),
        })
    }

    pub fn web_search(&self) -> bool {
        self.mode() == ResearchMode::Cloud && self.web_search.is_active()
    }

    pub fn set_web_search(&self, active: bool) {
        self.web_search.set_active(active);
    }

    fn render_mode(&self) {
        let mode = self.mode();
        match mode {
            ResearchMode::Fixture => {
                self.mode_note.set_text(
                    "OFFLINE FIXTURE — invented data only; no network or credentials. Results are illustrative and never real market evidence or investment advice.",
                );
                components::set_notice_tone(&self.mode_note, Tone::Warning);
            }
            ResearchMode::Cloud => {
                self.mode_note.set_text(
                    "CLOUD + FINNHUB — public research data is sent to the configured provider and may incur usage charges. Provider and Finnhub credentials are required.",
                );
                components::set_notice_tone(&self.mode_note, Tone::Accent);
            }
        }
        self.apply_sensitivity();
        self.refresh_ai_summary();
    }

    fn apply_sensitivity(&self) {
        let busy = self.busy.get();
        let cloud = self.mode() == ResearchMode::Cloud;
        self.ai.set_sensitive(!busy && cloud);
        self.web_search
            .set_sensitive(!busy && cloud && self.web_search_available);
        self.web_search_note.set_sensitive(!busy && cloud);
        self.symbol.set_sensitive(!busy);
        self.mode.set_sensitive(!busy);
        self.horizon.set_sensitive(!busy);
        self.max_minutes.set_sensitive(!busy);
        self.start.set_sensitive(!busy);
        self.start.set_label(if busy {
            "Research running…"
        } else {
            "Start research"
        });
    }

    fn refresh_ai_summary(&self) {
        let summary = connection_summary(&self.ai.status_json());
        self.engine_label.set_text(&summary.replace('\n', " · "));
        self.engine_label.set_tooltip_text(Some(&summary));
        self.ai_summary.set_text(&summary);
    }
}

fn connection_summary(status: &serde_json::Value) -> String {
    let provider = status["provider_label"].as_str().unwrap_or("AI provider");
    let model = status["model"].as_str().unwrap_or("");
    let model = if model.trim().is_empty() {
        "No model selected"
    } else {
        model
    };
    let detail = status["status"].as_str().unwrap_or("");
    let connection = if status["refreshing"].as_bool().unwrap_or(false) {
        "Checking provider connection…"
    } else if detail.starts_with("Model refresh failed") {
        "Provider connection failed; see advanced details"
    } else if detail.contains("model(s) available") {
        "Provider reachable; model catalog refreshed"
    } else if status["configured"].as_bool().unwrap_or(false) {
        "Saved configuration; connection not tested"
    } else {
        "Configuration incomplete; connection not tested"
    };
    let key = status["key_status"]
        .as_str()
        .unwrap_or("Credential status unavailable");
    format!("Cloud AI: {provider} · {model}\n{connection} · {key}")
}

#[cfg(test)]
mod tests {
    use super::connection_summary;
    use serde_json::json;

    #[test]
    fn connection_status_does_not_claim_an_untested_provider_is_connected() {
        let summary = connection_summary(&json!({
            "provider_label": "Custom",
            "model": "example-model",
            "configured": true,
            "refreshing": false,
            "status": "Custom · example-model · 4 cached model(s)",
            "key_status": "Saved in keyring",
        }));
        assert!(summary.contains("connection not tested"));
        assert!(!summary.contains("Provider reachable"));
    }

    #[test]
    fn connection_status_distinguishes_refresh_success_and_failure() {
        let base = json!({
            "provider_label": "Custom",
            "model": "example-model",
            "configured": true,
            "refreshing": false,
            "key_status": "Saved in keyring",
        });
        let mut success = base.clone();
        success["status"] = json!("4 model(s) available");
        assert!(connection_summary(&success).contains("Provider reachable"));
        let mut failure = base;
        failure["status"] = json!("Model refresh failed: unavailable");
        assert!(connection_summary(&failure).contains("connection failed"));
    }
}
