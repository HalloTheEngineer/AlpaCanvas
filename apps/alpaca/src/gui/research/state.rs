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

/// Step 1 shortcuts: symbol chips and the newest runs across every symbol.
pub(super) struct Picks {
    pub symbols: Vec<(String, usize)>,
    pub recent: Vec<RunSummary>,
}

/// Symbols with saved-run counts (current symbol first, then symbols with saved
/// runs, then the watchlist) plus the newest runs across all symbols.
pub(super) fn picks(current: &str, watchlist: &dyn Fn() -> Vec<String>) -> Picks {
    let mut symbols: Vec<(String, usize)> = Vec::new();
    let mut recent = Vec::new();
    if let Ok(store) = alpa_research::RunStore::discover() {
        if let Ok(activity) = store.symbol_activity(6) {
            symbols.extend(activity.into_iter().map(|entry| (entry.symbol, entry.runs)));
        }
        if let Ok(runs) = store.recent_runs(5) {
            recent = runs;
        }
    }
    symbols.extend(watchlist().into_iter().map(|symbol| (symbol, 0)));
    if !current.is_empty() {
        let runs = symbols
            .iter()
            .find(|(symbol, _)| symbol == current)
            .map_or(0, |(_, runs)| *runs);
        symbols.insert(0, (current.to_string(), runs));
    }
    Picks { symbols, recent }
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
