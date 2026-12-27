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

/// Inject a deterministic fair value so the card and chart band can be
/// exercised offline.
pub(crate) fn dev_fair_value() -> bool {
    with_panel(|panel| {
        let Some(report) = panel.state.borrow().report.clone() else {
            return;
        };
        let price = report
            .price_model
            .as_ref()
            .and_then(|model| model.target())
            .map(|target| target.current_price)
            .filter(|price| price.is_finite() && *price > 0.0)
            .unwrap_or(100.0);
        let model = fixture_fair_value(price);
        let mut report = report;
        if let alpa_research::FairValueModel::Available(value) = &model {
            report.expected_return = Some(value.expected_return);
            report.rating =
                alpa_research::Rating::from_expected_return(Some(value.expected_return));
            report.rating_source = alpa_research::RatingSource::ExpectedReturn;
            report.macro_snapshot = Some(value.macro_snapshot.clone());
        }
        report.fair_value = Some(model);
        panel.state.borrow_mut().report = Some(report.clone());
        panel.report.set_fair_value(&report);
    })
}

/// Inject a red-team review so the debate card can be exercised offline.
pub(crate) fn dev_debate() -> bool {
    with_panel(|panel| {
        let Some(report) = panel.state.borrow().report.clone() else {
            return;
        };
        let mut report = report;
        report.debate = Some(alpa_research::DebateReview {
            verdict: alpa_research::DebateVerdict::Mixed,
            bull_points: vec![
                "Analyst coverage is constructive and earnings have beaten estimates.".to_string(),
            ],
            bear_points: vec![
                "The valuation multiple leaves limited room if growth slows.".to_string(),
            ],
            unsupported_claims: Vec::new(),
            missing_evidence: vec!["Segment-level demand and forward guidance".to_string()],
            weakest_assumption: Some("Operating margins recover".to_string()),
            invalidation: Some(
                "The next filing shows a further decline in operating margins".to_string(),
            ),
            confidence: 0.72,
        });
        panel.state.borrow_mut().report = Some(report.clone());
        panel.report.set_debate(&report);
    })
}

