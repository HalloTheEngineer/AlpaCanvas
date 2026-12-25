use super::super::helpers::normalize_symbol;
use super::ResearchPanel;
use crate::gui::research::state::Step;
use alpa_research::ResearchEvent;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

thread_local! {
    static DEV_PANEL: RefCell<Option<Weak<ResearchPanel>>> = const { RefCell::new(None) };
}

pub(super) fn register(panel: &Rc<ResearchPanel>) {
    DEV_PANEL.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(panel)));
}

pub(crate) fn dev_start(symbol: &str) -> bool {
    DEV_PANEL.with(|slot| {
        if let Some(panel) = slot.borrow().as_ref().and_then(Weak::upgrade) {
            panel.dev_start(symbol);
            true
        } else {
            false
        }
    })
}

pub(crate) fn dev_config(key: &str, value: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| panel.dev_config(key, value))
    })
}

pub(crate) fn dev_load(symbol: &str) -> bool {
    with_panel(|panel| panel.dev_load(symbol))
}

pub(crate) fn dev_open(symbol: &str) -> bool {
    with_panel(|panel| panel.dev_open(symbol))
}

pub(crate) fn dev_step(step: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| panel.dev_step(step))
    })
}

pub(crate) fn dev_scroll(direction: &str) -> bool {
    with_panel(|panel| panel.dev_scroll(direction))
}

pub(crate) fn dev_tab(name: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| {
                panel.report.set_tab(name.trim());
                true
            })
    })
}

pub(crate) fn dev_forecast_history() -> bool {
    DEV_PANEL.with(|slot| {
        let Some(panel) = slot.borrow().as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let state = panel.state.borrow();
        let Some(report) = state.report.as_ref() else {
            return false;
        };
        let Some(run_id) = state.selected_run.clone() else {
            return false;
        };
        let Some(alpa_research::PriceModel::Available(target)) = report.price_model.as_ref() else {
            return false;
        };
        let end = target.as_of.unwrap_or(report.created_at);
        let current = target.current_price;
        let count = 730;
        let mut points = (0..count)
            .map(|index| {
                let phase = index as f64 / 18.0;
                let trend = 0.82 + 0.18 * index as f64 / (count - 1) as f64;
                let close = current * (trend + 0.06 * phase.sin() + 0.03 * (phase * 2.3).cos());
                super::super::HistoryPoint {
                    at: end - chrono::Duration::days((count - 1 - index) as i64),
                    close,
                }
            })
            .collect::<Vec<_>>();
        if let Some(last) = points.last_mut() {
            last.close = current;
        }
        panel.report.set_forecast_history(&run_id, points);
        true
    })
}

pub(crate) fn dev_citation(id: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| {
                panel.report.show_citation(id.trim());
                !id.trim().is_empty()
            })
    })
}

pub(crate) fn dev_citation_focus(id: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| {
                panel.citation_focus(id);
                true
            })
    })
}

pub(crate) fn dev_overlay(kind: &str) -> bool {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .is_some_and(|panel| panel.dev_overlay(kind.trim()))
    })
}

pub(crate) fn dev_events(count: u64) -> bool {
    with_panel(|panel| panel.dev_events(count))
}

pub(crate) fn dev_status() -> serde_json::Value {
    DEV_PANEL.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|panel| panel.status())
            .unwrap_or_else(|| serde_json::json!({"open": false}))
    })
}

fn with_panel(action: impl FnOnce(&ResearchPanel)) -> bool {
    DEV_PANEL.with(|slot| {
        if let Some(panel) = slot.borrow().as_ref().and_then(Weak::upgrade) {
            action(&panel);
            true
        } else {
            false
        }
    })
}

impl ResearchPanel {
    fn dev_load(&self, symbol: &str) {
        let Some(symbol) = normalize_symbol(symbol) else {
            return;
        };
        self.state.borrow_mut().symbol = symbol.clone();
        self.config.symbol.set_text(&symbol);
        self.run_history.symbol.set_text(&symbol);
        self.go_choose();
    }

    fn dev_open(&self, symbol: &str) {
        let Some(symbol) = normalize_symbol(symbol) else {
            return;
        };
        self.state.borrow_mut().symbol = symbol.clone();
        self.config.symbol.set_text(&symbol);
        self.run_history.symbol.set_text(&symbol);
        let mut opened = None;
        if let Ok(store) = alpa_research::RunStore::discover() {
            if let Ok(runs) = store.list_runs(&symbol) {
                let first = runs.first().map(|run| run.run_id.clone());
                if first.is_some() {
                    self.state.borrow_mut().runs = runs;
                }
                opened = first;
            }
        }
        self.go_choose();
        if let Some(run_id) = opened {
            self.state.borrow_mut().selected_run = Some(run_id.clone());
            self.load_run(run_id);
        }
    }

    fn dev_start(self: &Rc<Self>, symbol: &str) {
        let Some(symbol) = normalize_symbol(symbol) else {
            return;
        };
        self.state.borrow_mut().symbol = symbol.clone();
        self.config.symbol.set_text(&symbol);
        self.run_history.symbol.set_text(&symbol);
        self.start_run();
    }

