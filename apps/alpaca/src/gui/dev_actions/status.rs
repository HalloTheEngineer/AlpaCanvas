//! The \`dev-status\` document: the tab set, then each feature's slice.

use super::registry::{self, StatusContext};
use crate::gui::tabs;
pub(super) fn build(context: &StatusContext) -> serde_json::Value {
    let features = registry::features();
    let mut status = tabs::tab_status();
    if let Some(map) = status.as_object_mut() {
        map.insert(
            "features".to_string(),
            serde_json::json!(features
                .iter()
                .map(|feature| feature.id)
                .collect::<Vec<_>>()),
        );
        for feature in features {
            let Some(collect) = feature.status else {
                continue;
            };
            for (key, value) in collect(context) {
                map.insert(key.to_string(), value);
            }
        }
    }
    status
}