fn fixture_fair_value(price: f64) -> alpa_research::FairValueModel {
    use alpa_research::{
        FairValue, FairValueInput, FairValueModel, MacroRegime, MacroSnapshot, ValuationModel,
        ValuationScenario, FAIR_VALUE_VERSION,
    };
    let base = price * 1.18;
    let low = price * 0.92;
    let high = price * 1.46;
    FairValueModel::Available(Box::new(FairValue {
        version: FAIR_VALUE_VERSION.to_string(),
        as_of: chrono::Utc::now(),
        current_price: price,
        low,
        base,
        high,
        expected_return: base / price - 1.0 + 0.008,
        margin_of_safety: base / price - 1.0,
        dividend_yield: 0.008,
        confidence: 0.68,
        wacc: Some(0.083),
        cost_of_equity: Some(0.094),
        terminal_growth: Some(0.025),
        models: vec![
            ValuationModel {
                name: "Discounted cash flow".to_string(),
                value: base * 1.04,
                weight: 0.45,
            },
            ValuationModel {
                name: "Residual income".to_string(),
                value: base * 0.97,
                weight: 0.30,
            },
            ValuationModel {
                name: "Peer multiples".to_string(),
                value: base * 0.95,
                weight: 0.25,
            },
        ],
        scenarios: vec![
            ValuationScenario {
                name: "Bear".to_string(),
                probability: None,
                assumptions: Some("lower growth and margins".to_string()),
                value: low,
                return_pct: low / price - 1.0,
            },
            ValuationScenario {
                name: "Base".to_string(),
                probability: None,
                assumptions: Some("base assumptions".to_string()),
                value: base,
                return_pct: base / price - 1.0,
            },
            ValuationScenario {
                name: "Bull".to_string(),
                probability: None,
                assumptions: Some("higher growth and margins".to_string()),
                value: high,
                return_pct: high / price - 1.0,
            },
        ],
        largest_dcf_sensitivity: None,
        inputs: vec![
            FairValueInput {
                label: "Revenue".to_string(),
                value: "391035000000 USD".to_string(),
            },
            FairValueInput {
                label: "Net income".to_string(),
                value: "93736000000 USD".to_string(),
            },
            FairValueInput {
                label: "Beta".to_string(),
                value: "1.10 x".to_string(),
            },
        ],
        assumptions: vec![
            "Five-year explicit forecast with growth fading to terminal growth.".to_string(),
        ],
        warnings: vec![
            "Fair value ignores buybacks, option dilution, and debt refinancing.".to_string(),
        ],
        macro_snapshot: MacroSnapshot {
            as_of: Some(chrono::Utc::now()),
            risk_free: Some(0.042),
            equity_risk_premium: 0.052,
            breakeven_inflation: Some(0.023),
            credit_spread: Some(0.011),
            cpi_yoy: Some(0.029),
            gdp_growth: Some(0.024),
            unemployment: Some(0.041),
            vix: Some(16.4),
            regime: MacroRegime::Neutral,
            inputs_through: Some(chrono::NaiveDate::from_ymd_opt(2026, 12, 24).expect("date")),
            warnings: Vec::new(),
        },
    }))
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
        status["fair_value"] = self.report.fair_value_status_json();
        status["decision_brief"] = self.report.decision_status_json();
        status["rating_source"] =
            serde_json::json!(report.map(|report| report.rating_source.label()));
        status["debate"] =
            serde_json::json!(report
                .and_then(|report| report.debate.as_ref().map(|review| review.verdict.label())));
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

/// Inject a deterministic earnings calendar so the decision brief can be
/// exercised offline.
pub(crate) fn dev_earnings() -> bool {
    with_panel(|panel| {
        let Some(report) = panel.state.borrow().report.clone() else {
            return;
        };
        let mut report = report;
        report.earnings = Some(fixture_earnings(report.created_at));
        report.decision = None;
        panel.state.borrow_mut().report = Some(report.clone());
        panel.report.refresh_decision(&report);
    })
}

fn fixture_earnings(as_of: chrono::DateTime<chrono::Utc>) -> alpa_research::EarningsReport {
    use alpa_research::{EarningsQuarter, EarningsReport, EpsBasis};
    let quarter = |year: i32,
                   quarter: i32,
                   release: &str,
                   upcoming: bool,
                   actual: Option<f64>,
                   estimate: Option<f64>,
                   actual_revenue: f64,
                   estimated_revenue: f64| {
        EarningsQuarter {
            fiscal_year: year,
            fiscal_quarter: quarter,
            release_date: chrono::NaiveDate::parse_from_str(release, "%Y-%m-%d")
                .expect("fixture date"),
            release_at: None,
            actual_eps: actual,
            estimated_eps: estimate,
            actual_revenue: (!upcoming).then_some(actual_revenue),
            estimated_revenue: Some(estimated_revenue),
            estimate_date: chrono::NaiveDate::parse_from_str(release, "%Y-%m-%d").ok(),
            upcoming,
            surprise_eps: actual
                .zip(estimate)
                .filter(|(_, estimate)| estimate.abs() > f64::EPSILON)
                .map(|(actual, estimate)| (actual - estimate) / estimate.abs()),
            surprise_revenue: None,
            // The guest calendar does not label its estimate basis, so the
            // fixture keeps it unconfirmed like live data.
            eps_basis: EpsBasis::Unconfirmed,
        }
    };
    EarningsReport {
        source: "Webull guest earnings calendar (fixture)".to_string(),
        as_of,
        fetched_at: Some(as_of),
        symbol: "AAOI".to_string(),
        next: Some(quarter(
            2026,
            4,
            "2027-02-24",
            true,
            None,
            Some(0.39),
            0.0,
            399_880_670.0,
        )),
        recent: vec![
            quarter(
                2026,
                3,
                "2026-11-05",
                false,
                Some(0.07),
                Some(0.01),
                269_875_000.0,
                266_461_750.0,
            ),
            quarter(
                2026,
                2,
                "2026-08-06",
                false,
                Some(-0.28),
                Some(-0.03),
                245_300_000.0,
                238_900_000.0,
            ),
        ],
        warnings: vec!["Webull does not state whether estimates are GAAP or adjusted".to_string()],
        checks: vec![alpa_research::EarningsCheck {
            quarter: "FY2026 Q3".to_string(),
            release_date: chrono::NaiveDate::parse_from_str("2026-11-05", "%Y-%m-%d")
                .expect("fixture date"),
            actual_eps: Some(0.07),
            sources: vec![
                alpa_research::SourceCheck {
                    source: "Webull".to_string(),
                    actual_eps: Some(0.07),
                    actual_revenue: Some(269_875_000.0),
                    basis: alpa_research::ReportBasis::Unstated,
                    reference: None,
                },
                alpa_research::SourceCheck {
                    source: "Finnhub".to_string(),
                    actual_eps: Some(0.07),
                    actual_revenue: Some(269_875_000.0),
                    basis: alpa_research::ReportBasis::Unstated,
                    reference: Some("2026-11-05".to_string()),
                },
                alpa_research::SourceCheck {
                    source: "SEC 10-Q".to_string(),
                    actual_eps: Some(0.069),
                    actual_revenue: Some(269_875_000.0),
                    basis: alpa_research::ReportBasis::GaapDiluted,
                    reference: Some("2026-11-06".to_string()),
                },
            ],
            verdict: alpa_research::CheckVerdict::Agrees,
            notes: vec![
                "the reference states GAAP diluted EPS; agreement covers the reported figure only and the estimate basis stays unconfirmed"
                    .to_string(),
            ],
            // Fixture citation: the period and filing date, without a link.
            period_end: Some(
                chrono::NaiveDate::parse_from_str("2026-09-30", "%Y-%m-%d")
                    .expect("fixture date"),
            ),
            filed: Some(
                chrono::NaiveDate::parse_from_str("2026-11-06", "%Y-%m-%d")
                    .expect("fixture date"),
            ),
            filing: None,
        }],
    }
}
