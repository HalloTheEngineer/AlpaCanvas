//! Developer actions for the Research tab.

use super::{simple_action, string_action};
use crate::gui::{research, tabs};
use gtk4::Application;

pub(super) fn register(app: &Application) {
    simple_action(app, "dev-open-research", tabs::open_research);
    string_action(app, "dev-research-start", |value| {
        if !research::dev_start(value) {
            tracing::warn!(%value, "dev-research-start found no open Research panel");
        }
    });
    string_action(app, "dev-research-config", |value| {
        let Some((key, value)) = value.split_once('=') else {
            tracing::warn!(%value, "expected key=value for dev-research-config");
            return;
        };
        if !research::dev_config(key.trim(), value.trim()) {
            tracing::warn!(%value, "Research panel rejected developer configuration");
        }
    });
    string_action(app, "dev-research-load", |value| {
        research::dev_load(value);
    });
    string_action(app, "dev-research-open", |value| {
        if !research::dev_open(value) {
            tracing::warn!(%value, "dev-research-open found no saved run");
        }
    });
    string_action(app, "dev-research-step", |value| {
        if !research::dev_step(value.trim()) {
            tracing::warn!(%value, "dev-research-step was rejected");
        }
    });
    string_action(app, "dev-research-scroll", |value| {
        research::dev_scroll(value);
    });
    simple_action(app, "dev-research-fair-value", || {
        if !research::dev_fair_value() {
            tracing::warn!("dev-research-fair-value found no loaded report");
        }
    });
    simple_action(app, "dev-research-earnings", || {
        if !research::dev_earnings() {
            tracing::warn!("dev-research-earnings found no loaded report");
        }
    });
    simple_action(app, "dev-research-debate", || {
        if !research::dev_debate() {
            tracing::warn!("dev-research-debate found no loaded report");
        }
    });
    simple_action(app, "dev-research-forecast-history", || {
        if !research::dev_forecast_history() {
            tracing::warn!("dev-research-forecast-history found no price model");
        }
    });
    string_action(app, "dev-research-tab", |value| {
        if !research::dev_tab(value) {
            tracing::warn!(%value, "dev-research-tab was rejected");
        }
    });
    string_action(app, "dev-research-citation", |value| {
        if !research::dev_citation(value) {
            tracing::warn!(%value, "dev-research-citation was rejected");
        }
    });
    string_action(app, "dev-research-citation-focus", |value| {
        if !research::dev_citation_focus(value) {
            tracing::warn!(%value, "dev-research-citation-focus was rejected");
        }
    });
    string_action(app, "dev-research-overlay", |value| {
        if !research::dev_overlay(value) {
            tracing::warn!(%value, "dev-research-overlay found no disclosure");
        }
    });
    string_action(app, "dev-research-events", |value| {
        if let Ok(count) = value.trim().parse::<u64>() {
            research::dev_events(count);
        }
    });
}
