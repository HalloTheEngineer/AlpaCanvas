//! Reusable AI provider and model controls for Settings and Research.

use crate::ai::{AiProvider, AiSettings};
use crate::gui::components;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{
    glib, Box as GtkBox, Button, DropDown, Entry, Expression, Label, Orientation, StringList,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Where the selector is used decides how its rows are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AiLayout {
    /// Two-column settings rows for the wide Settings dialog.
    Dialog,
    /// Stacked fields for the narrow Research run card.
    Compact,
}

pub(crate) struct AiSelector {
    pub root: GtkBox,
    pub provider: DropDown,
    pub base_url: Entry,
    pub model: DropDown,
    pub custom_model: Entry,
    pub refresh: Button,
    pub status: Label,
    pub key_status: Label,
    options: ResolveOptions,
    settings: Rc<RefCell<AiSettings>>,
    labels: Rc<RefCell<Vec<String>>>,
    model_list: StringList,
    api_key: Entry,
    save_key: Button,
    clear_key: Button,
    syncing: Rc<Cell<bool>>,
    save_token: Rc<Cell<u64>>,
    refresh_token: Rc<Cell<u64>>,
    refreshing: Rc<Cell<bool>>,
    sensitive: Rc<Cell<bool>>,
    dirty: Rc<Cell<bool>>,
}

impl AiSelector {
    pub fn new(options: ResolveOptions, advanced: bool) -> Rc<Self> {
        Self::build(options, advanced, AiLayout::Dialog)
    }

    /// Stacked provider, model, and credential fields for a narrow container.
    pub fn compact(options: ResolveOptions) -> Rc<Self> {
        Self::build(options, true, AiLayout::Compact)
    }

    fn build(options: ResolveOptions, advanced: bool, layout: AiLayout) -> Rc<Self> {
        let (settings, load_error) = match AiSettings::load_effective(&options) {
            Ok(settings) => (settings, None),
            Err(error) => (AiSettings::default(), Some(error.to_string())),
        };
        let provider_labels = AiProvider::ALL.map(|provider| provider.label());
        let provider = crate::gui::widgets::custom_drop_down(&provider_labels);
        provider.set_selected(
            AiProvider::ALL
                .iter()
                .position(|candidate| *candidate == settings.provider)
                .unwrap_or(0) as u32,
        );
        provider.set_tooltip_text(Some("Choose an OpenAI-compatible provider preset"));
        let base_url = Entry::new();
        base_url.set_text(&settings.base_url);
        base_url.set_placeholder_text(Some("https://provider.example/v1"));
        base_url.set_width_chars(30);
        base_url.set_tooltip_text(Some(
            "Remote providers require HTTPS; loopback HTTP is allowed",
        ));
        let model_list = StringList::new(&[]);
        let model = crate::gui::widgets::style_drop_down(&DropDown::new(
            Some(model_list.clone()),
            None::<Expression>,
        ));
        model.set_hexpand(true);
        model.set_tooltip_text(Some("Choose a discovered model or select Custom model"));
        let custom_model = Entry::new();
        custom_model.set_placeholder_text(Some("Custom model ID"));
        custom_model.set_width_chars(22);
        let refresh = components::button("Refresh models", components::ButtonTone::Secondary);
        refresh.set_tooltip_text(Some("Fetch /models from the selected provider"));
        let status = Label::new(None);
        status.add_css_class(components::ROW_DETAIL_CLASS);
        status.set_xalign(0.0);
        status.set_wrap(true);
        status.set_max_width_chars(72);
        let key_status = Label::new(None);
        key_status.add_css_class(components::ROW_DETAIL_CLASS);
        key_status.set_xalign(0.0);
        key_status.set_wrap(true);
        key_status.set_max_width_chars(72);
        let api_key = Entry::new();
        api_key.set_placeholder_text(Some("API key (never displayed)"));
        api_key.set_input_purpose(gtk4::InputPurpose::Password);
        api_key.set_visibility(false);
        api_key.set_width_chars(18);
        let save_key = components::button("Save key", components::ButtonTone::Primary);
        let clear_key = components::button("Clear key", components::ButtonTone::Ghost);
        let root = build_root(
            advanced,
            layout,
            &provider,
            &base_url,
            &model,
            &custom_model,
            &refresh,
            &status,
            &api_key,
            &save_key,
            &clear_key,
            &key_status,
        );
        let selector = Rc::new(Self {
            root,
            provider,
            base_url,
            model,
            custom_model,
            refresh,
            status,
            key_status,
            options,
            settings: Rc::new(RefCell::new(settings)),
            labels: Rc::new(RefCell::new(Vec::new())),
            model_list,
            api_key,
            save_key,
            clear_key,
            syncing: Rc::new(Cell::new(false)),
            save_token: Rc::new(Cell::new(0)),
            refresh_token: Rc::new(Cell::new(0)),
            refreshing: Rc::new(Cell::new(false)),
            sensitive: Rc::new(Cell::new(true)),
            dirty: Rc::new(Cell::new(false)),
        });
        selector.rebuild_models();
        selector.wire();
        selector.update_key_status();
        selector.update_status();
        if let Some(error) = load_error {
            selector
                .status
                .set_text(&format!("Could not load AI settings: {error}"));
        }
        selector
    }

    pub fn settings(&self) -> AiSettings {
        self.settings.borrow().clone()
    }

    pub fn has_explicit_selection(&self) -> bool {
        self.dirty.get()
    }

    /// Refresh an untouched selector from the latest saved/environment values.
    /// Explicit Research edits are never overwritten by this reload.
    pub fn reload_if_clean(&self) {
        if self.dirty.get() {
            return;
        }
        match AiSettings::load_effective(&self.options) {
            Ok(settings) => {
                *self.settings.borrow_mut() = settings;
                self.save_token.set(self.save_token.get().wrapping_add(1));
                self.rebuild_models();
                self.update_key_status();
                self.update_status();
            }
            Err(error) => self
                .status
                .set_text(&format!("Could not reload AI settings: {error}")),
        }
    }

    pub fn save_now(&self) -> Result<(), String> {
        let mut settings = self.settings();
        settings.mark_configured();
        if let Err(error) = settings.save(&self.options) {
            self.status
                .set_text(&format!("Could not save AI settings: {error}"));
            return Err(error.to_string());
        }
        *self.settings.borrow_mut() = settings;
        Ok(())
    }

    /// Flush pending edits when a dialog or tab is closed before the debounce
    /// timer fires. The dirty flag remains set so an explicit Research
    /// selection keeps its override precedence for the current panel.
    pub fn flush(&self) {
        self.save_token.set(self.save_token.get().wrapping_add(1));
        if self.dirty.get() {
            if let Err(error) = self.save_now() {
                tracing::warn!(%error, "could not flush AI settings");
            }
        }
    }

    pub fn set_sensitive(&self, sensitive: bool) {
        self.sensitive.set(sensitive);
        self.sync_sensitive();
    }

    pub fn set_base_url(&self, value: &str) -> bool {
        let value = value.trim();
        if value.is_empty() {
            return false;
        }
        self.dirty.set(true);
        self.base_url.set_text(value);
        true
    }

    pub fn select_provider(&self, id: &str) -> bool {
        let Some(index) = AiProvider::ALL
            .iter()
            .position(|provider| provider.id() == id || provider.label() == id)
        else {
            return false;
        };
        self.dirty.set(true);
        self.provider.set_selected(index as u32);
        true
    }

    pub fn select_model(self: &Rc<Self>, model: &str) -> bool {
        let model = model.trim();
        if model.is_empty() {
            return false;
        }
        self.dirty.set(true);
        let index = self.settings().models.iter().position(|item| item == model);
        let custom_index = self.labels.borrow().len().saturating_sub(1);
        self.syncing.set(true);
        if let Some(index) = index {
            self.model.set_selected(index as u32);
            self.custom_model.set_text("");
        } else {
            self.model.set_selected(custom_index as u32);
            self.custom_model.set_text(model);
        }
        self.syncing.set(false);
        self.settings.borrow_mut().model = model.to_string();
        self.settings.borrow_mut().mark_configured();
        self.update_status();
        self.schedule_save();
        true
    }

    pub fn refresh_models(self: &Rc<Self>) {
        self.start_refresh();
    }

    pub fn status_json(&self) -> serde_json::Value {
        let settings = self.settings();
        serde_json::json!({
            "configured": settings.configured(),
            "dirty": self.dirty.get(),
            "provider": settings.provider.id(),
            "provider_label": settings.provider.label(),
            "base_url": crate::ai::display_base_url(&settings.base_url),
            "model": settings.model,
            "models": settings.models.len(),
            "status": self.status.text().to_string(),
            "key_status": self.key_status.text().to_string(),
            "refreshing": self.refreshing.get(),
        })
    }

    fn wire(self: &Rc<Self>) {
        {
            let weak = Rc::downgrade(self);
            self.provider.connect_selected_notify(move |dropdown| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                if selector.syncing.get() {
                    return;
                }
                let Some(provider) = AiProvider::ALL.get(dropdown.selected() as usize).copied()
                else {
                    return;
                };
                if selector.settings.borrow().provider == provider {
                    return;
                }
                selector.dirty.set(true);
                selector.settings.borrow_mut().select_provider(provider);
                selector.invalidate_refresh();
                selector.syncing.set(true);
                selector.base_url.set_text(provider.default_base_url());
                selector.custom_model.set_text("");
                selector.syncing.set(false);
                selector.rebuild_models();
                selector.update_key_status();
                selector.update_status();
                selector.schedule_save();
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.base_url.connect_changed(move |entry| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                if selector.syncing.get() {
                    return;
                }
                selector.dirty.set(true);
                selector.settings.borrow_mut().base_url = entry.text().trim().to_string();
                selector.settings.borrow_mut().mark_configured();
                selector.invalidate_refresh();
                selector.update_key_status();
                selector.update_status();
                selector.schedule_save();
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.model.connect_selected_notify(move |dropdown| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                if selector.syncing.get() {
                    return;
                }
                let labels = selector.labels.borrow();
                let Some(label) = labels.get(dropdown.selected() as usize).cloned() else {
                    return;
                };
                drop(labels);
                if label == "Custom model…" {
                    selector.dirty.set(true);
                    let custom = selector.custom_model.text().trim().to_string();
                    selector.settings.borrow_mut().model = custom;
                    selector.settings.borrow_mut().mark_configured();
                    selector.update_status();
                    selector.schedule_save();
                    selector.custom_model.grab_focus();
                    return;
                }
                if label == "No models loaded" {
                    return;
                }
                selector.dirty.set(true);
                selector.syncing.set(true);
                selector.custom_model.set_text("");
                selector.syncing.set(false);
                selector.settings.borrow_mut().model = label.clone();
                selector.settings.borrow_mut().mark_configured();
                selector.update_status();
                selector.schedule_save();
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.custom_model.connect_changed(move |entry| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                if selector.syncing.get() {
                    return;
                }
                selector.dirty.set(true);
                selector.settings.borrow_mut().model = entry.text().trim().to_string();
                selector.settings.borrow_mut().mark_configured();
                let custom_index = selector.labels.borrow().len().saturating_sub(1);
                selector.syncing.set(true);
                selector.model.set_selected(custom_index as u32);
                selector.syncing.set(false);
                selector.update_status();
                selector.schedule_save();
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.refresh.connect_clicked(move |_| {
                if let Some(selector) = weak.upgrade() {
                    selector.start_refresh();
                }
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.save_key.connect_clicked(move |_| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                let provider = selector.settings.borrow().provider;
                match crate::ai::save_key(&selector.options, provider, &selector.api_key.text()) {
                    Ok(()) => {
                        selector.api_key.set_text("");
                        selector.update_key_status();
                    }
                    Err(error) => selector
                        .key_status
                        .set_text(&format!("Save failed: {error}")),
                }
            });
        }
        {
            let weak = Rc::downgrade(self);
            self.clear_key.connect_clicked(move |_| {
                let Some(selector) = weak.upgrade() else {
                    return;
                };
                let provider = selector.settings.borrow().provider;
                match crate::ai::clear_key(&selector.options, provider) {
                    Ok(()) => {
                        selector.api_key.set_text("");
                        selector.update_key_status();
                    }
                    Err(error) => selector
                        .key_status
                        .set_text(&format!("Clear failed: {error}")),
                }
            });
        }
    }

    fn schedule_save(self: &Rc<Self>) {
        let token = self.save_token.get().wrapping_add(1);
        self.save_token.set(token);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(350), move || {
            let Some(selector) = weak.upgrade() else {
                return;
            };
            if selector.save_token.get() == token {
                let _ = selector.save_now();
            }
        });
    }

    fn invalidate_refresh(&self) {
        self.refresh_token
            .set(self.refresh_token.get().wrapping_add(1));
        self.refreshing.set(false);
        self.sync_sensitive();
    }

    fn start_refresh(self: &Rc<Self>) {
        self.reload_if_clean();
        if let Err(error) = self.save_now() {
            self.status
                .set_text(&format!("Save AI settings before refreshing: {error}"));
            return;
        }
        let generation = self.refresh_token.get().wrapping_add(1);
        self.refresh_token.set(generation);
        self.refreshing.set(true);
        self.sync_sensitive();
        self.status
            .set_text("Loading models from the selected provider…");
        let (sender, receiver) = async_channel::bounded(1);
        let options = self.options.clone();
        let settings = self.settings();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())
                .and_then(|runtime| {
                    runtime
                        .block_on(crate::ai::fetch_models(&options, &settings))
                        .map_err(|error| error.to_string())
                });
            let _ = sender.send_blocking(result);
        });
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Ok(result) = receiver.recv().await else {
                return;
            };
            if let Some(selector) = weak.upgrade() {
                selector.finish_refresh(generation, result);
            }
        });
    }

    fn finish_refresh(&self, generation: u64, result: Result<Vec<String>, String>) {
        if self.refresh_token.get() != generation {
            return;
        }
        self.refreshing.set(false);
        self.sync_sensitive();
        match result {
            Ok(models) => {
                let count = models.len();
                {
                    let mut settings = self.settings.borrow_mut();
                    settings.models = models;
                    if settings.model.trim().is_empty() {
                        settings.model = settings.models.first().cloned().unwrap_or_default();
                    }
                    settings.mark_configured();
                }
                self.rebuild_models();
                if let Err(error) = self.save_now() {
                    self.status
                        .set_text(&format!("Models loaded but not saved: {error}"));
                    return;
                }
                self.status.set_text(&format!("{count} model(s) available"));
            }
            Err(error) => self
                .status
                .set_text(&format!("Model refresh failed: {error}")),
        }
        self.update_key_status();
    }

    fn rebuild_models(&self) {
        let settings = self.settings();
        let mut labels = settings.models.clone();
        if labels.is_empty() {
            labels.push("No models loaded".to_string());
        }
        labels.push("Custom model…".to_string());
        *self.labels.borrow_mut() = labels.clone();
        self.syncing.set(true);
        while self.model_list.n_items() > 0 {
            self.model_list.remove(0);
        }
        for label in &labels {
            self.model_list.append(label);
        }
        let selected = settings
            .models
            .iter()
            .position(|model| *model == settings.model)
            .unwrap_or_else(|| {
                if settings.model.trim().is_empty() && settings.models.is_empty() {
                    0
                } else {
                    labels.len().saturating_sub(1)
                }
            });
        self.model.set_selected(selected as u32);
        let custom = if settings.models.contains(&settings.model) {
            ""
        } else {
            settings.model.as_str()
        };
        self.custom_model.set_text(custom);
        self.syncing.set(false);
    }

    fn update_status(&self) {
        let settings = self.settings();
        let model = if settings.model.trim().is_empty() {
            "no model selected"
        } else {
            settings.model.as_str()
        };
        self.status.set_text(&format!(
            "{} · {} · {} cached model(s)",
            settings.provider.label(),
            model,
            settings.models.len()
        ));
        self.base_url.set_tooltip_text(Some(&format!(
            "Endpoint: {}",
            crate::ai::display_base_url(&settings.base_url)
        )));
    }

    fn update_key_status(&self) {
        let settings = self.settings();
        self.key_status.set_text(&crate::ai::key_status(
            &self.options,
            settings.provider,
            &settings.base_url,
        ));
    }

    fn sync_sensitive(&self) {
        let enabled = self.sensitive.get();
        self.provider.set_sensitive(enabled);
        self.base_url.set_sensitive(enabled);
        self.model.set_sensitive(enabled);
        self.custom_model.set_sensitive(enabled);
        self.refresh
            .set_sensitive(enabled && !self.refreshing.get());
        self.api_key.set_sensitive(enabled);
        self.save_key.set_sensitive(enabled);
        self.clear_key.set_sensitive(enabled);
    }
}

