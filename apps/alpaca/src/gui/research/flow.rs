//! Responsive layout and status rendering for the research panel.

use super::super::helpers::format_duration_ms;
use super::ResearchPanel;
use gtk4::prelude::*;

impl ResearchPanel {
    pub(super) fn update_layout(&self) {
        let width = self.root.width();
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

    pub(super) fn render_activity_summary(&self) {
        let (symbol, mode, busy, report, events) = {
            let state = self.state.borrow();
            (
                state.symbol.clone(),
                state.mode,
                state.busy,
                state.report.clone(),
                state.events.len(),
            )
        };
        self.execution
            .title
            .set_text(&format!("{symbol} · {}", mode.label()));
        let summary = if let Some(report) = &report {
            let duration = report
                .completed_at
                .map(|completed| {
                    format_duration_ms(
                        (completed - report.created_at).num_milliseconds().max(0) as u64
                    )
                })
                .unwrap_or_else(|| "in progress".to_string());
            format!(
                "{} · {} steps · {} tool calls · {} · {} events",
                report.status.label(),
                report.steps,
                report.tool_calls,
                duration,
                events
            )
        } else if busy {
            format!("Live execution · {events} events")
        } else {
            "No execution selected".to_string()
        };
        self.execution.summary.set_text(&summary);
        self.execution.cancel.set_sensitive(busy);
    }
}
