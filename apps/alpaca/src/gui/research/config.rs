use super::helpers::{control, section_heading, text_label};
use crate::ai::AiSettings;
use crate::gui::components;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{pango, Box as GtkBox, Button, CheckButton, Entry, Label, Orientation, SpinButton};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct ResearchConfig {
    pub root: GtkBox,
    pub symbol: Entry,
    pub horizon: SpinButton,
    pub max_minutes: SpinButton,
    pub start: Button,
    engine_label: Label,
    edit_engine: Button,
    web_search: CheckButton,
    web_search_note: Label,
    web_search_available: bool,
    notices: Label,
    options: ResolveOptions,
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
        let horizon = SpinButton::with_range(5.0, 252.0, 1.0);
        horizon.set_value(63.0);
        horizon.set_numeric(true);
        horizon.set_width_chars(8);
        horizon.set_tooltip_text(Some(
            "Forecast horizon in trading days (5-252). Weights shift from technical to fundamental as the horizon lengthens.",
        ));
        let max_minutes = SpinButton::with_range(1.0, 30.0, 1.0);
        max_minutes.set_value(30.0);
        max_minutes.set_numeric(true);
        max_minutes.set_width_chars(8);
        max_minutes.set_tooltip_text(Some("Hard maximum, including reserved finalization time"));
        let start = components::button("Start research", components::ButtonTone::Primary);
        start.set_halign(gtk4::Align::End);

        let controls = GtkBox::new(Orientation::Horizontal, 10);
        controls.add_css_class("research-controls");
        for (label, widget) in [
            (
                "HORIZON (TRADING DAYS)",
                horizon.clone().upcast::<gtk4::Widget>(),
            ),
            (
                "MAX RUNTIME (MIN)",
                max_minutes.clone().upcast::<gtk4::Widget>(),
            ),
        ] {
            let field = control(label, &widget);
            field.set_hexpand(true);
            controls.append(&field);
        }
        content.append(&controls);

        let presets = GtkBox::new(Orientation::Horizontal, 6);
        presets.add_css_class("research-presets");
        for days in [5.0, 21.0, 63.0, 126.0, 252.0] {
            let preset = components::button(
                &format!("{days:.0} days"),
                components::ButtonTone::Secondary,
            );
            preset.add_css_class("research-preset");
            preset.set_tooltip_text(Some("Set the research horizon in trading days"));
            let horizon = horizon.clone();
            preset.connect_clicked(move |_| horizon.set_value(days));
            presets.append(&preset);
        }
        content.append(&presets);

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

        let notices = text_label("ui-status");
        notices.set_max_width_chars(110);
        notices.set_visible(false);
        content.append(&notices);

        let actions = components::action_row();
        actions.add_css_class("research-run-actions");
        actions.append(&start);
        content.append(&actions);
        root.append(&content);

        let config = Rc::new(Self {
            root,
            symbol,
            horizon,
            max_minutes,
            start,
            engine_label,
            edit_engine,
            web_search,
            web_search_note,
            web_search_available,
            notices,
            options,
            busy: Cell::new(false),
        });
        config.apply_sensitivity();
        config.refresh_engine_summary();
        config
    }

    /// Open Settings → AI from the engine button.
    pub fn connect_edit_engine<F: Fn() + 'static>(&self, action: F) {
        self.edit_engine.connect_clicked(move |_| action());
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        self.apply_sensitivity();
    }

    pub fn set_notices(&self, notices: &[String]) {
        self.notices.set_text(&notices.join("\n"));
        self.notices.set_visible(!notices.is_empty());
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "horizon_trading_days": self.horizon.value_as_int(),
            "web_search": self.web_search.is_active(),
            "web_search_available": self.web_search_available,
            "engine_summary": self.engine_label.text().to_string(),
            "start_visible": self.start.is_visible(),
        })
    }

    /// Saved AI configuration for dev status and smoke checks.
    pub fn engine_status_json(&self) -> serde_json::Value {
        match AiSettings::load_effective(&self.options) {
            Ok(settings) => serde_json::json!({
                "provider": settings.provider.id(),
                "provider_label": settings.provider.label(),
                "model": settings.model,
                "configured": settings.configured(),
            }),
            Err(error) => serde_json::json!({
                "configured": false,
                "error": error.to_string(),
            }),
        }
    }

    pub fn refresh_engine_summary(&self) {
        let summary = saved_engine_summary(&self.options);
        self.engine_label.set_text(&summary.replace('\n', " · "));
        self.engine_label.set_tooltip_text(Some(&summary));
    }

    pub fn web_search(&self) -> bool {
        self.web_search.is_active()
    }

    pub fn set_web_search(&self, active: bool) {
        self.web_search.set_active(active);
    }

    fn apply_sensitivity(&self) {
        let busy = self.busy.get();
        self.web_search
            .set_sensitive(!busy && self.web_search_available);
        self.web_search_note.set_sensitive(!busy);
        self.symbol.set_sensitive(!busy);
        self.horizon.set_sensitive(!busy);
        self.max_minutes.set_sensitive(!busy);
        self.start.set_sensitive(!busy);
        self.start.set_label(if busy {
            "Research running…"
        } else {
            "Start research"
        });
    }
}

fn saved_engine_summary(options: &ResolveOptions) -> String {
    match AiSettings::load_effective(options) {
        Ok(settings) => engine_summary(
            settings.provider.label(),
            &settings.model,
            settings.configured(),
            &crate::ai::key_status(options, settings.provider, &settings.base_url),
        ),
        Err(error) => format!("Cloud AI: configuration unavailable\n{error}"),
    }
}

fn engine_summary(provider: &str, model: &str, configured: bool, key: &str) -> String {
    let model = if model.trim().is_empty() {
        "No model selected"
    } else {
        model.trim()
    };
    let connection = if configured {
        "Saved in Settings → AI; connection tested there"
    } else {
        "Configuration incomplete; open Settings → AI"
    };
    format!("Cloud AI: {provider} · {model}\n{connection} · {key}")
}

#[cfg(test)]
mod tests {
    use super::engine_summary;

    #[test]
    fn saved_engine_summary_does_not_claim_a_tested_connection() {
        let summary = engine_summary("Custom", "example-model", true, "Saved in keyring");
        assert!(summary.contains("Custom"));
        assert!(summary.contains("example-model"));
        assert!(summary.contains("Saved in Settings → AI"));
        assert!(!summary.contains("reachable"));
    }

    #[test]
    fn saved_engine_summary_calls_out_an_incomplete_configuration() {
        let summary = engine_summary("Custom", "  ", false, "No key saved");
        assert!(summary.contains("No model selected"));
        assert!(summary.contains("Configuration incomplete"));
    }
}
