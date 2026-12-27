//! Read-only agent research panel and its dedicated worker.

mod action_view;
mod chrome;
mod config;
mod controller;
mod decision;
mod evidence;
mod fair_value;
mod forecast;
mod helpers;
mod history;
mod narrative;
mod panel;
mod price_model;
mod report;
mod report_text;
mod run_history;
mod scoring;
mod state;
mod steps;

pub(crate) use controller::{Command, ResearchController, StartRequest, WorkerEvent};
pub(crate) use forecast::{AnalystTargets, HistoryPoint};
pub(crate) use history::ActivityHistory;
pub(crate) use panel::{
    dev_citation, dev_citation_focus, dev_config, dev_debate, dev_earnings, dev_events,
    dev_fair_value, dev_forecast_history, dev_load, dev_open, dev_overlay, dev_scroll, dev_start,
    dev_status, dev_step, dev_tab, ResearchPanel,
};
pub(crate) use report::ReportView;
pub(crate) use state::protected_run;
