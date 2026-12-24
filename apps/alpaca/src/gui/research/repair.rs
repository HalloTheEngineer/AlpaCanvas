//! Repair an incomplete narrative from its saved model output.

use super::ResearchPanel;
use alpa_research::{RunRecord, RunStore};

impl ResearchPanel {
    pub(super) fn repair_report(&self) {
        let (symbol, run_id) = {
            let state = self.state.borrow();
            (state.symbol.clone(), state.selected_run.clone())
        };
        let Some(run_id) = run_id else {
            self.set_error("Repair failed: no saved run is selected.");
            return;
        };
        let result: Result<RunRecord, String> = (|| {
            let store = RunStore::discover().map_err(|error| error.to_string())?;
            let mut record = store
                .load_run(&symbol, &run_id)
                .map_err(|error| error.to_string())?;
            let repaired = record
                .report
                .as_mut()
                .is_some_and(|report| report.repair_thesis_from_output());
            if !repaired {
                return Err(
                    "this run has no incomplete narrative that can be repaired from saved output"
                        .to_string(),
                );
            }
            store
                .save_report(&record)
                .map_err(|error| error.to_string())?;
            store
                .save_snapshot(&record)
                .map_err(|error| error.to_string())?;
            Ok(record)
        })();
        match result {
            Ok(record) => self.show_record(record),
            Err(error) => self.set_error(&format!("Repair failed: {error}")),
        }
    }
}
