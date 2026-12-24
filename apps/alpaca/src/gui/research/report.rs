use super::evidence::EvidenceExplorer;
use super::helpers::{
    card, format_duration_ms, format_score, is_fixture_model, mode_label, section_heading,
    set_rating, text_label, watch_rating,
};
use super::price_model::PriceModelView;
use super::scoring::ScoringView;
use crate::gui::components::{self, Tone};
use alpa_research::{Rating, ResearchReport, RunContext};
use chrono::{DateTime, Utc};
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, FlowBox, Label, Orientation, ScrolledWindow};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct ReportView {
    pub root: GtkBox,
    header: GtkBox,
    empty: Label,
    scroll: ScrolledWindow,
    title: Label,
    status: Label,
    mode_badge: Label,
    data_notice: Label,
    status_reason: Label,
    rating: Label,
    score: Label,
    metric_values: Vec<Label>,
    details: Label,
    summary: Label,
    bull: Label,
    bear: Label,
    catalysts: Label,
    risks: Label,
    warnings: Label,
    model_output: Label,
    scoring: ScoringView,
    price: PriceModelView,
    evidence: Rc<EvidenceExplorer>,
    rating_value: Rc<Cell<Option<Rating>>>,
}

impl ReportView {
    pub fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 10);
        root.add_css_class("research-result");
        let empty = components::empty_state(
            "No research run selected\n\nChoose a symbol, open a saved run, or start a new one. New-run settings never alter an already displayed report.",
        );
        empty.set_max_width_chars(80);
        root.append(&empty);

        let header = card("research-result-header");
        let title_row = GtkBox::new(Orientation::Horizontal, 10);
        let title = text_label("ui-title");
        title.set_hexpand(true);
        title.set_selectable(false);
        title_row.append(&title);
        let status = text_label("ui-status");
        status.set_halign(gtk4::Align::End);
        status.set_width_chars(12);
        title_row.append(&status);
        let mode_badge = components::badge("", Tone::Neutral, "research-mode-badge");
        mode_badge.set_halign(gtk4::Align::End);
        mode_badge.set_width_chars(20);
        title_row.append(&mode_badge);
        header.append(&title_row);

        let recommendation = GtkBox::new(Orientation::Horizontal, 18);
        let rating = text_label("research-report-rating");
        rating.set_hexpand(true);
        rating.set_width_chars(18);
        recommendation.append(&rating);
        let score_box = GtkBox::new(Orientation::Vertical, 0);
        let score = text_label("research-report-score");
        score.set_halign(gtk4::Align::End);
        score.set_width_chars(8);
        score_box.append(&score);
        let score_caption = text_label("ui-detail");
        score_caption.set_text("Research score · scale −100…+100");
        score_caption.set_halign(gtk4::Align::End);
        score_caption.set_width_chars(24);
        score_box.append(&score_caption);
        recommendation.append(&score_box);
        header.append(&recommendation);

        let metrics = FlowBox::new();
        metrics.set_selection_mode(gtk4::SelectionMode::None);
        metrics.set_min_children_per_line(2);
        metrics.set_max_children_per_line(3);
        metrics.set_column_spacing(8);
        metrics.set_row_spacing(8);
        metrics.set_homogeneous(true);
        let mut metric_values = Vec::new();
        for (label, tooltip) in [
            (
                "Confidence",
                "Coverage × average factor confidence; not predictive certainty",
            ),
            (
                "Evidence coverage",
                "Available share of configured scoring-factor weight",
            ),
            (
                "Research duration",
                "Created-at to completed-at for the whole run",
            ),
            ("Tool calls", "Recorded research tool calls"),
            (
                "Last model response",
                "Latest model latency, not total research duration",
            ),
            (
                "Total tokens",
                "Provider-reported usage; Not supplied when unavailable",
            ),
        ] {
            let (card, value) = metric_card(label, tooltip);
            metrics.append(&card);
            metric_values.push(value);
        }
        let metric_help = text_label("ui-detail");
        metric_help.set_text(
            "Confidence and coverage are shown separately. Confidence includes coverage times average factor confidence; neither is the probability of investment returns.",
        );
        metric_help.set_max_width_chars(90);
        let data_notice = text_label("ui-notice research-data-notice");
        data_notice.set_max_width_chars(80);
        header.append(&data_notice);
        let status_reason = text_label("ui-muted");
        status_reason.set_max_width_chars(100);
        status_reason.set_visible(false);
        header.append(&status_reason);
        let details = text_label("ui-detail");
        details.set_max_width_chars(110);
        let details_card = card("research-run-details");
        details_card.append(&section_heading("Run details, configuration & token usage"));
        details_card.append(&details);
        header.append(&details_card);
        let content = GtkBox::new(Orientation::Vertical, 12);
        content.add_css_class("research-report");
        content.append(&header);
        let price = PriceModelView::new();
        content.append(&price.root);
        let metrics_card = card("research-metrics");
        metrics_card.append(&metrics);
        metrics_card.append(&metric_help);
        content.append(&metrics_card);
        let thesis = card("research-thesis");
        thesis.append(&section_heading("Investment thesis"));
        let summary = text_label("ui-body");
        summary.set_max_width_chars(100);
        thesis.append(&summary);
        content.append(&thesis);

        let cases = pair_flow();
        let bull_card = pair_card("research-bull-case");
        bull_card.append(&section_heading("Bull case · positive factors"));
        let bull = text_label("ui-body");
        bull.set_width_chars(24);
        bull.set_max_width_chars(72);
        bull_card.append(&bull);
        cases.append(&bull_card);
        let bear_card = pair_card("research-bear-case");
        bear_card.append(&section_heading("Bear case · negative factors"));
        let bear = text_label("ui-body");
        bear.set_width_chars(24);
        bear.set_max_width_chars(72);
        bear_card.append(&bear);
        cases.append(&bear_card);
        content.append(&cases);

        let risks_and_catalysts = pair_flow();
        let catalyst_card = pair_card("research-catalysts");
        catalyst_card.append(&section_heading("Catalysts"));
        let catalysts = text_label("ui-body");
        catalysts.set_width_chars(24);
        catalysts.set_max_width_chars(72);
        catalyst_card.append(&catalysts);
        risks_and_catalysts.append(&catalyst_card);
        let risk_card = pair_card("research-risks");
        risk_card.append(&section_heading("Risk factors"));
        let risks = text_label("ui-body");
        risks.set_width_chars(24);
        risks.set_max_width_chars(72);
        risk_card.append(&risks);
        risks_and_catalysts.append(&risk_card);
        content.append(&risks_and_catalysts);

        let scoring = ScoringView::new();
        content.append(&scoring.root);
        let evidence = EvidenceExplorer::new();
        content.append(&evidence.root);
        let warning_card = card("research-warnings");
        warning_card.append(&section_heading("Limitations & warnings"));
        let warnings = text_label("ui-muted");
        warnings.set_max_width_chars(100);
        warning_card.append(&warnings);
        content.append(&warning_card);
        let model_output = text_label("ui-code");
        model_output.set_max_width_chars(110);
        let output_card = card("research-raw-output");
        output_card.append(&section_heading("Raw model output · explicitly untrusted"));
        let output_scroll = ScrolledWindow::new();
        output_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        output_scroll.set_max_content_height(240);
        output_scroll.set_propagate_natural_height(true);
        output_scroll.set_child(Some(&model_output));
        output_card.append(&output_scroll);
        content.append(&output_card);

        let scroll = ScrolledWindow::new();
        scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        scroll.set_vexpand(true);
        scroll.set_min_content_height(260);
        scroll.set_child(Some(&content));
        root.append(&scroll);

        let view = Self {
            root,
            header,
            empty,
            scroll,
            title,
            status,
            mode_badge,
            data_notice,
            status_reason,
            rating,
            score,
            metric_values,
            details,
            summary,
            bull,
            bear,
            catalysts,
            risks,
            warnings,
            model_output,
            scoring,
            price,
            evidence,
            rating_value: Rc::new(Cell::new(None)),
        };
        watch_rating(&view.rating, &view.rating_value);
        view.set_report(None, None);
        view
    }

    pub fn set_report(&self, report: Option<&ResearchReport>, context: Option<&RunContext>) {
        let Some(report) = report else {
            self.header.set_visible(false);
            self.scroll.set_visible(false);
            self.empty.set_visible(true);
            set_rating(&self.rating, &self.rating_value, None);
            self.evidence.clear();
            self.scoring.clear();
            self.price.set_model(None);
            self.model_output.set_text("");
            self.status_reason.set_visible(false);
            return;
        };
        self.empty.set_visible(false);
        self.header.set_visible(true);
        self.scroll.set_visible(true);
        let fixture = is_fixture_model(&report.model);
        self.title
            .set_text(&format!("{} Research Report", report.symbol));
        self.status.set_text(report.status.label());
        self.mode_badge.set_text(mode_label(&report.model));
        let tone = if fixture { Tone::Warning } else { Tone::Accent };
        components::set_badge_tone(&self.mode_badge, tone);
        components::set_notice_tone(&self.data_notice, tone);
        self.data_notice.set_text(if fixture {
            "ILLUSTRATIVE FIXTURE RESULT — INVENTED DATA. Not real market evidence or investment advice. Confidence and coverage describe fixture completeness only."
        } else {
            "CLOUD + FINNHUB RESULT — public data was sent to the configured provider. Narrative is untrusted; the rating and score come from the local deterministic scorer."
        });
        match report.status_reason() {
            Some(reason) => {
                self.status_reason.set_text(&reason);
                self.status_reason.set_visible(true);
            }
            None => {
                self.status_reason.set_text("");
                self.status_reason.set_visible(false);
            }
        }
        set_rating(&self.rating, &self.rating_value, Some(report.rating));
        self.score.set_text(&format_score(report.score));
        self.metric_values[0].set_text(&format!("{:.0}%", report.confidence * 100.0));
        self.metric_values[1].set_text(&format!("{:.0}%", report.coverage * 100.0));
        self.metric_values[2].set_text(
            &elapsed_ms(report.created_at, report.completed_at)
                .map(format_duration_ms)
                .unwrap_or_else(|| "In progress".to_string()),
        );
        self.metric_values[3].set_text(&report.tool_calls.to_string());
        self.metric_values[4].set_text(&format_duration_ms(report.metrics.duration_ms));
        self.metric_values[5].set_text(&optional_number(report.usage.total_tokens));
        self.details.set_text(&report_details(report, context));
        self.summary.set_text(&supplied(&report.summary));
        self.bull.set_text(&supplied(&report.bull_case));
        self.bear.set_text(&supplied(&report.bear_case));
        self.catalysts.set_text(&bullet_list(&report.catalysts));
        self.risks.set_text(&bullet_list(&report.risks));
        self.warnings.set_text(&if report.warnings.is_empty() {
            "No warnings were recorded. This does not remove the general research limitations."
                .to_string()
        } else {
            bullet_list(&report.warnings)
        });
        self.scoring.set_report(
            report,
            context.map(|context| context.scoring_version.as_str()),
        );
        self.price.set_model(report.price_model.as_ref());
        self.evidence.set_report(report);
        self.model_output
            .set_text(if report.model_output.is_empty() {
                "No raw model output was retained."
            } else {
                &report.model_output
            });
        self.scroll.vadjustment().set_value(0.0);
    }

    pub fn set_evidence_kind(&self, index: u32) {
        self.evidence.set_kind_filter(index);
    }

    pub fn status_json(&self) -> serde_json::Value {
        self.evidence.status_json()
    }

    pub fn price_status_json(&self) -> serde_json::Value {
        self.price.status_json()
    }
}

