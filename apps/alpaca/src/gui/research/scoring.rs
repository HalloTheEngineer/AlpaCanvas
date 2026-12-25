use super::helpers::{card, clear, humanize, section_heading, text_label};
use alpa_research::{FactorScore, PillarScore, ResearchReport, ScoringPolicy};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation};

pub(crate) struct ScoringView {
    pub root: GtkBox,
    formula: Label,
    factors: GtkBox,
}

impl ScoringView {
    pub fn new() -> Self {
        let root = card("research-scoring");
        root.append(&section_heading("Research score breakdown"));
        let formula = text_label("ui-detail");
        formula.set_max_width_chars(100);
        root.append(&formula);
        let factors = GtkBox::new(Orientation::Vertical, 8);
        root.append(&factors);
        Self {
            root,
            formula,
            factors,
        }
    }

    pub fn clear(&self) {
        self.formula.set_text("");
        clear(&self.factors);
    }

    pub fn set_report(&self, report: &ResearchReport, scoring_version: Option<&str>) {
        let policy = ScoringPolicy::default();
        self.formula.set_text(&format!(
            "Policy: {} · minimum coverage: {:.0}% · horizon: {} trading days\nz_comp = Σ(weight × confidence × z) ÷ Σ(weight × confidence); score = 100 × tanh(0.65 × z_comp), rounded and clamped to −100…+100.\nMissing pillars reduce coverage; coverage below {:.0}% produces Insufficient Data. Confidence is coverage × average pillar confidence, not predictive certainty.",
            scoring_version.unwrap_or("not recorded"),
            policy.min_coverage * 100.0,
            report.horizon_trading_days(),
            policy.min_coverage * 100.0,
        ));
        clear(&self.factors);
        if !report.pillars.is_empty() {
            for pillar in &report.pillars {
                self.factors.append(&pillar_card(pillar));
            }
            let total = text_label("ui-detail");
            total.set_text(&format!(
                "Composite z: {} · confidence {:.0}% · coverage {:.0}%",
                report
                    .composite_z
                    .map(|z| format!("{z:+.2}"))
                    .unwrap_or_else(|| "—".to_string()),
                report.confidence * 100.0,
                report.coverage * 100.0,
            ));
            self.factors.append(&total);
            return;
        }
        if report.factors.is_empty() {
            let missing = text_label("ui-muted");
            missing.set_text("No structured factor scores were supplied for this run.");
            self.factors.append(&missing);
            return;
        }
        let total_effective = effective_weight(&report.factors);
        for factor in &report.factors {
            self.factors.append(&factor_card(
                factor,
                total_effective,
                report.score.is_some(),
            ));
        }
    }
}

fn pillar_card(pillar: &PillarScore) -> GtkBox {
    let card = card("research-factor");
    let heading = GtkBox::new(Orientation::Horizontal, 8);
    let name = text_label("ui-item-title");
    name.set_text(&pillar.label);
    name.set_hexpand(true);
    heading.append(&name);
    let value = text_label("ui-value-strong");
    value.set_text(
        &pillar
            .z
            .map(|z| format!("{z:+.2}"))
            .unwrap_or_else(|| "Missing".to_string()),
    );
    heading.append(&value);
    card.append(&heading);

    let mut details = format!(
        "Weight: {:.1}% · Confidence: {:.0}% · Contribution: {:+.3} z\n",
        pillar.weight * 100.0,
        pillar.confidence * 100.0,
        pillar.contribution,
    );
    if pillar.z.is_none() {
        details.push_str("No usable data for this pillar; it reduces coverage.\n");
    }
    details.push_str(&pillar.summary);
    if !pillar.evidence_ids.is_empty() {
        details.push_str("\nEvidence IDs: ");
        details.push_str(&pillar.evidence_ids.join(", "));
    }
    let details_label = text_label("ui-detail");
    details_label.set_text(&details);
    details_label.set_max_width_chars(96);
    card.append(&details_label);
    card
}

