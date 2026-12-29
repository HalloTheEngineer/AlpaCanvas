//! Developer controls for shared scroll animation.

use super::{string_action, with_handles};
use crate::gui::{persist::persist, scroll_motion};

pub(super) fn register(app: &gtk4::Application) {
    string_action(app, "dev-set-scroll-motion", |value| {
        let enabled = !matches!(value.trim(), "off" | "false" | "0");
        with_handles(|handles| {
            let changed = {
                let mut state = handles.state.borrow_mut();
                if state.settings.motion.scroll == enabled {
                    false
                } else {
                    state.settings.motion.scroll = enabled;
                    true
                }
            };
            scroll_motion::set_enabled(enabled);
            if changed {
                persist(&handles.options, &handles.state);
            }
        });
    });
}
