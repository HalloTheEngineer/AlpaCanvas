//! Cache and window settings.

use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation};

use super::{cache_stats_text, equity_cache_stats_text, human_size, section_label, settings_row};
use alpa_research::{PrunePolicy, RunStore};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) fn build() -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&section_label("CACHE"));
    let cache = alpa_client::BarsCache::discover();
    let cache_summary = Label::new(Some(&cache_stats_text(&cache)));
    cache_summary.add_css_class("settings-row-detail");
    cache_summary.set_xalign(0.0);
    cache_summary.set_wrap(true);
    cache_summary.set_max_width_chars(50);

    let clear_cache = Button::with_label("Clear");
    clear_cache.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Historical bars",
        "On-disk bars. The open chart stays loaded.",
        &clear_cache,
    ));
    body.append(&cache_summary);
    if let Some(root) = cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = cache.clone();
        let stats = cache_summary.clone();
        clear_cache.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    let equity_cache = alpa_client::EquityCache::discover();
    let equity_summary = Label::new(Some(&equity_cache_stats_text(&equity_cache)));
    equity_summary.add_css_class("settings-row-detail");
    equity_summary.set_xalign(0.0);
    equity_summary.set_wrap(true);
    equity_summary.set_max_width_chars(50);

    let clear_equity = Button::with_label("Clear");
    clear_equity.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Account equity",
        "Account-scoped, stored 0600. Clear to remove.",
        &clear_equity,
    ));
    body.append(&equity_summary);
    if let Some(root) = equity_cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = equity_cache.clone();
        let stats = equity_summary.clone();
        clear_equity.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    body.append(&section_label("RESEARCH"));
    match RunStore::discover() {
        Ok(store) => {
            let research_summary = Label::new(Some(&research_stats_text(&store)));
            research_summary.add_css_class("settings-row-detail");
            research_summary.set_xalign(0.0);
            research_summary.set_wrap(true);
            research_summary.set_max_width_chars(50);

            let prune = Button::with_label("Prune");
            prune.set_valign(gtk4::Align::Center);
            body.append(&settings_row(
                "Saved research runs",
                "Reports and event logs stored locally. Pruning keeps the newest 100 runs per symbol and the last 365 days.",
                &prune,
            ));
            body.append(&research_summary);

            let armed = Rc::new(Cell::new(false));
            {
                let store = store.clone();
                let stats = research_summary.clone();
                let button = prune.clone();
                let armed = armed.clone();
                prune.connect_clicked(move |_| {
                    if !armed.get() {
                        armed.set(true);
                        button.set_label("Confirm prune");
                        button.add_css_class("destructive-action");
                        stats.set_text(
                            "This removes runs older than 365 days or beyond the newest 100 per symbol. Click Confirm prune to proceed.",
                        );
                        return;
                    }
                    let protect =
                        crate::gui::research::protected_run().into_iter().collect::<Vec<_>>();
                    match store.prune(PrunePolicy::default(), &protect, false, None) {
                        Ok(report) => {
                            stats.set_text(&format!(
                                "Removed {} run(s), freed {} · {}",
                                report.removed_runs,
                                human_size(report.removed_bytes),
                                research_stats_text(&store)
                            ));
                            armed.set(false);
                            button.set_label("Prune");
                            button.remove_css_class("destructive-action");
                        }
                        Err(error) => stats.set_text(&format!("Prune failed: {error}")),
                    }
                });
            }
        }
        Err(error) => {
            let unavailable = Label::new(Some(&format!("Research storage unavailable: {error}")));
            unavailable.add_css_class("settings-row-detail");
            unavailable.set_xalign(0.0);
            unavailable.set_wrap(true);
            body.append(&unavailable);
        }
    }

    body.append(&section_label("WINDOW"));
    let decorations = if std::env::var("ALPA_NATIVE_DECORATIONS").as_deref() == Ok("1") {
        "Using the system title bar."
    } else {
        "Borderless chrome. Relaunch with ALPA_NATIVE_DECORATIONS=1 for system title bars."
    };
    let decorations_label = Label::new(Some(decorations));
    decorations_label.add_css_class("settings-row-detail");
    decorations_label.set_xalign(0.0);
    decorations_label.set_wrap(true);
    decorations_label.set_max_width_chars(50);
    body.append(&decorations_label);

    body
}

fn research_stats_text(store: &RunStore) -> String {
    match store.storage_stats() {
        Ok(stats) => format!(
            "{} run(s) · {} symbol(s) · {}",
            stats.runs,
            stats.symbols,
            human_size(stats.bytes)
        ),
        Err(error) => format!("Unavailable: {error}"),
    }
}
