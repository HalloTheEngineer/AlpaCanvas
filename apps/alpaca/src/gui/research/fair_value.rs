//! Deterministic fair-value card for a research report.

use super::helpers::{card, section_heading, text_label};
use alpa_research::{FairValue, FairValueModel, MacroSnapshot};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label};

pub(crate) struct FairValueView {
    pub root: GtkBox,
    headline: Label,
    detail: Label,
    models: Label,
    macro_line: Label,
    scenarios: Label,
    warnings: Label,
    unavailable: Label,
}

impl FairValueView {
    pub fn new() -> Self {
        let root = card("research-fair-value");
        root.append(&section_heading("Fair value · deterministic"));
        let intro = text_label("ui-detail");
        intro.set_text(
            "Absolute value from SEC annual facts, free FRED macro, and peer multiples. The language model never supplies these numbers.",
        );
        intro.set_max_width_chars(110);
        root.append(&intro);

        let headline = text_label("research-fair-value-headline");
        root.append(&headline);

        let detail = text_label("ui-detail");
        detail.set_max_width_chars(110);
        root.append(&detail);

        let models = text_label("ui-detail");
        models.set_max_width_chars(110);
        root.append(&models);

        let macro_line = text_label("ui-muted");
        macro_line.set_max_width_chars(110);
        root.append(&macro_line);

        let scenarios = text_label("ui-muted");
        scenarios.set_max_width_chars(110);
        root.append(&scenarios);

        let warnings = text_label("ui-notice-warning");
        warnings.set_max_width_chars(110);
        warnings.set_visible(false);
        root.append(&warnings);

        let unavailable = text_label("ui-muted");
        unavailable.set_max_width_chars(100);
        unavailable.set_visible(false);
        root.append(&unavailable);

        let view = Self {
            root,
            headline,
            detail,
            models,
            macro_line,
            scenarios,
            warnings,
            unavailable,
        };
        view.set_model(None, None);
        view
    }

    pub fn set_model(
        &self,
        model: Option<&FairValueModel>,
        macro_snapshot: Option<&MacroSnapshot>,
    ) {
        let Some(model) = model else {
            self.show_unavailable(
                &["No fair value was saved for this run.".to_string()],
                macro_snapshot,
            );
            return;
        };
        match model {
            FairValueModel::Available(value) => self.show_value(value),
            FairValueModel::Unavailable(model) => {
                self.show_unavailable(&model.reasons, macro_snapshot)
            }
        }
    }

    fn show_value(&self, value: &FairValue) {
        self.unavailable.set_visible(false);
        self.headline.set_text(&format!(
            "Base USD {:.2}  ·  range USD {:.2}–{:.2}  ·  current USD {:.2}",
            value.base, value.low, value.high, value.current_price
        ));
        self.detail.set_text(&format!(
            "Gap to base fair value {:+.1}%  ·  confidence {:.0}%  ·  WACC {:.1}%  ·  cost of equity {:.1}%  ·  terminal growth {:.1}%",
            (value.base / value.current_price - 1.0) * 100.0,
            value.confidence * 100.0,
            value.wacc.unwrap_or(0.0) * 100.0,
            value.cost_of_equity.unwrap_or(0.0) * 100.0,
            value.terminal_growth.unwrap_or(0.0) * 100.0,
        ));
        self.models.set_text(
            &value
                .models
                .iter()
                .map(|model| {
                    format!(
                        "{} USD {:.2} ({:.0}%)",
                        model.name,
                        model.value,
                        model.weight * 100.0
                    )
                })
                .collect::<Vec<_>>()
                .join("  ·  "),
        );
        self.macro_line.set_text(&macro_text(&value.macro_snapshot));
        self.scenarios.set_text(
            &value
                .scenarios
                .iter()
                .map(|scenario| {
                    let assumptions = scenario
                        .assumptions
                        .as_deref()
                        .unwrap_or("archived scenario");
                    format!(
                        "{} · USD {:.2} ({:+.1}%) · {assumptions}",
                        scenario.name,
                        scenario.value,
                        scenario.return_pct * 100.0
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
        self.warnings.set_visible(!value.warnings.is_empty());
        self.warnings.set_text(&value.warnings.join("\n"));
    }

    fn show_unavailable(&self, reasons: &[String], macro_snapshot: Option<&MacroSnapshot>) {
        self.headline.set_text("Fair value unavailable");
        self.detail.set_text("");
        self.models.set_text("");
        self.macro_line
            .set_text(&macro_snapshot.map(macro_text).unwrap_or_default());
        self.scenarios.set_text("");
        self.warnings.set_visible(false);
        self.unavailable.set_visible(true);
        self.unavailable.set_text(
            &reasons
                .iter()
                .map(|reason| format!("• {reason}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "headline": self.headline.text().to_string(),
            "detail": self.detail.text().to_string(),
            "macro": self.macro_line.text().to_string(),
            "unavailable_visible": self.unavailable.is_visible(),
        })
    }
}

fn macro_text(macro_snapshot: &MacroSnapshot) -> String {
    // A missing input reads as missing. Printing it as 0.00% would look like a
    // real observation of a zero rate.
    let percent = |value: Option<f64>| match value {
        Some(value) => format!("{:.2}%", value * 100.0),
        None => "n/a".to_string(),
    };
    let mut text = format!(
        "Macro: {}  ·  10Y {}  ·  ERP {:.2}%  ·  breakeven {}  ·  credit {}  ·  CPI {}",
        macro_snapshot.regime.label(),
        percent(macro_snapshot.risk_free),
        macro_snapshot.equity_risk_premium * 100.0,
        percent(macro_snapshot.breakeven_inflation),
        percent(macro_snapshot.credit_spread),
        percent(macro_snapshot.cpi_yoy),
    );
    if let Some(date) = macro_snapshot.inputs_through {
        text.push_str(&format!("  ·  inputs through {date}"));
    }
    text
}
