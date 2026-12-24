//! Research flow state: the current step and loaded run data.

use crate::research::ResearchMode;
use alpa_research::{ResearchEvent, ResearchReport, RunContext, RunSummary};
use std::cell::RefCell;

thread_local! {
    static DISPLAYED_RUN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Remember the run shown in the panel so pruning cannot remove it.
pub(super) fn set_displayed_run(run_id: Option<String>) {
    DISPLAYED_RUN.with(|slot| *slot.borrow_mut() = run_id);
}

pub(crate) fn protected_run() -> Option<String> {
    DISPLAYED_RUN.with(|slot| slot.borrow().clone())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Symbol,
    Choose,
    Execution,
    Result,
}

impl Step {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Symbol => "symbol",
            Self::Choose => "choose",
            Self::Execution => "execution",
            Self::Result => "result",
        }
    }

    pub(super) fn index(self) -> usize {
        match self {
            Self::Symbol => 0,
            Self::Choose => 1,
            Self::Execution => 2,
            Self::Result => 3,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Symbol => "Symbol",
            Self::Choose => "Run",
            Self::Execution => "Execution",
            Self::Result => "Result",
        }
    }
}

pub(super) struct PanelState {
    pub(super) symbol: String,
    pub(super) step: Step,
    pub(super) mode: ResearchMode,
    pub(super) runs: Vec<RunSummary>,
    pub(super) selected_run: Option<String>,
    pub(super) active_run: Option<String>,
    pub(super) report: Option<ResearchReport>,
    pub(super) context: Option<RunContext>,
    pub(super) events: Vec<ResearchEvent>,
    pub(super) notices: Vec<String>,
    pub(super) status: String,
    pub(super) busy: bool,
    pub(super) follow_active: bool,
    pub(super) synthetic_events: u64,
}

/// Recent runs first, then watchlist symbols, with the current symbol on top.
pub(super) fn quick_picks(current: &str, watchlist: &dyn Fn() -> Vec<String>) -> Vec<String> {
    let mut picks = Vec::new();
    if let Ok(store) = alpa_research::RunStore::discover() {
        if let Ok(recent) = store.recent_symbols(5) {
            picks.extend(recent);
        }
    }
    picks.extend(watchlist());
    if !current.is_empty() {
        picks.insert(0, current.to_string());
    }
    picks
}

impl PanelState {
    pub(super) fn new(symbol: String) -> Self {
        Self {
            symbol,
            step: Step::Symbol,
            mode: ResearchMode::Fixture,
            runs: Vec::new(),
            selected_run: None,
            active_run: None,
            report: None,
            context: None,
            events: Vec::new(),
            notices: vec![
                "Offline fixture uses invented data. Cloud mode sends public research data to the configured provider."
                    .to_string(),
            ],
            status: "Choose a symbol to begin research.".to_string(),
            busy: false,
            follow_active: true,
            synthetic_events: 0,
        }
    }
}
