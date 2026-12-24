//! Responsive layout adjustments for the research panel.

use super::ResearchPanel;
use gtk4::prelude::*;

impl ResearchPanel {
    pub(super) fn update_layout(&self) {
        let width = self.root.width();
        if width <= 0 || width == self.last_width.get() {
            return;
        }
        self.last_width.set(width);
        let narrow = width < 1_100;
        if narrow == self.narrow.get() {
            return;
        }
        self.narrow.set(narrow);
        self.choose_columns.set_orientation(if narrow {
            gtk4::Orientation::Vertical
        } else {
            gtk4::Orientation::Horizontal
        });
        self.render();
    }
}
