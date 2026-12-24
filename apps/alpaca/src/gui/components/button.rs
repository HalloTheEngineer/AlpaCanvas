//! Button and action primitives.
//!
//! Tones map to the theme's own style classes so colours stay in `theme.css`;
//! the shared `ui-button` marker is only used for diagnostics and overrides.

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Orientation};

/// Visual weight of a button action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonTone {
    /// Confirms the main action on a surface.
    Primary,
    /// Neutral action; matches the default button appearance.
    Secondary,
    /// Low-emphasis action such as an icon control or dismissal.
    Ghost,
    /// Action that discards work or data.
    Danger,
}

impl ButtonTone {
    fn class(self) -> &'static str {
        match self {
            Self::Primary => "ui-button-primary",
            Self::Secondary => "ui-button-secondary",
            Self::Ghost => "ui-button-ghost",
            Self::Danger => "ui-button-danger",
        }
    }

    /// GTK style class that supplies the colour for this tone.
    fn style_class(self) -> Option<&'static str> {
        match self {
            Self::Primary => Some("suggested-action"),
            Self::Secondary => None,
            Self::Ghost => Some("flat"),
            Self::Danger => Some("destructive-action"),
        }
    }
}

/// Text button with a consistent tone.
pub(crate) fn button(text: &str, tone: ButtonTone) -> Button {
    let widget = Button::with_label(text);
    widget.add_css_class("ui-button");
    // Text buttons own the shared shape; icon buttons keep the theme's square
    // padding so header and toolbar icons do not grow.
    widget.add_css_class("ui-button-text");
    widget.add_css_class(tone.class());
    if let Some(class) = tone.style_class() {
        widget.add_css_class(class);
    }
    widget
}

/// Icon-only button with a tooltip and an accessible label.
pub(crate) fn icon_button(icon: &str, tooltip: &str) -> Button {
    let widget = Button::from_icon_name(icon);
    widget.add_css_class("ui-button");
    widget.add_css_class(ButtonTone::Ghost.class());
    widget.add_css_class("flat");
    widget.set_tooltip_text(Some(tooltip));
    widget
}

/// Right-aligned action container for dialogs and forms.
pub(crate) fn action_row() -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.add_css_class("ui-actions");
    row.set_halign(Align::End);
    row
}

#[cfg(test)]
mod tests {
    use super::ButtonTone;
    use std::collections::BTreeSet;

    #[test]
    fn tones_map_to_distinct_classes() {
        let classes = [
            ButtonTone::Primary,
            ButtonTone::Secondary,
            ButtonTone::Ghost,
            ButtonTone::Danger,
        ]
        .map(ButtonTone::class);
        assert_eq!(classes.iter().collect::<BTreeSet<_>>().len(), classes.len());
        assert!(classes.iter().all(|class| class.starts_with("ui-button-")));
    }

    #[test]
    fn only_primary_and_danger_use_coloured_style_classes() {
        assert_eq!(ButtonTone::Primary.style_class(), Some("suggested-action"));
        assert_eq!(ButtonTone::Danger.style_class(), Some("destructive-action"));
        assert_eq!(ButtonTone::Secondary.style_class(), None);
        assert_eq!(ButtonTone::Ghost.style_class(), Some("flat"));
    }
}
