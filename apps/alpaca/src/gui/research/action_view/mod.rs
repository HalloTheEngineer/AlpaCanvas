//! OpenCode-style execution log for a research run.

mod model;
mod view;

pub(crate) use model::status_json;
pub(crate) use view::{open, sample_events};