#[allow(clippy::too_many_arguments)]
fn build_root(
    advanced: bool,
    layout: AiLayout,
    provider: &DropDown,
    base_url: &Entry,
    model: &DropDown,
    custom_model: &Entry,
    refresh: &Button,
    status: &Label,
    api_key: &Entry,
    save_key: &Button,
    clear_key: &Button,
    key_status: &Label,
) -> GtkBox {
    let root = GtkBox::new(
        Orientation::Vertical,
        if layout == AiLayout::Compact { 12 } else { 8 },
    );
    if layout == AiLayout::Compact {
        build_compact(
            &root,
            provider,
            base_url,
            model,
            custom_model,
            refresh,
            status,
            api_key,
            save_key,
            clear_key,
            key_status,
        );
        return root;
    }
    if advanced {
        root.append(&components::section("PROVIDER"));
        root.append(&components::settings_row(
            "Provider",
            "Preset endpoints; Custom accepts any compatible endpoint.",
            provider,
        ));
        root.append(&components::settings_row(
            "Base URL",
            "Saved as non-secret configuration. Remote endpoints require HTTPS.",
            base_url,
        ));
        root.append(&components::section("MODEL"));
        root.append(&components::settings_row(
            "Model",
            "Refresh the provider catalog or choose Custom model.",
            model,
        ));
        root.append(&components::settings_row(
            "Custom model ID",
            "Used when the desired model is not in the catalog.",
            custom_model,
        ));
        root.append(&components::settings_row(
            "Model catalog",
            "Fetches /models without starting a research run.",
            refresh,
        ));
        root.append(status);
        root.append(&components::section("CREDENTIALS"));
        let controls = GtkBox::new(Orientation::Horizontal, 6);
        controls.append(api_key);
        controls.append(save_key);
        controls.append(clear_key);
        let credentials = GtkBox::new(Orientation::Vertical, 4);
        credentials.append(&controls);
        credentials.append(key_status);
        root.append(&components::settings_row(
            "API key",
            "Stored in the configured secret backend; environment variables take precedence.",
            &credentials,
        ));
    } else {
        let controls = components::flow(3);
        for (label, widget) in [
            ("AI PROVIDER", provider.clone().upcast::<gtk4::Widget>()),
            ("ENDPOINT", base_url.clone().upcast::<gtk4::Widget>()),
            ("MODEL", model.clone().upcast::<gtk4::Widget>()),
            (
                "CUSTOM MODEL",
                custom_model.clone().upcast::<gtk4::Widget>(),
            ),
            ("", refresh.clone().upcast::<gtk4::Widget>()),
        ] {
            controls.append(&components::field(label, &widget));
        }
        root.append(&controls);
        root.append(status);
        root.append(key_status);
    }
    root
}