    fn dev_step(&self, step: &str) -> bool {
        match step {
            "symbol" => {
                self.go_symbol();
                true
            }
            "choose" | "run" => {
                self.go_choose();
                true
            }
            "execution" => {
                self.state.borrow_mut().step = Step::Execution;
                self.apply_step();
                true
            }
            "result" => {
                if self.state.borrow().report.is_none() {
                    return false;
                }
                self.state.borrow_mut().step = Step::Result;
                self.apply_step();
                true
            }
            _ => false,
        }
    }

    fn dev_scroll(&self, direction: &str) {
        self.history.dev_scroll(direction);
    }

    fn dev_overlay(&self, kind: &str) -> bool {
        match kind {
            "logs" => self.history.open_raw_overlay(),
            "details" => self.report.open_details_overlay(),
            "output" => self.report.open_output_overlay(),
            "actions" => self.report.open_actions_overlay(),
            "actions-sample" => self.report.open_sample_actions_overlay(),
            _ => false,
        }
    }

    fn dev_config(&self, key: &str, value: &str) -> bool {
        match key {
            "max-minutes" => {
                let Ok(minutes) = value.parse::<i32>() else {
                    return false;
                };
                self.config
                    .max_minutes
                    .set_value(f64::from(minutes.clamp(1, 30)));
                true
            }
            "horizon-days" => {
                let Ok(days) = value.parse::<i32>() else {
                    return false;
                };
                self.config.horizon.set_value(f64::from(days.clamp(5, 252)));
                true
            }
            "web-search" => {
                let active = match value {
                    "true" | "on" => true,
                    "false" | "off" => false,
                    _ => return false,
                };
                self.config.set_web_search(active);
                true
            }
            "history-search" => {
                self.run_history.set_search(value);
                true
            }
            "history-rating" => {
                let Ok(index) = value.parse::<u32>() else {
                    return false;
                };
                self.run_history.set_rating_filter(index);
                true
            }
            "evidence-kind" => {
                let Ok(index) = value.parse::<u32>() else {
                    return false;
                };
                self.report.set_evidence_kind(index);
                true
            }
            _ => false,
        }
    }

    fn status(&self) -> serde_json::Value {
        let state = self.state.borrow();
        let report = state.report.as_ref();
        let mut status = serde_json::json!({
            "open": true,
            "step": state.step.label(),
            "symbol": state.symbol,
            "new_run_symbol": self.config.symbol.text().to_string(),
            "report_model": report.map(|report| report.model.clone()),
            "ai": self.config.engine_status_json(),
            "config": self.config.status_json(),
            "max_minutes": self.config.max_minutes.value_as_int(),
            "busy": state.busy,
            "active_run": state.active_run,
            "selected_run": state.selected_run,
            "status": state.status,
            "report_status": report.map(|report| report.status.label()),
            "score": report.and_then(|report| report.score),
            "rating": report.map(|report| report.rating.label()),
            "runs": state.runs.len(),
            "recent_runs": self.symbol_step.recent_count(),
            "picks": self
                .symbol_step
                .picks()
                .into_iter()
                .map(|(symbol, runs)| serde_json::json!({"symbol": symbol, "runs": runs}))
                .collect::<Vec<_>>(),
            "visible_runs": self.run_history.visible_count(),
            "history_filter": self.run_history.status_json(),
            "events": state.events.len(),
            "evidence_items": report.map(|report| report.evidence.len()),
            "factor_count": report.map(|report| report.factors.len()),
            "evidence_explorer": self.report.status_json(),
            "price_model": self.report.price_status_json(),
            "forecast": self.report.forecast_status_json(),
            "result_tab": self.report.tab(),
            "report_gauge": self.report.gauge_json(),
            "report_disclosures": self.report.disclosures_json(),
            "report_actions": self.report.actions_status_json(),
            "overlay": crate::gui::components::last_overlay(),
            "scoring_version": state.context.as_ref().map(|context| context.scoring_version.clone()),
            "follow_active": state.follow_active,
            "synthetic_events": state.synthetic_events,
            "notices": state.notices.clone(),
            "layout": {
                "width": self.root.width(),
                "clamp_width": self.clamp.width(),
                "clamp_max": self.clamp.max_width(),
                "narrow": self.narrow.get(),
            },
            "history": self.history.status(),
        });
        // Added separately: the json! literal is already at the macro's
        // recursion limit.
        let focus = self
            .root
            .root()
            .and_downcast::<gtk4::Window>()
            .and_then(|window| gtk4::prelude::GtkWindowExt::focus(&window))
            .map(|widget| widget.type_().name().to_string());
        if let Some(object) = status.as_object_mut() {
            object.insert("focus_widget".into(), serde_json::json!(focus));
            object.insert("report_citations".into(), self.report.citations_json());
            object.insert(
                "citation_popover".into(),
                serde_json::json!(self.report.last_citation()),
            );
        }
        status
    }

    fn dev_events(&self, count: u64) {
        let run_id = self
            .state
            .borrow()
            .selected_run
            .clone()
            .unwrap_or_else(|| "dev".to_string());
        for index in 0..count {
            let event = ResearchEvent {
                run_id: run_id.clone(),
                sequence: index + 1,
                timestamp: chrono::Utc::now(),
                kind: "dev_event".to_string(),
                message: format!(
                    "Synthetic scroll event {} (developer action only)",
                    index + 1
                ),
                data: serde_json::Value::Null,
            };
            self.state.borrow_mut().events.push(event.clone());
            self.state.borrow_mut().synthetic_events += 1;
            self.history.push_event(&event);
        }
        self.render_activity_summary();
    }
}
