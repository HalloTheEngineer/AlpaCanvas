//! Text builders for the report tabs.

use super::action_view;
use super::helpers::format_duration_ms;
use alpa_research::{DebateReview, ResearchEvent, ResearchReport, RunContext};
use chrono::{DateTime, Utc};

pub(super) fn actions_summary(events: &[ResearchEvent]) -> String {
    if events.is_empty() {
        return "No execution events saved".to_string();
    }
    let status = action_view::status_json(events);
    format!(
        "{} events · {} tool calls · {} model responses",
        status["events"], status["tool_calls"], status["model_responses"]
    )
}

pub(super) fn debate_text(review: &DebateReview) -> String {
    let mut text = format!(
        "{} · confidence {:.0}%",
        review.verdict.label(),
        review.confidence * 100.0
    );
    for (label, values) in [
        ("Bull points", &review.bull_points),
        ("Bear points", &review.bear_points),
        ("Unsupported claims", &review.unsupported_claims),
        ("Missing evidence", &review.missing_evidence),
    ] {
        if values.is_empty() {
            continue;
        }
        text.push_str(&format!("\n{label}\n"));
        text.push_str(&bullet_list(values));
    }
    if let Some(assumption) = &review.weakest_assumption {
        text.push_str(&format!("\nWeakest assumption: {assumption}"));
    }
    if let Some(condition) = &review.invalidation {
        text.push_str(&format!("\nThesis would weaken if: {condition}"));
    }
    text
}

pub(super) fn report_details(report: &ResearchReport, context: Option<&RunContext>) -> String {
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

pub(super) fn elapsed_ms(created: DateTime<Utc>, completed: Option<DateTime<Utc>>) -> Option<u64> {
    completed.map(|completed| (completed - created).num_milliseconds().max(0) as u64)
}

pub(super) fn optional_number(value: Option<u64>) -> String {
    value.map_or_else(|| "Not supplied".to_string(), |value| value.to_string())
}

pub(super) fn supplied(value: &str) -> String {
    if value.trim().is_empty() {
        "Not supplied".to_string()
    } else {
        value.to_string()
    }
}

pub(super) fn bullet_list(items: &[String]) -> String {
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
