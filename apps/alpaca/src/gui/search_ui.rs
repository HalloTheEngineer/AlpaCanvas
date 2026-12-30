//! Centered asset-search modal and its interaction state.

use crate::gui::app::WatchRows;
use crate::gui::search::{
    search_hits_filtered, SearchActivation, SearchCategory, SearchHit, SEARCH_RESULT_LIMIT,
};
use crate::gui::state as ui_state;
use crate::gui::{AppState, WatchListUi};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Button, DrawingArea, Label, ListBoxRow};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

mod panel;
mod results;

use panel::PanelWidgets;

pub(crate) struct SearchUi {
    pub(crate) refresh: Rc<dyn Fn()>,
    pub(crate) open: Rc<dyn Fn()>,
}

struct Modal {
    overlay: gtk4::Overlay,
    window: ApplicationWindow,
    widgets: PanelWidgets,
    trigger: Button,
    previous_focus: RefCell<Option<gtk4::Widget>>,
    state: Rc<RefCell<AppState>>,
    activation: SearchActivation,
    hits: RefCell<Vec<SearchHit>>,
    index: StdCell<usize>,
    category: StdCell<SearchCategory>,
    visible: StdCell<bool>,
    generation: StdCell<u64>,
    loading: StdCell<bool>,
    syncing_chips: StdCell<bool>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_search_ui(
    window: &ApplicationWindow,
    root: &gtk4::Box,
    search: &Button,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    chart: &DrawingArea,
    symbol_label: &Label,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) -> SearchUi {
    let overlay = gtk4::Overlay::new();
    overlay.set_child(Some(root));
    overlay.set_vexpand(true);
    window.set_child(Some(&overlay));
    let widgets = panel::build(&overlay);
    let activation = SearchActivation {
        state: state.clone(),
        symbol_label: symbol_label.clone(),
        chart: chart.clone(),
        ensure_chart: ensure_chart.clone(),
        watches: watches.clone(),
        rows: rows.clone(),
        options: options.clone(),
    };
    let modal = Rc::new(Modal {
        overlay: overlay.clone(),
        window: window.clone(),
        widgets,
        trigger: search.clone(),
        previous_focus: RefCell::new(None),
        state: state.clone(),
        activation,
        hits: RefCell::new(Vec::new()),
        index: StdCell::new(0),
        category: StdCell::new(SearchCategory::All),
        visible: StdCell::new(false),
        generation: StdCell::new(0),
        loading: StdCell::new(false),
        syncing_chips: StdCell::new(false),
    });
    modal.sync_chips();

    {
        let weak = Rc::downgrade(&modal);
        search.connect_clicked(move |_| {
            if let Some(modal) = weak.upgrade() {
                modal.open();
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        modal.widgets.scrim.connect_clicked(move |_| {
            if let Some(modal) = weak.upgrade() {
                modal.close();
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        modal.widgets.clear.connect_clicked(move |_| {
            if let Some(modal) = weak.upgrade() {
                modal.clear_query();
            }
        });
    }
    for (category, button, _) in &modal.widgets.chips {
        let weak = Rc::downgrade(&modal);
        let category = *category;
        button.connect_toggled(move |button| {
            let Some(modal) = weak.upgrade() else {
                return;
            };
            if modal.syncing_chips.get() {
                return;
            }
            if !button.is_active() {
                modal.sync_chips();
                return;
            }
            modal.category.set(category);
            modal.sync_chips();
            modal.refresh();
            modal.widgets.entry.grab_focus();
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        modal.widgets.entry.connect_changed(move |entry| {
            if let Some(modal) = weak.upgrade() {
                modal.widgets.clear.set_sensitive(!entry.text().is_empty());
                modal.refresh();
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        modal.widgets.entry.connect_activate(move |_| {
            if let Some(modal) = weak.upgrade() {
                modal.activate_primary();
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        modal.widgets.list.connect_row_activated(move |_, row| {
            if let Some(modal) = weak.upgrade() {
                modal.activate_row(row, false);
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        crate::gui::widgets::on_list_middle_click(&modal.widgets.list, move |row| {
            if let Some(modal) = weak.upgrade() {
                modal.activate_row(row, true);
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(modal) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gtk4::gdk::Key::Escape => {
                    modal.close();
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Down => {
                    results::step(
                        &modal.widgets.list,
                        &modal.widgets.scroll,
                        &modal.hits,
                        &modal.index,
                        1,
                    );
                    glib::Propagation::Stop
                }
                gtk4::gdk::Key::Up => {
                    results::step(
                        &modal.widgets.list,
                        &modal.widgets.scroll,
                        &modal.hits,
                        &modal.index,
                        -1,
                    );
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        modal.widgets.panel.add_controller(keys);
    }
    {
        let weak = Rc::downgrade(&modal);
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                if let Some(modal) = weak.upgrade() {
                    modal.close();
                }
            }
        });
    }
    {
        let weak = Rc::downgrade(&modal);
        window.connect_realize(move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            let weak_width = weak.clone();
            surface.connect_width_notify(move |_| {
                if let Some(modal) = weak_width.upgrade() {
                    modal.fit();
                }
            });
            let weak_height = weak.clone();
            surface.connect_height_notify(move |_| {
                if let Some(modal) = weak_height.upgrade() {
                    modal.fit();
                }
            });
        });
    }

    if crate::gui::dev_actions::enabled() {
        let open_modal = modal.clone();
        let close_modal = modal.clone();
        let clear_modal = modal.clone();
        let category_modal = modal.clone();
        let status_modal = modal.clone();
        crate::gui::dev_actions::register_search(crate::gui::dev_actions::SearchHandle {
            entry: modal.widgets.entry.clone(),
            open: Rc::new(move || open_modal.open()),
            close: Rc::new(move || close_modal.close()),
            clear: Rc::new(move || clear_modal.clear_query()),
            set_category: Rc::new(move |category| category_modal.set_category(category)),
            status: Rc::new(move || status_modal.status()),
        });
    }

    let refresh_modal = modal.clone();
    let open_modal = modal.clone();
    SearchUi {
        refresh: Rc::new(move || refresh_modal.refresh()),
        open: Rc::new(move || open_modal.open()),
    }
}

fn bounds(widget: &impl IsA<gtk4::Widget>, overlay: &gtk4::Overlay) -> Option<serde_json::Value> {
    widget.compute_bounds(overlay).map(|bounds| {
        serde_json::json!({
            "x": bounds.x(),
            "y": bounds.y(),
            "width": bounds.width(),
            "height": bounds.height(),
        })
    })
}

fn focus_name(window: &ApplicationWindow) -> Option<String> {
    let mut current = gtk4::prelude::GtkWindowExt::focus(window);
    let mut fallback = None;
    while let Some(widget) = current {
        let name = widget.widget_name().to_string();
        if name.starts_with("asset-search-") {
            return Some(name);
        }
        if fallback.is_none() && !name.is_empty() {
            fallback = Some(name);
        }
        current = widget.parent();
    }
    fallback
}

impl Modal {
    fn fit(&self) {
        panel::fit(&self.overlay, &self.widgets.panel);
    }

    fn invalidate(&self) -> u64 {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        generation
    }

    fn is_current(&self, generation: u64, query: &str) -> bool {
        self.visible.get()
            && self.generation.get() == generation
            && self.widgets.entry.text().trim() == query
    }

    fn sync_chips(&self) {
        let tradingview =
            self.state.borrow().settings.market_data == ui_state::MarketDataSource::TradingView;
        if self.category.get() == SearchCategory::Funds && !tradingview {
            self.category.set(SearchCategory::All);
        }
        self.syncing_chips.set(true);
        for (category, button, child) in &self.widgets.chips {
            let supported = *category != SearchCategory::Funds || tradingview;
            child.set_visible(supported);
            button.set_visible(supported);
            button.set_active(*category == self.category.get());
        }
        self.syncing_chips.set(false);
    }

    fn set_category(self: &Rc<Self>, category: SearchCategory) {
        let tradingview =
            self.state.borrow().settings.market_data == ui_state::MarketDataSource::TradingView;
        if category == SearchCategory::Funds && !tradingview {
            return;
        }
        self.category.set(category);
        self.sync_chips();
        self.refresh();
    }

    fn clear_query(&self) {
        self.widgets.entry.set_text("");
        self.widgets.entry.grab_focus();
    }

    fn show_message(&self, message: &str) {
        self.widgets.status.set_text(message);
        self.widgets.status.set_visible(true);
        self.widgets.scroll.set_visible(false);
    }

    fn clear_results(&self) {
        results::clear(
            &self.widgets.list,
            &self.widgets.scroll,
            &self.hits,
            &self.index,
        );
    }

    fn open(&self) {
        self.fit();
        if self.visible.get() {
            self.widgets.entry.grab_focus();
            return;
        }
        self.previous_focus
            .replace(gtk4::prelude::GtkWindowExt::focus(&self.window));
        self.visible.set(true);
        self.invalidate();
        if let Some(background) = self.overlay.child() {
            background.set_sensitive(false);
        }
        self.widgets.scrim.set_visible(true);
        self.widgets.panel.set_visible(true);
        self.category.set(SearchCategory::All);
        self.sync_chips();
        self.widgets.entry.set_text("");
        self.clear_results();
        self.show_message("Type a symbol or company name");
        self.widgets.clear.set_sensitive(false);
        self.widgets.entry.grab_focus();
    }

    fn close(&self) {
        if !self.visible.get() {
            return;
        }
        self.visible.set(false);
        self.invalidate();
        self.loading.set(false);
        self.widgets.scrim.set_visible(false);
        self.widgets.panel.set_visible(false);
        if let Some(background) = self.overlay.child() {
            background.set_sensitive(true);
        }
        self.widgets.entry.set_text("");
        self.clear_results();
        self.category.set(SearchCategory::All);
        self.sync_chips();
        self.widgets.clear.set_sensitive(false);
        self.show_message("Type a symbol or company name");
        let restored = self.previous_focus.take().is_some_and(|widget| {
            widget.is_visible() && widget.is_sensitive() && widget.grab_focus()
        });
        if !restored {
            self.trigger.grab_focus();
        }
    }

    fn refresh(self: &Rc<Self>) {
        if !self.visible.get() {
            return;
        }
        self.sync_chips();
        let generation = self.invalidate();
        self.loading.set(false);
        self.clear_results();
        let query = self.widgets.entry.text().trim().to_string();
        if query.is_empty() {
            self.show_message("Type a symbol or company name");
            return;
        }
        let category = self.category.get();
        let tradingview =
            self.state.borrow().settings.market_data == ui_state::MarketDataSource::TradingView;
        if tradingview {
            self.loading.set(true);
            self.show_message("Searching…");
            let network = self.state.borrow().core.network.clone();
            let weak = Rc::downgrade(self);
            glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
                let Some(modal) = weak.upgrade() else {
                    return;
                };
                if !modal.is_current(generation, &query) {
                    return;
                }
                let rx = crate::gui::search_tv::schedule(query.clone(), network, category);
                let weak = Rc::downgrade(&modal);
                glib::spawn_future_local(async move {
                    let Ok(matches) = rx.recv().await else {
                        return;
                    };
                    let Some(modal) = weak.upgrade() else {
                        return;
                    };
                    if !modal.is_current(generation, &query) {
                        return;
                    }
                    modal.loading.set(false);
                    modal.show_results(matches);
                });
            });
        } else {
            let matches = {
                let state = self.state.borrow();
                search_hits_filtered(
                    &query,
                    &state.account.assets,
                    &state.watchlist.lists,
                    category,
                    SEARCH_RESULT_LIMIT,
                )
            };
            self.show_results(matches);
            self.search_webull(generation, query, category);
        }
    }

    /// Add Webull listings that the local asset list does not know about. The
    /// local results stay on screen, so a slow or failing guest request never
    /// blocks typing.
    fn search_webull(self: &Rc<Self>, generation: u64, query: String, category: SearchCategory) {
        if !crate::research::webull_capability("search") {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(240), move || {
            let Some(modal) = weak.upgrade() else {
                return;
            };
            if !modal.is_current(generation, &query) {
                return;
            }
            let rx = crate::gui::search_webull::schedule(query.clone(), category);
            let weak = Rc::downgrade(&modal);
            glib::spawn_future_local(async move {
                let Ok(extra) = rx.recv().await else {
                    return;
                };
                if extra.is_empty() {
                    return;
                }
                let Some(modal) = weak.upgrade() else {
                    return;
                };
                if !modal.is_current(generation, &query) {
                    return;
                }
                let merged = super::search::merge_hits(&modal.hits.borrow(), extra);
                modal.show_results(merged);
            });
        });
    }

    fn show_results(&self, matches: Vec<SearchHit>) {
        let category = self.category.get();
        let matches: Vec<SearchHit> = matches
            .into_iter()
            .filter(|hit| category.matches(hit))
            .take(SEARCH_RESULT_LIMIT)
            .collect();
        if matches.is_empty() {
            let query = self.widgets.entry.text();
            self.show_message(&format!("No results for “{query}”"));
            return;
        }
        results::show(
            &self.widgets.list,
            &self.widgets.scroll,
            &self.hits,
            &self.index,
            matches,
        );
        self.widgets.status.set_visible(false);
        self.widgets.scroll.set_visible(true);
    }

    /// The row the user is about to activate, with its provider identity.
    fn selected_hit(&self) -> Option<SearchHit> {
        let hits = self.hits.borrow();
        let hit = self
            .widgets
            .list
            .selected_row()
            .and_then(|row| hits.get(row.index().max(0) as usize))
            .or_else(|| hits.first())?;
        Some(hit.clone())
    }

    /// Open a symbol and, when the row carries a Webull listing, record that
    /// exact listing so later quotes and charts reuse it instead of resolving
    /// the symbol again.
    fn activate_hit(&self, hit: &SearchHit, new_tab: bool) {
        let symbol = hit.symbol.trim().to_string();
        if symbol.is_empty() {
            return;
        }
        if let Some(listing) = hit.webull.as_ref() {
            crate::gui::search_webull::remember(listing);
        }
        self.close();
        if new_tab {
            self.activation.activate_new_tab(&symbol);
        } else {
            self.activation.activate(&symbol);
        }
    }

    fn activate_primary(&self) {
        if let Some(hit) = self.selected_hit() {
            self.activate_hit(&hit, false);
            return;
        }
        let query = self.widgets.entry.text().trim().to_ascii_uppercase();
        let symbol = query.split_whitespace().next().unwrap_or("").to_string();
        if symbol.is_empty() {
            return;
        }
        self.close();
        self.activation.activate(&symbol);
    }

    fn activate_row(&self, row: &ListBoxRow, new_tab: bool) {
        let index = row.index().max(0) as usize;
        let hit = self.hits.borrow().get(index).cloned();
        match hit {
            Some(hit) => self.activate_hit(&hit, new_tab),
            None => {
                let symbol = row.widget_name().to_string();
                if symbol.is_empty() {
                    return;
                }
                self.close();
                if new_tab {
                    self.activation.activate_new_tab(&symbol);
                } else {
                    self.activation.activate(&symbol);
                }
            }
        }
    }

    fn status(&self) -> serde_json::Value {
        let panel = bounds(&self.widgets.panel, &self.overlay);
        let trigger = bounds(&self.trigger, &self.overlay);
        let entry = bounds(&self.widgets.entry, &self.overlay);
        let first_row = self
            .widgets
            .list
            .row_at_index(0)
            .and_then(|row| bounds(&row, &self.overlay));
        let selected_row = self
            .widgets
            .list
            .selected_row()
            .and_then(|row| bounds(&row, &self.overlay));
        let scroll = bounds(&self.widgets.scroll, &self.overlay);
        let focus = focus_name(&self.window);
        let symbols: Vec<String> = self
            .hits
            .borrow()
            .iter()
            .map(|hit| hit.symbol.clone())
            .collect();
        let selected = self
            .hits
            .borrow()
            .get(self.index.get())
            .map(|hit| hit.symbol.clone());
        let categories: Vec<&str> = self
            .widgets
            .chips
            .iter()
            .filter(|(_, button, _)| button.is_visible())
            .map(|(category, _, _)| category.as_id())
            .collect();
        let chip_rects: serde_json::Map<String, serde_json::Value> = self
            .widgets
            .chips
            .iter()
            .filter(|(_, button, _)| button.is_visible())
            .map(|(category, button, _)| {
                (
                    category.as_id().to_string(),
                    bounds(button, &self.overlay).unwrap_or(serde_json::Value::Null),
                )
            })
            .collect();
        serde_json::json!({
            "visible": self.visible.get(),
            "scrim_visible": self.widgets.scrim.is_visible(),
            "compact": self.widgets.panel.has_css_class("compact"),
            "background_sensitive": self.overlay.child().map(|widget| widget.is_sensitive()),
            "focus": focus,
            "trigger": trigger,
            "entry": entry,
            "first_row": first_row,
            "selected_row": selected_row,
            "scroll": scroll,
            "scroll_value": self.widgets.scroll.vadjustment().value(),
            "query": self.widgets.entry.text().to_string(),
            "category": self.category.get().as_id(),
            "categories": categories,
            "chip_rects": chip_rects,
            "hits": symbols.len(),
            "symbols": symbols,
            "selected": selected,
            "selected_index": self.index.get(),
            "loading": self.loading.get(),
            "generation": self.generation.get(),
            "panel": panel,
            "overlay": {
                "width": self.overlay.width(),
                "height": self.overlay.height(),
            },
        })
    }
}
