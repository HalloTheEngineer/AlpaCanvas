use super::action_view;
use super::evidence::EvidenceExplorer;
use super::forecast::ForecastView;
use super::helpers::{
    card, format_duration_ms, format_score, section_heading, set_rating, text_label, watch_rating,
};
use super::narrative::{CitationIndex, CitationUi};
use super::price_model::PriceModelView;
use super::scoring::ScoringView;
use crate::gui::components::{self, Disclosure, OverlaySpec, Tone};
use alpa_research::{Rating, ResearchEvent, ResearchReport, RunContext};
use chrono::{DateTime, Utc};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, FlowBox, Label, Orientation, ScrolledWindow, Stack, ToggleButton,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const TABS: [&str; 6] = [
    "overview", "forecast", "thesis", "score", "evidence", "details",
];
const TAB_LABELS: [&str; 6] = [
    "Overview", "Forecast", "Thesis", "Score", "Evidence", "Details",
];

pub(crate) struct ReportView {
    pub root: GtkBox,
    content: GtkBox,
    empty: Label,
    stack: Stack,
    actions: GtkBox,
    tab_buttons: Vec<ToggleButton>,
    scrollers: Rc<Vec<ScrolledWindow>>,
    title: Label,
    status: Label,
    mode_badge: Label,
    gauge: components::ScoreGauge,
    status_reason: Label,
    rating: Label,
    score: Label,
    metric_values: Vec<Label>,
    actions_button: Button,
    actions_summary: Label,
    events: Rc<RefCell<Vec<ResearchEvent>>>,
    details: Label,
    details_disclosure: Disclosure,
    summary: Label,
    bull: Label,
    bear: Label,
    catalysts: Label,
    risks: Label,
    warnings: Label,
    model_output: Label,
    output_disclosure: Disclosure,
    citations: CitationUi,
    scoring: ScoringView,
    price: PriceModelView,
    forecast: ForecastView,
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

        let content = GtkBox::new(Orientation::Vertical, 10);
        content.add_css_class("research-result-content");
        content.set_vexpand(true);
        root.append(&content);

        let tabs = components::segmented(&TAB_LABELS, "research-tabs", "research-tab", false);
        let actions = GtkBox::new(Orientation::Horizontal, 6);
        actions.add_css_class("research-result-actions");
        actions.set_halign(gtk4::Align::End);
        let top_row = GtkBox::new(Orientation::Horizontal, 8);
        top_row.add_css_class("research-result-top");
        top_row.append(&tabs.container);
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        top_row.append(&spacer);
        top_row.append(&actions);
        content.append(&top_row);

        let stack = Stack::new();
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_vexpand(true);
        content.append(&stack);

        let (overview, overview_scroll) = page(&stack, TABS[0]);
        let (forecast_page, forecast_scroll) = page(&stack, TABS[1]);
        let (thesis, thesis_scroll) = page(&stack, TABS[2]);
        let (score_page, score_scroll) = page(&stack, TABS[3]);
        let (evidence_page, evidence_scroll) = page(&stack, TABS[4]);
        let (details_page, details_scroll) = page(&stack, TABS[5]);
        let scrollers = Rc::new(vec![
            overview_scroll,
            forecast_scroll,
            thesis_scroll,
            score_scroll,
            evidence_scroll,
            details_scroll,
        ]);

        // Hero: title, verdict, and the −100…+100 gauge.
        let header = card("research-result-header");
        let title_row = GtkBox::new(Orientation::Horizontal, 10);
        let title = text_label("ui-title");
        title.set_hexpand(true);
        title.set_selectable(false);
        title_row.append(&title);
        let status = text_label("ui-status");
        status.set_halign(gtk4::Align::End);
        title_row.append(&status);
        let mode_badge = components::badge("", Tone::Neutral, "research-mode-badge");
        mode_badge.set_halign(gtk4::Align::End);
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

        let gauge = components::ScoreGauge::new();
        header.append(&gauge.root);

        let overview_metrics = GtkBox::new(Orientation::Horizontal, 8);
        overview_metrics.set_homogeneous(true);
        overview_metrics.set_hexpand(true);
        let mut metric_values = Vec::new();
        for (name, tooltip) in [
            (
                "Confidence",
                "Coverage × average pillar confidence; not predictive certainty",
            ),
            (
                "Pillar coverage",
                "Share of configured pillar weight with usable data; not evidence completeness",
            ),
        ] {
            let (card, value) = metric_card(name, tooltip);
            overview_metrics.append(&card);
            metric_values.push(value);
        }
        header.append(&overview_metrics);

        let status_reason = text_label("ui-muted");
        status_reason.set_max_width_chars(100);
        status_reason.set_visible(false);
        header.append(&status_reason);
        overview.append(&header);