#[allow(clippy::too_many_arguments)]
fn build_compact(
    root: &GtkBox,
    provider: &DropDown,
    base_url: &Entry,
    model: &DropDown,
    custom_model: &Entry,
    refresh: &Button,
    status: &Label,
    api_key: &Entry,
    save_key: &Button,
    clear_key: &Button,
    key_status: &Label,
) {
    base_url.set_hexpand(true);
    model.set_hexpand(true);
    custom_model.set_hexpand(true);
    api_key.set_hexpand(true);

    root.append(&components::section("PROVIDER"));
    root.append(&components::field("AI provider", provider));
    root.append(&components::field("Base URL", base_url));

    root.append(&components::section("MODEL"));
    root.append(&components::field("Model", model));
    root.append(&components::field("Custom model ID", custom_model));
    let refresh_row = GtkBox::new(Orientation::Horizontal, 0);
    refresh_row.set_halign(gtk4::Align::Start);
    refresh_row.append(refresh);
    root.append(&refresh_row);
    root.append(status);

    root.append(&components::section("CREDENTIALS"));
    let key_row = GtkBox::new(Orientation::Horizontal, 8);
    key_row.append(api_key);
    key_row.append(save_key);
    key_row.append(clear_key);
    root.append(&components::field("API key", &key_row));
    root.append(key_status);
}
