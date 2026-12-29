//! Mouse-wheel cycling for the workspace tab strip.

use super::TabHost;
use std::rc::Rc;

use crate::gui::widgets::cycle_index;

impl TabHost {
    pub(super) fn mount_scroll(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.strip.connect_scroll(move |delta| {
            let Some(host) = weak.upgrade() else {
                return;
            };
            let (current, len) = {
                let set = host.set.borrow();
                (set.active_index(), set.len())
            };
            if let Some(next) = cycle_index(current, len, delta) {
                host.activate_index(next);
            }
        });
    }
}