        let price = PriceModelView::new();
        overview.append(&price.root);

        // Forecast tab.
        let forecast = ForecastView::new();
        forecast_page.append(&forecast.root);

        // Thesis tab.
        let citations = CitationUi::new();
        let thesis_card = card("research-thesis");
        thesis_card.append(&section_heading("Investment thesis"));
        let summary = text_label("ui-body");
        summary.set_max_width_chars(100);
        citations.attach(&summary);
        thesis_card.append(&summary);
        thesis.append(&thesis_card);

        let cases = pair_flow();
        let bull_card = pair_card("research-bull-case");
        bull_card.append(&section_heading("Bull case · positive factors"));
        let bull = text_label("ui-body");
        bull.set_width_chars(24);
        bull.set_max_width_chars(72);
        citations.attach(&bull);
        bull_card.append(&bull);
        cases.append(&bull_card);
        let bear_card = pair_card("research-bear-case");
        bear_card.append(&section_heading("Bear case · negative factors"));
        let bear = text_label("ui-body");
        bear.set_width_chars(24);
        bear.set_max_width_chars(72);
        citations.attach(&bear);
        bear_card.append(&bear);
        cases.append(&bear_card);
        thesis.append(&cases);

        let risks_and_catalysts = pair_flow();
        let catalyst_card = pair_card("research-catalysts");
        catalyst_card.append(&section_heading("Catalysts"));
        let catalysts = text_label("ui-body");
        catalysts.set_width_chars(24);
        catalysts.set_max_width_chars(72);
        citations.attach(&catalysts);
        catalyst_card.append(&catalysts);
        risks_and_catalysts.append(&catalyst_card);
        let risk_card = pair_card("research-risks");
        risk_card.append(&section_heading("Risk factors"));
        let risks = text_label("ui-body");
        risks.set_width_chars(24);
        risks.set_max_width_chars(72);
        citations.attach(&risks);
        risk_card.append(&risks);
        risks_and_catalysts.append(&risk_card);
        thesis.append(&risks_and_catalysts);

        let warning_card = card("research-warnings");
        warning_card.append(&section_heading("Limitations & warnings"));
        let warnings = text_label("ui-muted");
        warnings.set_max_width_chars(100);
        warning_card.append(&warnings);
        thesis.append(&warning_card);

        // Score tab.
        let scoring = ScoringView::new();
        score_page.append(&scoring.root);

        // Evidence tab.
        let evidence = EvidenceExplorer::new();
        evidence_page.append(&evidence.root);

        // Details tab: telemetry and the untrusted raw output.
        let details_metrics = GtkBox::new(Orientation::Horizontal, 8);
        details_metrics.set_homogeneous(true);
        details_metrics.set_hexpand(true);
        for (name, tooltip) in [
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
            let (card, value) = metric_card(name, tooltip);
            details_metrics.append(&card);
            metric_values.push(value);
        }
        details_page.append(&details_metrics);

        let actions_row = card("research-execution-row");
        let actions_line = GtkBox::new(Orientation::Horizontal, 8);
        let actions_text = GtkBox::new(Orientation::Vertical, 2);
        actions_text.set_hexpand(true);
        actions_text.append(&components::label("Execution log", "ui-item-title"));
        let actions_summary = text_label("ui-detail");
        actions_summary.set_text("No execution events saved");
        actions_summary.set_max_width_chars(96);
        actions_text.append(&actions_summary);
        actions_line.append(&actions_text);
        let actions_button = components::button("Show", components::ButtonTone::Secondary);
        actions_button.set_valign(gtk4::Align::Center);
        actions_button.set_halign(gtk4::Align::End);
        actions_line.append(&actions_button);
        actions_row.append(&actions_line);
        details_page.append(&actions_row);

        let events = Rc::new(RefCell::new(Vec::<ResearchEvent>::new()));
        {
            let events = events.clone();
            let anchor = actions_row.clone();
            actions_button.connect_clicked(move |_| {
                let events = events.borrow();
                let _ = action_view::open(&anchor, &events);
            });
        }

        let details = text_label("ui-detail");
        details.set_max_width_chars(110);
        let details_disclosure = components::disclosure(
            "Run details & telemetry",
            "run ID · tokens · latency",
            &details,
        );
        details_disclosure
            .root
            .add_css_class("research-run-details");
        link_overlay(
            &details_disclosure,
            &details,
            "Run details & telemetry",
            "Local run metadata. Prompts and credentials are never included.",
        );
        details_page.append(&details_disclosure.root);

