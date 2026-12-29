//! Developer actions for the indicator set.

use super::{simple_action, string_action, with_handles};
use crate::gui::persist::persist;
use crate::gui::{indicator_editor, indicators_ui, theme};
use alpa_indicators::{IndicatorConfig, IndicatorKind};
use std::rc::Rc;
pub(super) fn register(app: &gtk4::Application) {
    simple_action(app, "dev-open-indicators", || {
        with_handles(|handles| {
            indicators_ui::open(&handles.window, &handles.state, &handles.options)
        });
    });
    string_action(app, "dev-edit-indicator", |value| {
        with_handles(|handles| {
            let wanted = value.trim();
            let index = handles
                .state
                .borrow()
                .settings
                .indicators
                .iter()
                .position(|config| config.id == wanted)
                .or_else(|| {
                    handles
                        .state
                        .borrow()
                        .settings
                        .indicators
                        .iter()
                        .position(|config| config.params.kind().id() == wanted)
                });
            match index {
                Some(index) => indicator_editor::edit_indicator(
                    &handles.window,
                    &handles.state,
                    &handles.options,
                    Some(index),
                    Rc::new(|| {}),
                ),
                None => tracing::warn!(%value, "unknown indicator id"),
            }
        });
    });
    string_action(app, "dev-add-indicator", |value| {
        let (id, period) = value
            .trim()
            .split_once(':')
            .map_or((value.trim(), None), |(id, period)| {
                (id, period.parse::<usize>().ok())
            });
        let Some(kind) = IndicatorKind::from_id(id) else {
            tracing::warn!(%value, "unknown indicator kind");
            return;
        };
        let mut params = kind.default_config().params;
        if let Some(period) = period {
            let Some(updated) = params.with_period(period) else {
                tracing::warn!(%value, "indicator family does not accept a period");
                return;
            };
            params = updated;
        }
        with_handles(|handles| {
            if kind.pane() == alpa_indicators::Pane::Separate {
                let used = handles
                    .state
                    .borrow()
                    .settings
                    .indicators
                    .iter()
                    .filter(|config| {
                        config.visible && config.pane() == alpa_indicators::Pane::Separate
                    })
                    .count();
                if used >= alpa_indicators::MAX_PANE_INDICATORS {
                    tracing::warn!("separate pane limit reached");
                    return;
                }
            }
            let mut config = IndicatorConfig {
                id: String::new(),
                params,
                ..kind.default_config()
            };
            config.color = None;
            let mut used = std::collections::BTreeSet::new();
            for existing in &handles.state.borrow().settings.indicators {
                used.insert(existing.id.clone());
            }
            config.ensure_id(&mut used);
            handles.state.borrow_mut().settings.indicators.push(config);
            persist(&handles.options, &handles.state);
            theme::queue_redraw();
        });
    });
    simple_action(app, "dev-clear-indicators", || {
        with_handles(|handles| {
            handles.state.borrow_mut().settings.indicators.clear();
            persist(&handles.options, &handles.state);
            theme::queue_redraw();
        });
    });
}
