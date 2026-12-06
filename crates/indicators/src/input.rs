//! Persisted values for script indicator inputs.

use serde::{Deserialize, Serialize};

/// A typed value stored for one script input.
///
/// The script defines the input's type and bounds; this type only carries the
/// persisted value so configuration and the GUI stay independent of the
/// evaluator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScriptInputValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Source(String),
}