        let model_output = text_label("ui-code");
        model_output.set_max_width_chars(110);
        let output_scroll = crate::gui::scroll_motion::scrolled_window();
        crate::gui::scroll_motion::probe(&output_scroll, "research-output");
        output_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        output_scroll.set_max_content_height(240);
        output_scroll.set_propagate_natural_height(true);
        output_scroll.set_child(Some(&model_output));
        let output_disclosure =
            components::disclosure("Raw model output", "untrusted text", &output_scroll);
        output_disclosure.root.add_css_class("research-raw-output");
        link_overlay(
            &output_disclosure,
            &model_output,
            "Raw model output",
            "Untrusted model text. The rating and target come from the local deterministic scorer.",
        );
        details_page.append(&output_disclosure.root);

        let disclaimer = text_label("ui-muted");
        disclaimer.set_text(
            "Research is read-only and saved locally. The narrative is untrusted; the rating, score, and price scenario are computed locally. Nothing here is investment advice.",
        );
        disclaimer.set_max_width_chars(100);
        details_page.append(&disclaimer);

        let tab_buttons = tabs.buttons.clone();
        for (index, button) in tab_buttons.iter().enumerate() {
            let stack = stack.clone();
            let scrollers = scrollers.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    stack.set_visible_child_name(TABS[index]);
                    scrollers[index].vadjustment().set_value(0.0);
                }
            });
        }

        let view = Self {
            root,
            content,
            empty,
            stack,
            actions,
            tab_buttons,
            scrollers,
            title,
            status,
            mode_badge,
            gauge,
            status_reason,
            rating,
            score,
            metric_values,
            actions_button,
            actions_summary,
            events,
            details,
            details_disclosure,
            summary,
            bull,
            bear,
            catalysts,
            risks,
            warnings,
            model_output,
            output_disclosure,
            citations,
            scoring,
            price,
            forecast,
            evidence,
            rating_value: Rc::new(Cell::new(None)),
        };
        watch_rating(&view.rating, &view.rating_value);
        view.set_report(None, None, &[]);
        view
    }

    pub fn set_report(
        &self,
        report: Option<&ResearchReport>,
        context: Option<&RunContext>,
        events: &[ResearchEvent],
    ) {
        self.events.borrow_mut().clear();
        let Some(report) = report else {
            self.actions_summary.set_text("No execution events saved");
            self.actions_button.set_sensitive(false);
            self.content.set_visible(false);
            self.empty.set_visible(true);
            set_rating(&self.rating, &self.rating_value, None);
            self.evidence.clear();
            self.scoring.clear();
            self.price.set_model(None);
            self.forecast.set_report(None);
            self.gauge.set_score(None);
            self.model_output.set_text("");
            self.status_reason.set_visible(false);
            self.citations.set_index(CitationIndex::default());
            self.summary.set_text("");
            self.bull.set_text("");
            self.bear.set_text("");
            self.catalysts.set_text("");
            self.risks.set_text("");
            self.evidence.set_focus(None);
            return;
        };
        self.empty.set_visible(false);
        self.content.set_visible(true);
        self.events.borrow_mut().extend_from_slice(events);
        self.actions_button.set_sensitive(!events.is_empty());
        self.actions_summary.set_text(&actions_summary(events));

        self.title
            .set_text(&format!("{} Research Report", report.symbol));
        self.status.set_text(report.status.label());
        self.mode_badge.set_text("Cloud + Finnhub");
        components::set_badge_tone(&self.mode_badge, Tone::Accent);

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
        self.gauge.set_score(report.score);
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
        self.citations.set_index(CitationIndex::build(report));
        self.summary
            .set_markup(&self.citations.markup(&supplied(&report.summary)));
        self.bull
            .set_markup(&self.citations.markup(&supplied(&report.bull_case)));
        self.bear
            .set_markup(&self.citations.markup(&supplied(&report.bear_case)));
        self.catalysts
            .set_markup(&self.citations.bullets(&report.catalysts));
        self.risks
            .set_markup(&self.citations.bullets(&report.risks));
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
        self.forecast.set_report(Some(report));
        self.evidence.set_report(report);
        self.model_output
            .set_text(if report.model_output.is_empty() {
                "No raw model output was retained."
            } else {
                &report.model_output
            });
        self.details_disclosure.set_expanded(false);
        self.output_disclosure.set_expanded(false);
        self.show_tab(0);
    }

    pub fn set_forecast_history(&self, run_id: &str, points: Vec<super::HistoryPoint>) {
        self.forecast.set_history(run_id, points);
    }

    pub fn set_forecast_analyst(
        &self,
        run_id: &str,
        targets: Option<super::AnalystTargets>,
        note: Option<String>,
    ) {
        self.forecast.set_analyst(run_id, targets, note);
    }

    pub fn forecast_note(&self, note: impl Into<String>) {
        self.forecast.set_note(note);
    }

    pub fn forecast_status_json(&self) -> serde_json::Value {
        self.forecast.status_json()
    }

    pub fn set_evidence_kind(&self, index: u32) {
        self.evidence.set_kind_filter(index);
    }

    /// Switch tabs by name; unknown names are ignored.
    pub fn set_tab(&self, name: &str) {
        if let Some(index) = TABS.iter().position(|tab| *tab == name) {
            self.show_tab(index);
        }
    }

    pub fn tab(&self) -> &'static str {
        self.tab_buttons
            .iter()
            .position(ToggleButton::is_active)
            .map_or(TABS[0], |index| TABS[index])
    }

    /// Connect citation clicks to the panel's evidence focus.
    pub fn set_citation_handler(&self, handler: Rc<dyn Fn(&str)>) {
        self.citations.set_handler(handler);
    }

    pub fn citations_json(&self) -> serde_json::Value {
        self.citations.status_json()
    }

    pub fn last_citation(&self) -> Option<String> {
        self.citations.last()
    }

    /// Open the source popover for a citation, as a link click would.
    pub fn show_citation(&self, id: &str) {
        self.citations.show(&self.summary, id, (0.0, 0.0));
    }

    pub fn focus_evidence(&self, id: Option<&str>) {
        self.evidence.set_focus(id.map(str::to_string));
    }

    /// Row that holds the page actions, aligned with the result tabs.
    pub fn actions(&self) -> &GtkBox {
        &self.actions
    }

    /// Open the telemetry overlay from a developer action or a future menu.
    pub fn open_details_overlay(&self) -> bool {
        self.details_disclosure.open.activate()
    }

    pub fn open_output_overlay(&self) -> bool {
        self.output_disclosure.open.activate()
    }

    pub fn open_actions_overlay(&self) -> bool {
        let events = self.events.borrow();
        action_view::open(&self.actions_button, &events)
    }

    /// Developer-only sample with thinking, a tool call, and a result.
    pub fn open_sample_actions_overlay(&self) -> bool {
        let events = action_view::sample_events();
        action_view::open(&self.actions_button, &events)
    }

    pub fn actions_status_json(&self) -> serde_json::Value {
        let events = self.events.borrow();
        let mut status = action_view::status_json(&events);
        if let Some(object) = status.as_object_mut() {
            object.insert(
                "available".to_string(),
                serde_json::json!(!events.is_empty()),
            );
        }
        status
    }

    pub fn gauge_json(&self) -> serde_json::Value {
        self.gauge.status_json()
    }

    pub fn disclosures_json(&self) -> serde_json::Value {
        serde_json::json!({
            "details": self.details_disclosure.is_expanded(),
            "output": self.output_disclosure.is_expanded(),
        })
    }

    pub fn status_json(&self) -> serde_json::Value {
        self.evidence.status_json()
    }

    pub fn price_status_json(&self) -> serde_json::Value {
        self.price.status_json()
    }

    fn show_tab(&self, index: usize) {
        if let Some(button) = self.tab_buttons.get(index) {
            if !button.is_active() {
                button.set_active(true);
            }
        }
        self.stack.set_visible_child_name(TABS[index]);
        if let Some(scroll) = self.scrollers.get(index) {
            scroll.vadjustment().set_value(0.0);
        }
    }
}

