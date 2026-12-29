//! Record selection and result binding for the Research panel.

use crate::gui::research::helpers::upsert_run;
use crate::gui::research::panel::{ResearchPanel, Step};
use crate::gui::research::Command;
use alpa_research::RunRecord;

impl ResearchPanel {
    pub(super) fn finish_record(&self, record: RunRecord) {
        let summary = record.summary();
        let run_id = record.context.run_id.clone();
        let select = {
            let mut state = self.state.borrow_mut();
            upsert_run(&mut state.runs, summary);
            state.follow_active || state.selected_run.as_deref() == Some(&run_id)
        };
        if select {
            self.show_record(record);
        } else {
            self.state.borrow_mut().status =
                "Research finished; open the saved run to view it".to_string();
            self.render_runs();
            self.render_status();
        }
    }

    pub(super) fn show_record(&self, record: RunRecord) {
        if record.context.symbol != self.state.borrow().symbol {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.selected_run = Some(record.context.run_id.clone());
            state.status = record
                .report
                .as_ref()
                .map(|report| {
                    format!(
                        "{} · {}",
                        report.status.label(),
                        report.decision_brief().outlook.label()
                    )
                })
                .unwrap_or_else(|| "Run loaded".to_string());
            state.report = record.report.clone();
            state.context = Some(record.context.clone());
            state.events = record.events.clone();
            state.step = Step::Result;
        }
        super::super::state::set_displayed_run(Some(record.context.run_id.clone()));
        self.report.set_report(
            record.report.as_ref(),
            Some(&record.context),
            &record.events,
        );
        self.history.set_events(&record.events);
        if let Some(report) = record
            .report
            .as_ref()
            .filter(|report| report.price_model.is_some())
        {
            let key = record.context.run_id.clone();
            if self.forecast_for.replace(Some(key.clone())) != Some(key.clone()) {
                let sender = self.controller.command_sender();
                let as_of = report
                    .price_model
                    .as_ref()
                    .and_then(|model| model.target())
                    .and_then(|target| target.as_of)
                    .unwrap_or(report.created_at);
                let _ = sender.try_send(Command::LoadPriceHistory {
                    symbol: record.context.symbol.clone(),
                    run_id: key.clone(),
                    as_of,
                });
                let _ = sender.try_send(Command::LoadAnalystTargets {
                    symbol: record.context.symbol.clone(),
                    run_id: key,
                });
            }
        } else {
            self.forecast_for.set(None);
        }
        self.apply_step();
    }
}
