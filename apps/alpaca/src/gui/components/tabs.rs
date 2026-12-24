//! Segmented tab and toggle groups.

use super::text::classes;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Orientation, ToggleButton};

/// A grouped set of toggle buttons sharing one selection.
pub(crate) struct Tabs {
    pub container: GtkBox,
    pub buttons: Vec<ToggleButton>,
}

/// Build a segmented control. Buttons after the first join the first one's
/// group, so exactly one stays active.
///
/// `expand` stretches the buttons across the container, which suits page tabs;
/// compact toolbars leave it false.
pub(crate) fn segmented(
    labels: &[&str],
    container_class: &str,
    button_class: &str,
    expand: bool,
) -> Tabs {
    let container = GtkBox::new(Orientation::Horizontal, if expand { 2 } else { 0 });
    classes(&container, container_class);
    let mut buttons: Vec<ToggleButton> = Vec::with_capacity(labels.len());
    for label in labels {
        let button = ToggleButton::with_label(label);
        classes(&button, button_class);
        button.set_hexpand(expand);
        if let Some(first) = buttons.first() {
            button.set_group(Some(first));
        }
        container.append(&button);
        buttons.push(button);
    }
    Tabs { container, buttons }
}
