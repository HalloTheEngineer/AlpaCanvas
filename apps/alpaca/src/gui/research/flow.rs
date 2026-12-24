//! Responsive layout and status rendering for the research panel.

use super::super::helpers::{format_duration_ms, phase_label};
use super::ResearchPanel;
use crate::gui::components::Tone;
use gtk4::prelude::*;

impl ResearchPanel {
    pub(super) fn update_layout(&self) {
        // The clamp caps content width, so the two-column decision follows the
        // content rather than the window.
        let width = self.clamp.width();
        if width <= 0 || width == self.last_width.get() {
            return;
        }
        let first = self.last_width.get() == 0;
        self.last_width.set(width);
        let narrow = width < 1_100;
        if !first && narrow == self.narrow.get() {
            return;
        }
        self.narrow.set(narrow);
        self.choose_columns.set_orientation(if narrow {
            gtk4::Orientation::Vertical
        } else {
            gtk4::Orientation::Horizontal
        });
        self.render();
    }

    /// Keep the live timer moving between worker events.
    pub(super) fn tick_clock(&self) {
        if !self.state.borrow().busy {
            return;
        }
        self.execution.tick();
    }

    pub(super) fn render_activity_summary(&self) {
        // Borrow the events instead of cloning them: this runs for every
        // recorded event.
        let (symbol, mode, busy, summary, phase, elapsed) = {
            let state = self.state.borrow();
            let report = state.report.as_ref();
            let summary = if let Some(report) = report {
                let duration = report
                    .completed_at
                    .map(|completed| {
                        format_duration_ms(
                            (completed - report.created_at).num_milliseconds().max(0) as u64,
                        )
                    })
                    .unwrap_or_else(|| "in progress".to_string());
                format!(
                    "{} · {} steps · {} tool calls · {} · {} events",
                    report.status.label(),
                    report.steps,
                    report.tool_calls,
                    duration,
                    state.events.len()
                )
            } else if state.busy {
                format!("Live execution · {} events", state.events.len())
            } else {
                "No execution selected".to_string()
            };
            let phase = match (report, state.busy) {
                (Some(report), false) => report.status.label(),
                _ => phase_label(&state.events),
            };
            (
                state.symbol.clone(),
                state.mode,
                state.busy,
                summary,
                phase,
                elapsed(&state.events, report, state.busy),
            )
        };
        self.execution
            .title
            .set_text(&format!("{symbol} · {}", mode.label()));
        self.execution.summary.set_text(&summary);
        self.execution
            .set_phase(phase, if busy { Tone::Accent } else { Tone::Neutral });
        self.execution.set_elapsed(&elapsed);
        self.execution.set_running(busy);
    }
}

/// Total run time for a finished report, or time since the first live event.
fn elapsed(
    events: &[alpa_research::ResearchEvent],
    report: Option<&alpa_research::ResearchReport>,
    busy: bool,
) -> String {
    let milliseconds = match (busy, report) {
        (false, Some(report)) => report
            .completed_at
            .map(|completed| (completed - report.created_at).num_milliseconds().max(0) as u64),
        _ => events.first().map(|first| {
            (chrono::Utc::now() - first.timestamp)
                .num_milliseconds()
                .max(0) as u64
        }),
    };
    milliseconds.map_or_else(|| "0.0 s".to_string(), format_duration_ms)
}