fn page(stack: &Stack, name: &str) -> (GtkBox, ScrolledWindow) {
    let content = GtkBox::new(Orientation::Vertical, 12);
    content.add_css_class("research-report");
    let scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&scroll, "research-report");
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_min_content_height(260);
    scroll.set_child(Some(&content));
    stack.add_named(&scroll, Some(name));
    (content, scroll)
}

fn link_overlay(disclosure: &Disclosure, anchor: &Label, title: &str, subtitle: &str) {
    disclosure.open.set_visible(true);
    let anchor = anchor.clone();
    let title = title.to_string();
    let subtitle = subtitle.to_string();
    disclosure.open.connect_clicked(move |_| {
        let text = anchor.text().to_string();
        let _ = components::open_overlay(
            &anchor,
            OverlaySpec {
                title: &title,
                subtitle: &subtitle,
                text: &text,
            },
        );
    });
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

fn actions_summary(events: &[ResearchEvent]) -> String {
    if events.is_empty() {
        return "No execution events saved".to_string();
    }
    let status = action_view::status_json(events);
    format!(
        "{} events · {} tool calls · {} model responses",
        status["events"], status["tool_calls"], status["model_responses"]
    )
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
                "Horizon: {} trading days · maximum runtime: {} · scoring policy: {}\nDeadline: {} · web search: {} · source reading: {}",
                context.horizon_trading_days(),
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
        "Run ID: {} · Symbol: {} · Model: {}\nCreated: {} · Completed: {} · Steps: {} · Tool calls: {}\n{}\nTokens: prompt {} · completion {} · total {}\nLast response: {} · TTFT: {} · TPS: {}",
        report.run_id,
        report.symbol,
        report.model,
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
