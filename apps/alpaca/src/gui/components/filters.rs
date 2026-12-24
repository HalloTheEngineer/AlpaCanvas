//! Filter bars.

use gtk4::prelude::*;
use gtk4::{FlowBox, SelectionMode};

/// Reflowing filter bar that never forces horizontal scrolling.
pub(crate) fn filter_bar(max_columns: u32) -> FlowBox {
    let bar = FlowBox::new();
    bar.add_css_class("ui-filter-bar");
    bar.set_selection_mode(SelectionMode::None);
    bar.set_min_children_per_line(1);
    bar.set_max_children_per_line(max_columns);
    bar.set_column_spacing(8);
    bar.set_row_spacing(8);
    bar
}
