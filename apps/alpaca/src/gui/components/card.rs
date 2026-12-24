//! Surfaces: cards, notices, badges, and empty states.

use super::text::{classes, label, wrapped_text};
use gtk4::prelude::*;
use gtk4::{pango, Box as GtkBox, Label, Orientation};

/// Shared surface container.
pub(crate) fn card() -> GtkBox {
    let widget = GtkBox::new(Orientation::Vertical, 10);
    widget.add_css_class("ui-card");
    widget.set_hexpand(true);
    widget.set_halign(gtk4::Align::Fill);
    widget.set_valign(gtk4::Align::Start);
    widget
}

/// Card with one extra screen-specific class.
pub(crate) fn card_class(extra: &str) -> GtkBox {
    let widget = card();
    classes(&widget, extra);
    widget
}

/// Card with a heading row; returns the card and its body container.
pub(crate) fn card_with_header(title: &str, subtitle: Option<&str>) -> (GtkBox, GtkBox) {
    let widget = card();
    let body = GtkBox::new(Orientation::Vertical, 10);
    body.add_css_class("ui-card-body");
    body.set_hexpand(true);
    let header = GtkBox::new(Orientation::Horizontal, 10);
    header.set_hexpand(true);
    let title_label = label(title, "ui-card-title");
    title_label.set_hexpand(true);
    header.append(&title_label);
    if let Some(subtitle) = subtitle {
        let subtitle_label = label(subtitle, "ui-card-subtitle");
        subtitle_label.set_halign(gtk4::Align::End);
        subtitle_label.set_xalign(1.0);
        subtitle_label.set_ellipsize(pango::EllipsizeMode::End);
        subtitle_label.set_max_width_chars(48);
        subtitle_label.set_tooltip_text(Some(subtitle));
        header.append(&subtitle_label);
    }
    widget.append(&header);
    widget.append(&body);
    (widget, body)
}

/// Shared semantic tone for badges and notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Accent,
    Warning,
    Danger,
}

impl Tone {
    const ALL: [Self; 4] = [Self::Neutral, Self::Accent, Self::Warning, Self::Danger];

    fn badge_class(self) -> &'static str {
        match self {
            Self::Neutral => "ui-badge-neutral",
            Self::Accent => "ui-badge-accent",
            Self::Warning => "ui-badge-warning",
            Self::Danger => "ui-badge-danger",
        }
    }

    fn notice_class(self) -> Option<&'static str> {
        match self {
            Self::Neutral => None,
            Self::Accent => Some("ui-notice-accent"),
            Self::Warning => Some("ui-notice-warning"),
            Self::Danger => Some("ui-notice-error"),
        }
    }
}

/// Create a pill badge that follows the active theme.
pub(crate) fn badge(text: &str, tone: Tone, extra: &str) -> Label {
    let widget = label(text, "ui-badge");
    classes(&widget, extra);
    widget.set_halign(gtk4::Align::End);
    widget.set_xalign(1.0);
    set_badge_tone(&widget, tone);
    widget
}

/// Replace a badge's tone without accumulating classes.
pub(crate) fn set_badge_tone(widget: &Label, tone: Tone) {
    for candidate in Tone::ALL {
        widget.remove_css_class(candidate.badge_class());
    }
    widget.add_css_class(tone.badge_class());
}

/// Inline message surface. Errors use the shared danger treatment.
pub(crate) fn notice(text: &str, error: bool) -> GtkBox {
    let widget = card_class("ui-notice");
    let body = wrapped_text(text, "ui-notice-text");
    set_notice_tone(&body, if error { Tone::Danger } else { Tone::Neutral });
    widget.append(&body);
    if error {
        set_notice_tone(&widget, Tone::Danger);
    }
    widget
}

/// Replace a notice label's tone without accumulating classes.
pub(crate) fn set_notice_tone(widget: &impl IsA<gtk4::Widget>, tone: Tone) {
    for candidate in Tone::ALL {
        if let Some(class) = candidate.notice_class() {
            widget.remove_css_class(class);
        }
    }
    if let Some(class) = tone.notice_class() {
        widget.add_css_class(class);
    }
}

/// Centred placeholder used when a pane has no content.
pub(crate) fn empty_state(text: &str) -> Label {
    let widget = wrapped_text(text, "ui-empty");
    widget.set_max_width_chars(80);
    widget.set_vexpand(true);
    widget.set_valign(gtk4::Align::Center);
    widget
}

#[cfg(test)]
mod tests {
    use super::Tone;

    #[test]
    fn tones_map_to_distinct_badge_classes() {
        let classes = Tone::ALL.map(Tone::badge_class);
        assert!(classes.iter().all(|class| class.starts_with("ui-badge-")));
        assert_eq!(
            classes
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            classes.len()
        );
    }

    #[test]
    fn neutral_notices_have_no_tone_class() {
        assert_eq!(Tone::Neutral.notice_class(), None);
        assert_eq!(Tone::Danger.notice_class(), Some("ui-notice-error"));
    }
}