fn metric_card(label: &str, tooltip: &str) -> (GtkBox, Label) {
    let card = card("ui-metric-tile");
    card.set_size_request(120, 72);
    card.set_hexpand(true);
    card.set_tooltip_text(Some(tooltip));
    let value = text_label("ui-metric-value");
    value.set_text("—");
    card.append(&value);
    let caption = text_label("ui-metric-label");
    caption.set_text(label);
    caption.set_max_width_chars(22);
    card.append(&caption);
    (card, value)
}

fn pair_card(class: &str) -> GtkBox {
    let card = card(class);
    card.set_size_request(220, -1);
    card.set_hexpand(true);
    card
}

fn pair_flow() -> FlowBox {
    let flow = FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(2);
    flow.set_column_spacing(10);
    flow.set_row_spacing(10);
    flow.set_homogeneous(true);
    flow
}

fn report_details(report: &ResearchReport, context: Option<&RunContext>) -> String {
    let completed = report
        .completed_at
        .map(|date| date.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "not completed".to_string());
    let configuration = context.map_or_else(
        || "Run context not supplied".to_string(),
        |context| {
            format!(
                "Horizon: {} days · maximum runtime: {} · scoring policy: {}\nDeadline: {} · web search: {} · source reading: {}",
                context.horizon_days,
                format_duration_ms(
                    (context.deadline_at - context.created_at)
                        .num_milliseconds()
                        .max(0) as u64
                ),
                context.scoring_version,
                context.deadline_at.format("%Y-%m-%d %H:%M:%S UTC"),
                context.web_search_enabled,
                context.source_reading_enabled,
            )
        },
    );
    format!(
        "Run ID: {} · Symbol: {} · Model: {} · Mode: {}\nCreated: {} · Completed: {} · Steps: {} · Tool calls: {}\n{}\nTokens: prompt {} · completion {} · total {}\nLast response: {} · TTFT: {} · TPS: {}",
        report.run_id,
        report.symbol,
        report.model,
        mode_label(&report.model),
        report.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
        completed,
        report.steps,
        report.tool_calls,
        configuration,
        optional_number(report.usage.prompt_tokens),
        optional_number(report.usage.completion_tokens),
        optional_number(report.usage.total_tokens),
        format_duration_ms(report.metrics.duration_ms),
        report
            .metrics
            .ttft_ms
            .map(format_duration_ms)
            .unwrap_or_else(|| "Not supplied".to_string()),
        report
            .metrics
            .tokens_per_second
            .map(|value| format!("{value:.1}"))
            .unwrap_or_else(|| "Not supplied".to_string()),
    )
}

fn elapsed_ms(created: DateTime<Utc>, completed: Option<DateTime<Utc>>) -> Option<u64> {
    completed.map(|completed| (completed - created).num_milliseconds().max(0) as u64)
}

fn optional_number(value: Option<u64>) -> String {
    value.map_or_else(|| "Not supplied".to_string(), |value| value.to_string())
}

fn supplied(value: &str) -> String {
    if value.trim().is_empty() {
        "Not supplied".to_string()
    } else {
        value.to_string()
    }
}

fn bullet_list(items: &[String]) -> String {
    if items.is_empty() {
        "Not supplied".to_string()
    } else {
        items
            .iter()
            .map(|item| format!("• {item}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::elapsed_ms;
    use chrono::{Duration, Utc};

    #[test]
    fn total_research_duration_uses_the_whole_run_not_model_latency() {
        let created = Utc::now();
        assert_eq!(elapsed_ms(created, None), None);
        assert_eq!(
            elapsed_ms(created, Some(created + Duration::milliseconds(15_250))),
            Some(15_250)
        );
        assert_eq!(
            elapsed_ms(created, Some(created - Duration::seconds(1))),
            Some(0)
        );
    }
}
