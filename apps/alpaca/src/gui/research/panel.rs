use super::config::ResearchConfig;
use super::helpers::{format_duration_ms, normalize_symbol, upsert_run};
use super::run_history::RunHistory;
use super::state::{PanelState, Step};
use super::steps::{ExecutionStep, SymbolStep};
use super::{ActivityHistory, Command, ReportView, ResearchController, StartRequest, WorkerEvent};
use crate::gui::components::{self, Tone};
use crate::research::ResearchMode;
use alpa_research::{ResearchEvent, RunRecord};
use gtk4::prelude::*;
use gtk4::{glib, Box as GtkBox, Button, Label, Orientation, ScrolledWindow, Stack};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

#[path = "dev.rs"]
mod dev;
#[path = "flow.rs"]
mod flow;
pub(crate) use dev::{
    dev_config, dev_events, dev_load, dev_open, dev_scroll, dev_start, dev_status, dev_step,
};

thread_local! {
    static LAST_SYMBOL: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(crate) struct ResearchPanel {
    pub root: GtkBox,
    controller: ResearchController,
    state: Rc<RefCell<PanelState>>,
    config: Rc<ResearchConfig>,
    run_history: Rc<RunHistory>,
    stack: Stack,
    step_labels: Vec<Label>,
    symbol_step: SymbolStep,
    execution: ExecutionStep,
    choose_columns: GtkBox,
    change_symbol: Button,
    previous_runs: Button,
    new_research: Button,
    system_status: Label,
    status: Label,
    report: ReportView,
    history: ActivityHistory,
    narrow: Cell<bool>,
    last_width: Cell<i32>,
    watchlist: Rc<dyn Fn() -> Vec<String>>,
    pick_target: Rc<RefCell<Option<Weak<ResearchPanel>>>>,
    pick_handler: Rc<dyn Fn(&str)>,
}

impl ResearchPanel {
    pub fn build(
        options: alpa_client::ResolveOptions,
        initial_symbol: String,
        watchlist: Rc<dyn Fn() -> Vec<String>>,
    ) -> Rc<Self> {
        let initial_symbol = LAST_SYMBOL.with(|last| {
            let last = last.borrow();
            if last.is_empty() {
                initial_symbol
            } else {
                last.clone()
            }
        });
        let root = GtkBox::new(Orientation::Vertical, 10);
        root.add_css_class("research-panel");
        root.set_margin_top(14);
        root.set_margin_bottom(14);
        root.set_margin_start(14);
        root.set_margin_end(14);
        root.set_hexpand(true);
        root.set_vexpand(true);

        let heading = GtkBox::new(Orientation::Horizontal, 10);
        let titles = GtkBox::new(Orientation::Vertical, 2);
        titles.set_hexpand(true);
        let title = Label::new(Some("Research"));
        title.add_css_class("research-heading");
        title.set_xalign(0.0);
        titles.append(&title);
        let subtitle = Label::new(Some(
            "Choose a stock, open a previous run or start a new one, then read the evidence-backed result.",
        ));
        subtitle.add_css_class("dim-label");
        subtitle.set_xalign(0.0);
        subtitle.set_wrap(true);
        titles.append(&subtitle);
        heading.append(&titles);
        let system_status = components::badge("Ready", Tone::Neutral, "research-system-status");
        heading.append(&system_status);
        root.append(&heading);

        let step_bar = GtkBox::new(Orientation::Horizontal, 6);
        step_bar.add_css_class("research-steps");
        let mut step_labels = Vec::new();
        for (index, step) in [Step::Symbol, Step::Choose, Step::Execution, Step::Result]
            .into_iter()
            .enumerate()
        {
            let label =
                components::label(&format!("{} {}", index + 1, step.label()), "research-step");
            step_bar.append(&label);
            step_labels.push(label);
        }
        root.append(&step_bar);

        let status = components::label("Choose a symbol to begin research.", "ui-status");
        status.add_css_class("ui-status-strong");
        status.set_wrap(true);
        root.append(&status);

        let stack = Stack::new();
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.set_vexpand(true);

        let symbol_step = SymbolStep::new();
        symbol_step.entry.set_text(&initial_symbol);

        let config = ResearchConfig::new(options.clone(), &initial_symbol);
        config.symbol_row.set_visible(false);
        config.root.set_expanded(true);

        let run_history = RunHistory::new();
        run_history.symbol_control.set_visible(false);
        run_history.root.set_expanded(true);
        run_history.root.add_css_class("research-history-step");

        let change_symbol = components::button("Change symbol", components::ButtonTone::Secondary);
        change_symbol.set_halign(gtk4::Align::End);
        let choose_head = GtkBox::new(Orientation::Horizontal, 8);
        choose_head.append(&components::label(
            "2 · Choose a run or start new",
            "ui-section",
        ));
        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        choose_head.append(&spacer);
        choose_head.append(&change_symbol);
        let choose_content = GtkBox::new(Orientation::Vertical, 10);
        choose_content.append(&choose_head);
        let choose_columns = GtkBox::new(Orientation::Horizontal, 10);
        choose_columns.set_homogeneous(true);
        choose_columns.set_hexpand(true);
        for root in [&config.root, &run_history.root] {
            root.set_hexpand(true);
            choose_columns.append(root);
        }
        choose_content.append(&choose_columns);
        let choose_scroll = ScrolledWindow::new();
        choose_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        choose_scroll.set_vexpand(true);
        choose_scroll.set_child(Some(&choose_content));

        let history = ActivityHistory::new();
        let execution = ExecutionStep::new(&history.root);

        let report = ReportView::new();
        let previous_runs = components::button("Previous runs", components::ButtonTone::Secondary);
        let new_research = components::button("New research", components::ButtonTone::Primary);
        let result_toolbar = components::action_row();
        result_toolbar.append(&previous_runs);
        result_toolbar.append(&new_research);
        let result_page = GtkBox::new(Orientation::Vertical, 8);
        result_page.append(&result_toolbar);
        result_page.append(&report.root);

        stack.add_named(&symbol_step.root, Some(Step::Symbol.name()));
        stack.add_named(&choose_scroll, Some(Step::Choose.name()));
        stack.add_named(&execution.root, Some(Step::Execution.name()));
        stack.add_named(&result_page, Some(Step::Result.name()));
        root.append(&stack);

        let pick_target: Rc<RefCell<Option<Weak<ResearchPanel>>>> = Rc::new(RefCell::new(None));
        let pick_handler: Rc<dyn Fn(&str)> = {
            let target = pick_target.clone();
            Rc::new(move |symbol: &str| {
                if let Some(panel) = target.borrow().as_ref().and_then(Weak::upgrade) {
                    panel.begin_choice_with(symbol);
                }
            })
        };

        let controller = ResearchController::spawn(options);
        let panel = Rc::new(Self {
            root,
            controller,
            state: Rc::new(RefCell::new(PanelState::new(initial_symbol))),
            config,
            run_history,
            stack,
            step_labels,
            symbol_step,
            execution,
            choose_columns,
            change_symbol,
            previous_runs,
            new_research,
            system_status,
            status,
            report,
            history,
            narrow: Cell::new(false),
            last_width: Cell::new(0),
            watchlist,
            pick_target,
            pick_handler,
        });
        *panel.pick_target.borrow_mut() = Some(Rc::downgrade(&panel));
        panel
            .symbol_step
            .set_picks(&panel.quick_picks(), panel.pick_handler.clone());
        panel.install_callbacks();
        dev::register(&panel);
        panel.apply_step();
        panel
    }

    fn install_callbacks(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.symbol_step.continue_button.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.begin_choice();
            }
        });
        let weak = Rc::downgrade(self);
        self.symbol_step.entry.connect_activate(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.begin_choice();
            }
        });
        let weak = Rc::downgrade(self);
        self.change_symbol.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.go_symbol();
            }
        });
        let weak = Rc::downgrade(self);
        self.previous_runs.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.go_choose();
            }
        });
        let weak = Rc::downgrade(self);
        self.new_research.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.go_symbol();
            }
        });
        let weak = Rc::downgrade(self);
        self.execution.cancel.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.cancel_run();
            }
        });
        let weak = Rc::downgrade(self);
        self.config.start.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.start_run();
            }
        });
        let weak = Rc::downgrade(self);
        self.config.cancel.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.cancel_run();
            }
        });
        let weak = Rc::downgrade(self);
        self.run_history.refresh.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.load_runs();
            }
        });
        let weak = Rc::downgrade(self);
        self.run_history.symbol.connect_activate(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.load_runs();
            }
        });
        let weak = Rc::downgrade(self);
        self.config.mode.connect_selected_notify(move |_| {
            if let Some(panel) = weak.upgrade() {
                let mode = panel.config.mode();
                panel.state.borrow_mut().mode = mode;
                panel.render();
            }
        });
        let weak = Rc::downgrade(self);
        self.run_history
            .runs_list
            .connect_row_activated(move |_, row| {
                if let Some(panel) = weak.upgrade() {
                    let run_id = row.widget_name().to_string();
                    if !run_id.is_empty() {
                        panel.state.borrow_mut().follow_active = false;
                        panel.load_run(run_id);
                    }
                }
            });
        let weak = Rc::downgrade(self);
        let events = self.controller.events();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            let Some(panel) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            panel.update_layout();
            while let Ok(event) = events.try_recv() {
                panel.handle_event(event);
            }
            glib::ControlFlow::Continue
        });
    }

    fn begin_choice(&self) {
        let symbol = self.symbol_step.entry.text().to_string();
        self.begin_choice_with(&symbol);
    }

    fn begin_choice_with(&self, raw: &str) {
        let Some(symbol) = normalize_symbol(raw) else {
            self.symbol_step
                .show_error("Enter a plain symbol using letters, digits, '.', '-' or '_'.");
            return;
        };
        self.symbol_step.clear_error();
        self.symbol_step.entry.set_text(&symbol);
        self.config.symbol.set_text(&symbol);
        self.run_history.symbol.set_text(&symbol);
        LAST_SYMBOL.with(|last| *last.borrow_mut() = symbol.clone());
        {
            let mut state = self.state.borrow_mut();
            if state.symbol != symbol {
                state.runs.clear();
                state.selected_run = None;
                state.report = None;
                state.context = None;
                state.events.clear();
                self.report.set_report(None, None);
                self.history.clear();
            }
            state.symbol = symbol.clone();
            state.step = Step::Choose;
            state.status = format!("Choose a saved run or start new research for {symbol}");
        }
        self.apply_step();
        self.load_runs();
    }

    fn go_symbol(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.step = Step::Symbol;
            state.status = "Choose a symbol to begin research.".to_string();
        }
        self.apply_step();
        self.symbol_step.entry.grab_focus();
    }

    fn go_choose(&self) {
        let symbol = self.state.borrow().symbol.clone();
        if normalize_symbol(&symbol).is_none() {
            self.go_symbol();
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.step = Step::Choose;
            state.status = format!("Choose a saved run or start new research for {symbol}");
        }
        self.run_history.symbol.set_text(&symbol);
        self.apply_step();
        self.load_runs();
    }

    fn apply_step(&self) {
        let step = self.state.borrow().step;
        self.stack.set_visible_child_name(step.name());
        for (index, label) in self.step_labels.iter().enumerate() {
            label.remove_css_class("research-step-active");
            label.remove_css_class("research-step-done");
            if index == step.index() {
                label.add_css_class("research-step-active");
            } else if index < step.index() {
                label.add_css_class("research-step-done");
            }
        }
        if step == Step::Symbol {
            self.render_quick_picks();
        }
        self.render();
    }

    fn render_quick_picks(&self) {
        self.symbol_step
            .set_picks(&self.quick_picks(), self.pick_handler.clone());
    }

    fn quick_picks(&self) -> Vec<String> {
        let current = self.state.borrow().symbol.clone();
        super::state::quick_picks(&current, self.watchlist.as_ref())
    }

    fn start_run(self: &Rc<Self>) {
        if self.state.borrow().busy {
            return;
        }
        let symbol = {
            let state = self.state.borrow();
            normalize_symbol(&state.symbol).or_else(|| normalize_symbol(&self.config.symbol.text()))
        };
        let Some(symbol) = symbol else {
            self.set_error("Enter a plain symbol using letters, digits, '.', '-' or '_'.");
            self.go_symbol();
            return;
        };
        self.config.symbol.set_text(&symbol);
        self.run_history.symbol.set_text(&symbol);
        LAST_SYMBOL.with(|last| *last.borrow_mut() = symbol.clone());
        let mode = self.config.mode();
        let (model, ai) = if mode == ResearchMode::Cloud {
            self.config.ai.reload_if_clean();
            if self.config.ai.has_explicit_selection() {
                if let Err(error) = self.config.ai.save_now() {
                    self.set_error(&format!("Could not save AI settings: {error}"));
                    return;
                }
                let settings = self.config.ai.settings();
                let model = Some(settings.model.clone()).filter(|model| !model.trim().is_empty());
                (model, Some(settings))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        {
            let mut state = self.state.borrow_mut();
            if state.symbol != symbol {
                state.runs.clear();
            }
            state.symbol = symbol.clone();
            state.mode = mode;
            state.step = Step::Execution;
            state.busy = true;
            state.follow_active = true;
            state.active_run = None;
            state.selected_run = None;
            state.report = None;
            state.context = None;
            state.events.clear();
            state.status = format!("Starting {mode:?} research for {symbol}…");
            state.notices.clear();
        }
        self.report.set_report(None, None);
        self.history.clear();
        self.apply_step();
        let request = StartRequest {
            symbol: symbol.clone(),
            mode,
            model,
            ai,
            horizon_days: self.config.horizon.value_as_int().max(1) as u32,
            max_minutes: self.config.max_minutes.value_as_int().clamp(1, 30) as u64,
            web_search: mode == ResearchMode::Fixture || self.config.web_search(),
        };
        let sender = self.controller.command_sender();
        if let Err(error) = sender.try_send(Command::Start(request)) {
            self.set_error(&format!("Could not start research: {error}"));
            return;
        }
        let _ = sender.try_send(Command::LoadRuns(symbol));
    }

    fn cancel_run(&self) {
        if !self.state.borrow().busy {
            return;
        }
        let _ = self.controller.command_sender().try_send(Command::Cancel);
        self.state.borrow_mut().status = "Cancelling; saving the partial report…".to_string();
        self.execution.cancel.set_sensitive(false);
        self.render_status();
    }

    fn load_runs(&self) {
        let symbol = self.state.borrow().symbol.clone();
        let Some(symbol) = normalize_symbol(&symbol) else {
            self.state.borrow_mut().status = "Enter a valid symbol to load saved runs.".to_string();
            self.render_status();
            return;
        };
        let changed = {
            let mut state = self.state.borrow_mut();
            let changed = state.symbol != symbol;
            if changed {
                state.selected_run = None;
                state.report = None;
                state.context = None;
                state.events.clear();
                state.runs.clear();
            }
            state.symbol = symbol.clone();
            state.status = format!("Loading saved runs for {symbol}…");
            changed
        };
        if changed {
            self.report.set_report(None, None);
            self.history.clear();
        }
        self.run_history.symbol.set_text(&symbol);
        let _ = self
            .controller
            .command_sender()
            .try_send(Command::LoadRuns(symbol));
        self.render();
    }

    fn load_run(&self, run_id: String) {
        let symbol = self.state.borrow().symbol.clone();
        self.state.borrow_mut().selected_run = Some(run_id.clone());
        let _ = self
            .controller
            .command_sender()
            .try_send(Command::LoadRun { symbol, run_id });
        self.render_runs();
    }

    fn handle_event(self: &Rc<Self>, event: WorkerEvent) {
        match event {
            WorkerEvent::Notice(notice) => self.push_notice(notice),
            WorkerEvent::Error(error) => self.set_error(&error),
            WorkerEvent::Busy => {
                {
                    let mut state = self.state.borrow_mut();
                    state.busy = false;
                    state.active_run = None;
                    state.status = "Another research run is already active".to_string();
                }
                self.push_notice("Another research run is already active".to_string());
                self.render();
            }
            WorkerEvent::RunsLoaded { symbol, result } => {
                if symbol != self.state.borrow().symbol {
                    return;
                }
                match result {
                    Ok(runs) => {
                        let busy = {
                            let mut state = self.state.borrow_mut();
                            state.runs = runs;
                            if !state.busy {
                                state.status = format!("{} saved run(s)", state.runs.len());
                                let valid = state.selected_run.as_ref().is_some_and(|id| {
                                    state.runs.iter().any(|run| &run.run_id == id)
                                });
                                if !valid {
                                    state.selected_run =
                                        state.runs.first().map(|run| run.run_id.clone());
                                }
                            }
                            state.busy
                        };
                        if !busy {
                            self.render_runs();
                            self.render_status();
                        }
                    }
                    Err(error) => self.set_error(&error),
                }
            }
            WorkerEvent::RunLoaded(result) => match result {
                Ok(record) => self.show_record(record),
                Err(error) => self.set_error(&error),
            },
            WorkerEvent::Action(event) => self.handle_action(event),
            WorkerEvent::Finished(result) => {
                {
                    let mut state = self.state.borrow_mut();
                    state.busy = false;
                    state.active_run = None;
                }
                match result {
                    Ok(record) => self.finish_record(record),
                    Err(error) => self.set_error(&error),
                }
                self.render();
            }
        }
    }

    fn handle_action(&self, event: ResearchEvent) {
        let run_id = event.run_id.clone();
        let message = event.message.clone();
        let mut show = false;
        {
            let mut state = self.state.borrow_mut();
            if state.busy && state.active_run.is_none() {
                state.active_run = Some(run_id.clone());
                if state.follow_active {
                    state.selected_run = Some(run_id.clone());
                    state.events.clear();
                    show = true;
                }
            }
            if state.selected_run.as_deref() == Some(&run_id) {
                state.events.push(event.clone());
                show = true;
            }
            state.status = message;
        }
        if show {
            self.history.push_event(&event);
        }
        self.render_status();
        self.render_activity_summary();
    }

    fn finish_record(&self, record: RunRecord) {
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

    fn show_record(&self, record: RunRecord) {
        if record.context.symbol != self.state.borrow().symbol {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.selected_run = Some(record.context.run_id.clone());
            state.status = record
                .report
                .as_ref()
                .map(|report| format!("{} · {}", report.status.label(), report.rating.label()))
                .unwrap_or_else(|| "Run loaded".to_string());
            state.report = record.report.clone();
            state.context = Some(record.context.clone());
            state.events = record.events.clone();
            state.step = Step::Result;
        }
        super::state::set_displayed_run(Some(record.context.run_id.clone()));
        self.report
            .set_report(record.report.as_ref(), Some(&record.context));
        self.history.set_events(&record.events);
        self.apply_step();
    }

    fn push_notice(&self, notice: String) {
        let mut state = self.state.borrow_mut();
        if !state.notices.contains(&notice) {
            state.notices.push(notice);
            state.notices = state.notices.iter().rev().take(12).rev().cloned().collect();
        }
        drop(state);
        self.render_notices();
    }

    fn set_error(&self, error: &str) {
        {
            let mut state = self.state.borrow_mut();
            state.busy = false;
            state.active_run = None;
            state.status = error.to_string();
        }
        let step = self.state.borrow().step;
        let has_report = self.state.borrow().report.is_some();
        if step == Step::Symbol {
            self.symbol_step.show_error(error);
        } else if step == Step::Execution && !has_report {
            // A run that failed before producing a report returns to the run
            // choice so the configuration can be corrected.
            self.state.borrow_mut().step = Step::Choose;
            self.apply_step();
        }
        self.push_notice(error.to_string());
        self.render();
    }

    fn render(&self) {
        let (busy, has_report, fixture, symbol) = {
            let state = self.state.borrow();
            (
                state.busy,
                state.report.is_some(),
                state
                    .report
                    .as_ref()
                    .is_some_and(|report| super::helpers::is_fixture_model(&report.model)),
                state.symbol.clone(),
            )
        };
        self.config.set_busy(busy);
        self.new_research.set_sensitive(!busy);
        self.previous_runs
            .set_sensitive(!busy && !symbol.is_empty());
        let narrow = self.narrow.get();
        if busy {
            self.system_status
                .set_text(if narrow { "Active" } else { "Research active" });
            components::set_badge_tone(&self.system_status, Tone::Accent);
        } else if has_report && fixture {
            self.system_status.set_text(if narrow {
                "Invented data"
            } else {
                "Fixture result · invented data"
            });
            components::set_badge_tone(&self.system_status, Tone::Warning);
        } else if has_report {
            self.system_status
                .set_text(if narrow { "Report" } else { "Report loaded" });
            components::set_badge_tone(&self.system_status, Tone::Neutral);
        } else {
            self.system_status
                .set_text(if narrow { "Ready" } else { "System ready" });
            components::set_badge_tone(&self.system_status, Tone::Neutral);
        }
        self.render_runs();
        self.render_status();
        self.render_notices();
        self.render_activity_summary();
    }

    fn render_status(&self) {
        self.status.set_text(&self.state.borrow().status);
    }

    fn render_notices(&self) {
        let notices = self.state.borrow().notices.clone();
        self.config.set_notices(&notices);
    }

    fn render_runs(&self) {
        let state = self.state.borrow();
        self.run_history
            .set_runs(&state.runs, state.selected_run.as_deref());
    }

    fn render_activity_summary(&self) {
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

    pub fn close(&self) {
        self.config.flush();
        if self.state.borrow().busy {
            let _ = self.controller.command_sender().try_send(Command::Cancel);
        }
    }
}