fn factor_card(factor: &FactorScore, total_effective: f64, scored: bool) -> GtkBox {
    let card = card("research-factor");
    let heading = GtkBox::new(Orientation::Horizontal, 8);
    let name = text_label("ui-item-title");
    name.set_text(&humanize(&factor.name));
    name.set_hexpand(true);
    heading.append(&name);
    let value = text_label("ui-value-strong");
    value.set_text(
        &factor
            .value
            .map(|value| format!("{value:+.1}"))
            .unwrap_or_else(|| "Not supplied".to_string()),
    );
    heading.append(&value);
    card.append(&heading);

    let confidence = factor.confidence.clamp(0.0, 1.0);
    let effective = factor.weight * confidence;
    let contribution = contribution(factor, total_effective);
    let mut details = format!(
        "Weight: {:.1}% · Confidence: {:.1}% · Effective weight: {:.4}\n",
        factor.weight * 100.0,
        factor.confidence * 100.0,
        effective,
    );
    if let Some(contribution) = contribution {
        details.push_str(&format!(
            "Contribution: {contribution:+.2} points before final rounding\n"
        ));
    } else {
        details.push_str("Contribution: not available · missing data reduces coverage\n");
    }
    if !scored {
        details.push_str(
            "Final score withheld by the coverage policy; contributions are arithmetic only.\n",
        );
    }
    details.push_str(&factor.summary);
    details.push_str("\nEvidence IDs: ");
    details.push_str(&if factor.evidence_ids.is_empty() {
        "none supplied".to_string()
    } else {
        factor.evidence_ids.join(", ")
    });
    let details_label = text_label("ui-detail");
    details_label.set_text(&details);
    details_label.set_max_width_chars(96);
    card.append(&details_label);
    card
}

fn effective_weight(factors: &[FactorScore]) -> f64 {
    factors
        .iter()
        .filter(|factor| {
            factor.value.is_some_and(|value| value.is_finite())
                && factor.confidence.is_finite()
                && factor.confidence > 0.0
                && factor.weight.is_finite()
                && factor.weight > 0.0
        })
        .map(|factor| factor.weight * factor.confidence.clamp(0.0, 1.0))
        .sum()
}

fn contribution(factor: &FactorScore, total_effective: f64) -> Option<f64> {
    if total_effective <= 0.0 || !total_effective.is_finite() {
        return None;
    }
    let value = factor.value.filter(|value| value.is_finite())?;
    let confidence = factor.confidence.clamp(0.0, 1.0);
    if !factor.confidence.is_finite()
        || confidence <= 0.0
        || !factor.weight.is_finite()
        || factor.weight <= 0.0
    {
        return None;
    }
    Some(value.clamp(-100.0, 100.0) * factor.weight * confidence / total_effective)
}

#[cfg(test)]
mod tests {
    use super::{contribution, effective_weight};
    use alpa_research::FactorScore;

    fn factor(value: Option<f64>, confidence: f64) -> FactorScore {
        FactorScore {
            name: "example".to_string(),
            value,
            weight: 0.5,
            confidence,
            summary: String::new(),
            evidence_ids: Vec::new(),
        }
    }

    #[test]
    fn contributions_use_the_recorded_confidence_weighted_formula() {
        let factors = vec![factor(Some(40.0), 1.0), factor(Some(-20.0), 0.5)];
        let total = effective_weight(&factors);
        assert!((total - 0.75).abs() < f64::EPSILON);
        assert!((contribution(&factors[0], total).unwrap() - 80.0 / 3.0).abs() < 1e-9);
        assert!((contribution(&factors[1], total).unwrap() + 20.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn missing_or_zero_confidence_factors_have_no_contribution() {
        let factors = vec![factor(None, 1.0), factor(Some(50.0), 0.0)];
        assert_eq!(effective_weight(&factors), 0.0);
        assert_eq!(contribution(&factors[0], 1.0), None);
        assert_eq!(contribution(&factors[1], 1.0), None);
    }
}
