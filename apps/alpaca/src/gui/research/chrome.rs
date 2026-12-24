//! Research page chrome: heading, connected stepper, and status line.

use super::state::Step;
use crate::gui::components::{self, Tone};
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Button, Label, Orientation, Separator};

pub(super) struct Chrome {
    pub header: GtkBox,
    pub steps: GtkBox,
    pub status: Label,
    pub system_status: Label,
    pub buttons: Vec<Button>,
    labels: Vec<Label>,
    links: Vec<Separator>,
}

impl Chrome {
    pub fn new() -> Self {
        let header = GtkBox::new(Orientation::Horizontal, 10);
        let titles = GtkBox::new(Orientation::Vertical, 2);
        titles.set_hexpand(true);
        let title = Label::new(Some("Research"));
        title.add_css_class("research-heading");
        title.set_xalign(0.0);
        titles.append(&title);
        let subtitle = Label::new(Some(
            "Choose a stock, open a previous run or start a new one, then read the evidence-backed result.",
        ));
        subtitle.add_css_class("dim-label");
        subtitle.set_xalign(0.0);
        subtitle.set_wrap(true);
        titles.append(&subtitle);
        header.append(&titles);
        let system_status = components::badge("Ready", Tone::Neutral, "research-system-status");
        system_status.set_valign(Align::Center);
        header.append(&system_status);

        let steps = GtkBox::new(Orientation::Horizontal, 4);
        steps.add_css_class("research-steps");
        let mut buttons = Vec::new();
        let mut labels = Vec::new();
        let mut links = Vec::new();
        for (index, step) in [Step::Symbol, Step::Choose, Step::Execution, Step::Result]
            .into_iter()
            .enumerate()
        {
            if index > 0 {
                let link = Separator::new(Orientation::Horizontal);
                link.add_css_class("research-step-link");
                link.set_hexpand(true);
                link.set_valign(Align::Center);
                steps.append(&link);
                links.push(link);
            }
            let button = Button::new();
            button.add_css_class("research-step");
            button.set_tooltip_text(Some(&format!("Step {}: {}", index + 1, step.label())));
            let label = Label::new(Some(&format!("{} {}", index + 1, step.label())));
            label.add_css_class("research-step-text");
            button.set_child(Some(&label));
            steps.append(&button);
            buttons.push(button);
            labels.push(label);
        }

        let status = components::label("Choose a symbol to begin research.", "ui-status");
        status.add_css_class("ui-status-strong");
        status.set_wrap(true);

        Self {
            header,
            steps,
            status,
            system_status,
            buttons,
            labels,
            links,
        }
    }

    /// Paint the stepper. Completed steps stay clickable; future steps are
    /// disabled, and the execution step is never a navigation target.
    pub fn apply(&self, step: Step, symbol: &str, has_report: bool) {
        let current = step.index();
        for (index, (button, label)) in self.buttons.iter().zip(&self.labels).enumerate() {
            button.remove_css_class("research-step-active");
            button.remove_css_class("research-step-done");
            let enabled = match index {
                0 => true,
                1 => !symbol.is_empty(),
                2 => false,
                _ => has_report,
            };
            button.set_sensitive(enabled);
            let active = index == current;
            let done = index < current;
            if active {
                button.add_css_class("research-step-active");
            } else if done {
                button.add_css_class("research-step-done");
            }
            let name = [Step::Symbol, Step::Choose, Step::Execution, Step::Result][index].label();
            let text = if active && !symbol.is_empty() && index < 2 {
                format!("{} {} · {}", index + 1, name, symbol)
            } else {
                format!("{} {}", index + 1, name)
            };
            label.set_text(&text);
        }
        for (index, link) in self.links.iter().enumerate() {
            if index < current {
                link.add_css_class("research-step-link-done");
            } else {
                link.remove_css_class("research-step-link-done");
            }
        }
    }
}
