//! Price-model card for a completed research run.

use super::helpers::{card, section_heading, text_label};
use crate::gui::components;
use alpa_research::PriceModel;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation};

pub(crate) struct PriceModelView {
    pub root: GtkBox,
    metrics: GtkBox,
    range_bar: components::PriceRangeBar,
    target: Label,
    upside: Label,
    range: Label,
    horizon: Label,
    method: Label,
    inputs: Label,
    assumptions: Label,
    warnings: Label,
    unavailable: Label,
}

impl PriceModelView {
    pub fn new() -> Self {
        let root = card("research-price-model");
        root.append(&section_heading("Price model · mechanical scenario"));
        let detail = text_label("ui-detail");
        detail.set_text(
            "Grinold–Kahn scenario from the local composite z-score, volatility, and horizon. The model never asks the language model for a price.",
        );
        detail.set_max_width_chars(100);
        root.append(&detail);

        let metrics = GtkBox::new(Orientation::Horizontal, 18);
        metrics.set_hexpand(true);
        let target_box = GtkBox::new(Orientation::Vertical, 0);
        target_box.set_hexpand(true);
        let target_caption = text_label("ui-metric-label");
        target_caption.set_text("MIDPOINT");
        target_box.append(&target_caption);
        let target = text_label("research-price-target");
        target_box.append(&target);
        metrics.append(&target_box);

        let upside_box = GtkBox::new(Orientation::Vertical, 0);
        let upside_caption = text_label("ui-metric-label");
        upside_caption.set_text("SCENARIO MOVE");
        upside_box.append(&upside_caption);
        let upside = text_label("research-price-upside");
        upside_box.append(&upside);
        metrics.append(&upside_box);

        let range_box = GtkBox::new(Orientation::Vertical, 0);
        range_box.set_hexpand(true);
        let range_caption = text_label("ui-metric-label");
        range_caption.set_text("RANGE");
        range_box.append(&range_caption);
        let range = text_label("ui-detail");
        range_box.append(&range);
        metrics.append(&range_box);

        let horizon_box = GtkBox::new(Orientation::Vertical, 0);
        let horizon_caption = text_label("ui-metric-label");
        horizon_caption.set_text("HORIZON");
        horizon_box.append(&horizon_caption);
        let horizon = text_label("ui-detail");
        horizon_box.append(&horizon);
        metrics.append(&horizon_box);
        root.append(&metrics);

        let range_bar = components::PriceRangeBar::new();
        range_bar.root.set_visible(false);
        root.append(&range_bar.root);

        let method = text_label("ui-detail");
        method.set_max_width_chars(110);
        root.append(&method);

        let inputs = text_label("ui-muted");
        inputs.set_max_width_chars(110);
        root.append(&inputs);

        let assumptions = text_label("ui-muted");
        assumptions.set_max_width_chars(110);
        root.append(&assumptions);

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
            metrics,
            range_bar,
            target,
            upside,
            range,
            horizon,
            method,
            inputs,
            assumptions,
            warnings,
            unavailable,
        };
        view.set_model(None);
        view
    }

    pub fn set_model(&self, model: Option<&PriceModel>) {
        let Some(model) = model else {
            self.show_unavailable(&["No price model was saved for this run.".to_string()]);
            return;
        };
        match model {
            PriceModel::Available(target) => {
                let currency = "$";
                self.target
                    .set_text(&format!("{currency}{:.2}", target.target));
                let up = target.expected_return >= 0.0;
                self.upside
                    .set_text(&format!("{:+.1}%", target.expected_return * 100.0));
                self.upside.remove_css_class("research-price-up");
                self.upside.remove_css_class("research-price-down");
                self.upside.add_css_class(if up {
                    "research-price-up"
                } else {
                    "research-price-down"
                });
                self.range.set_text(&format!(
                    "{currency}{:.2} – {currency}{:.2}",
                    target.low, target.high
                ));
                self.horizon.set_text(&format!(
                    "{} trading days",
                    target.horizon_trading_days.unwrap_or(target.horizon_days)
                ));
                self.method.set_text(&target.method);
                self.inputs.set_text(
                    &target
                        .inputs
                        .iter()
                        .map(|input| format!("{}: {}", input.label, input.value))
                        .collect::<Vec<_>>()
                        .join("   ·   "),
                );
                self.assumptions.set_text(
                    &target
                        .assumptions
                        .iter()
                        .map(|line| format!("• {line}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                self.warnings.set_visible(!target.warnings.is_empty());
                self.warnings.set_text(&target.warnings.join("\n"));
                self.unavailable.set_visible(false);
                self.range_bar.set_range(
                    target.current_price,
                    target.low,
                    target.target,
                    target.high,
                );
                self.range_bar.root.set_visible(true);
                self.set_available(true);
            }
            PriceModel::Unavailable(model) => self.show_unavailable(&model.reasons),
        }
    }

    fn show_unavailable(&self, reasons: &[String]) {
        self.set_available(false);
        self.range_bar.clear();
        self.range_bar.root.set_visible(false);
        self.unavailable.set_visible(true);
        self.unavailable.set_text(
            &reasons
                .iter()
                .map(|reason| format!("• {reason}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        self.warnings.set_visible(false);
    }

    fn set_available(&self, available: bool) {
        self.metrics.set_visible(available);
        for widget in [
            &self.target,
            &self.upside,
            &self.range,
            &self.horizon,
            &self.method,
            &self.inputs,
            &self.assumptions,
        ] {
            widget.set_visible(available);
        }
    }

    pub fn status_json(&self) -> serde_json::Value {
        serde_json::json!({
            "target": self.target.text().to_string(),
            "upside": self.upside.text().to_string(),
            "range": self.range.text().to_string(),
            "horizon": self.horizon.text().to_string(),
            "target_visible": self.target.is_visible(),
            "unavailable_visible": self.unavailable.is_visible(),
            "method": self.method.text().to_string(),
            "warnings": self.warnings.text().to_string(),
            "bar": self.range_bar.status_json(),
        })
    }
}
