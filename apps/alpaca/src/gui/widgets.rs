//! widgets.

use crate::gui::app::PANED_HANDLE_WIDTH;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{glib, DropDown, Image, Label, ListBox, ListBoxRow, Orientation, Paned, ToggleButton};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

/// Shared app-owned boolean control. The theme supplies the track, thumb, and
/// interaction states instead of relying on the platform's native switch.
pub(crate) fn switch() -> gtk4::Switch {
    let control = gtk4::Switch::new();
    control.add_css_class("custom-switch");
    control.set_valign(gtk4::Align::Center);
    control
}

/// Compact boolean used where a labelled check is clearer than a switch row.
pub(crate) fn check_button() -> gtk4::CheckButton {
    let control = gtk4::CheckButton::new();
    control.add_css_class("custom-check");
    control
}

const DROP_DOWN_SCROLL_HINT: &str = "Scroll to cycle options";
const SCROLL_STEP_DELTA: f64 = 1.0;
const SCROLL_COMMIT_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

thread_local! {
    static SCROLL_DEV_WIDGETS: RefCell<Vec<glib::WeakRef<gtk4::Widget>>> =
        const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
pub(crate) struct ScrollCycle {
    cancel: Rc<dyn Fn()>,
}

impl ScrollCycle {
    /// Cancel a pending commit and restore the committed visible selection.
    pub(crate) fn cancel(&self) {
        (self.cancel)();
    }
}

/// Handle a middle-click without also activating the widget's primary action.
pub(crate) fn on_middle_click(
    widget: &impl IsA<gtk4::Widget>,
    callback: impl Fn(f64, f64) + 'static,
) {
    let gesture = gtk4::GestureClick::new();
    gesture.set_button(2);
    gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
    gesture.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk4::EventSequenceState::Claimed);
        callback(x, y);
    });
    widget.add_controller(gesture);
}

/// Resolve a middle-click to a list row before GTK can select or activate it.
pub(crate) fn on_list_middle_click(list: &ListBox, callback: impl Fn(&ListBoxRow) + 'static) {
    let callback_list = list.clone();
    on_middle_click(list, move |_, y| {
        if let Some(row) = callback_list.row_at_y(y as i32) {
            callback(&row);
        }
    });
}

/// Preview a selection immediately, then commit its accumulated delta once
/// after a short pause. Mouse and keyboard input cancel the pending preview so
/// their own selection remains immediate and cannot be overwritten by a timer.
pub(crate) fn scroll_to_cycle(
    widget: &impl IsA<gtk4::Widget>,
    preview: impl Fn(f64) -> bool + 'static,
    commit: impl Fn(f64) + 'static,
) -> ScrollCycle {
    let weak = widget.as_ref().downgrade();
    let pending = Rc::new(StdCell::new(0.0));
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let preview = Rc::new(preview);
    let commit = Rc::new(commit);
    let cancel = {
        let pending = pending.clone();
        let timer = timer.clone();
        let preview = preview.clone();
        Rc::new(move || {
            if let Some(source) = timer.borrow_mut().take() {
                source.remove();
            }
            if pending.replace(0.0) != 0.0 {
                preview(0.0);
            }
        })
    };
    let handle = ScrollCycle {
        cancel: cancel.clone(),
    };
    if super::dev_actions::enabled() {
        SCROLL_DEV_WIDGETS.with(|slot| slot.borrow_mut().push(weak.clone()));
    }

    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let cancel_scroll = cancel.clone();
    scroll.connect_scroll(move |_, _, dy| {
        let Some(widget) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if !widget.is_sensitive() {
            cancel_scroll();
            return glib::Propagation::Proceed;
        }
        if dy == 0.0 || !dy.is_finite() {
            return glib::Propagation::Proceed;
        }
        if let Some(source) = timer.borrow_mut().take() {
            source.remove();
        }
        pending.set(pending.get() + dy);
        if !preview(pending.get()) {
            pending.set(0.0);
            return glib::Propagation::Stop;
        }
        let weak = weak.clone();
        let pending = pending.clone();
        let done_timer = timer.clone();
        let preview = preview.clone();
        let commit = commit.clone();
        let source = glib::timeout_add_local_once(SCROLL_COMMIT_DELAY, move || {
            *done_timer.borrow_mut() = None;
            let delta = pending.replace(0.0);
            if delta.abs() < SCROLL_STEP_DELTA {
                if delta != 0.0 {
                    preview(0.0);
                }
                return;
            }
            if let Some(widget) = weak.upgrade() {
                if widget.is_sensitive() {
                    commit(delta);
                } else {
                    preview(0.0);
                }
            }
        });
        *timer.borrow_mut() = Some(source);
        glib::Propagation::Stop
    });
    widget.add_controller(scroll);

    // Capture input at the window so clicking any other control also restores
    // the committed value before that control's handlers read it.
    let wired_root: Rc<RefCell<Option<glib::WeakRef<gtk4::Window>>>> = Rc::new(RefCell::new(None));
    let install = Rc::new(move |widget: &gtk4::Widget| {
        let Some(root) = widget
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
        else {
            return;
        };
        if wired_root
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|current| current == root)
        {
            return;
        }
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let cancel_click = cancel.clone();
        click.connect_pressed(move |_, _, _, _| cancel_click());
        root.add_controller(click);
        let key = gtk4::EventControllerKey::new();
        key.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let cancel_key = cancel.clone();
        key.connect_key_pressed(move |_, _, _, _| {
            cancel_key();
            glib::Propagation::Proceed
        });
        root.add_controller(key);
        *wired_root.borrow_mut() = Some(root.downgrade());
    });
    let install_realize = install.clone();
    widget.connect_realize(move |widget| install_realize(widget.as_ref()));
    if widget.is_realized() {
        install(widget.as_ref());
    }
    handle
}

fn collect_labels(widget: &gtk4::Widget, labels: &mut Vec<String>) {
    if let Ok(label) = widget.clone().downcast::<Label>() {
        labels.push(label.text().to_string());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        collect_labels(&current, labels);
        child = current.next_sibling();
    }
}

/// Developer-only view of the visible controls, distinct from committed state.
pub(crate) fn scroll_dev_status() -> serde_json::Value {
    let mut status = serde_json::Map::new();
    SCROLL_DEV_WIDGETS.with(|slot| {
        slot.borrow_mut().retain(|weak| {
            let Some(widget) = weak.upgrade() else {
                return false;
            };
            let name = widget.widget_name();
            if name.is_empty() {
                return true;
            }
            let mut labels = Vec::new();
            collect_labels(&widget, &mut labels);
            let mut value = serde_json::json!({
                "labels": labels,
                "sensitive": widget.is_sensitive(),
            });
            if let Ok(dropdown) = widget.clone().downcast::<DropDown>() {
                value["selected"] = serde_json::json!(dropdown.selected());
            }
            status.insert(name.to_string(), value);
            true
        });
    });
    serde_json::Value::Object(status)
}

/// App-styled dropdown whose closed button cycles when the pointer scrolls.
pub(crate) fn custom_drop_down(labels: &[&str]) -> DropDown {
    style_drop_down(&DropDown::from_strings(labels))
}

fn set_drop_down_preview(dropdown: &DropDown, selected: u32, previewing: &StdCell<bool>) {
    previewing.set(true);
    dropdown.set_selected(selected);
    previewing.set(false);
}

/// Apply the shared dropdown style and scroll behavior to a model-backed dropdown.
pub(crate) fn style_drop_down(dropdown: &DropDown) -> DropDown {
    if dropdown.has_css_class("custom-dropdown") {
        return dropdown.clone();
    }
    dropdown.add_css_class("custom-dropdown");
    let committed = Rc::new(StdCell::new(dropdown.selected()));
    let previewing = Rc::new(StdCell::new(false));
    let cycle_slot: Rc<RefCell<Option<ScrollCycle>>> = Rc::new(RefCell::new(None));
    {
        let committed = committed.clone();
        let previewing = previewing.clone();
        let cycle_slot = cycle_slot.clone();
        // This handler is installed before callers connect their own callbacks.
        // Stopping only preview emissions keeps set_selected as the repaint path
        // without running persistence or request-producing selection handlers.
        dropdown.connect_selected_notify(move |dropdown| {
            if previewing.get() {
                glib::signal_stop_emission_by_name(dropdown, "notify::selected");
            } else {
                committed.set(dropdown.selected());
                if let Some(cycle) = cycle_slot.borrow().as_ref() {
                    cycle.cancel();
                }
            }
        });
    }
    {
        let weak = dropdown.downgrade();
        let committed = committed.clone();
        let previewing = previewing.clone();
        let preview_committed = committed.clone();
        let preview_previewing = previewing.clone();
        let preview = move |delta: f64| {
            let Some(dropdown) = weak.upgrade() else {
                return false;
            };
            let Some(model) = dropdown.model() else {
                return false;
            };
            let len = model.n_items() as usize;
            if len == 0 {
                return false;
            }
            let current = preview_committed.get() as usize;
            let next = cycle_index(current, len, delta).unwrap_or(current);
            set_drop_down_preview(&dropdown, next as u32, &preview_previewing);
            true
        };
        let weak = dropdown.downgrade();
        let commit = move |delta: f64| {
            let Some(dropdown) = weak.upgrade() else {
                return;
            };
            let Some(model) = dropdown.model() else {
                return;
            };
            let current = committed.get() as usize;
            let Some(next) = cycle_index(current, model.n_items() as usize, delta) else {
                return;
            };
            if next == current {
                set_drop_down_preview(&dropdown, current as u32, &previewing);
                return;
            }
            set_drop_down_preview(&dropdown, next as u32, &previewing);
            committed.set(next as u32);
            // The visible property already has its final value, so emit the one
            // committed notification explicitly rather than replaying previews.
            dropdown.notify("selected");
        };
        *cycle_slot.borrow_mut() = Some(scroll_to_cycle(dropdown, preview, commit));
    }
    dropdown.connect_realize(|dropdown| {
        let tooltip = dropdown
            .tooltip_text()
            .map(|text| text.to_string())
            .unwrap_or_default();
        if tooltip.contains(DROP_DOWN_SCROLL_HINT) {
            return;
        }
        let tooltip = if tooltip.trim().is_empty() {
            DROP_DOWN_SCROLL_HINT.to_string()
        } else {
            format!(
                "{tooltip}
{DROP_DOWN_SCROLL_HINT}"
            )
        };
        dropdown.set_tooltip_text(Some(&tooltip));
    });
    dropdown.clone()
}

/// Cycle a tab selection after a short scroll burst.
///
/// The accumulated delta is committed once the pointer pauses, so intermediate
/// selections do not trigger page switches or lazy data requests. Clicking or
/// pressing a key cancels a pending commit in favor of the direct input.
pub(crate) fn scroll_to_tabs(widget: &impl IsA<gtk4::Widget>, select: impl Fn(f64) + 'static) {
    let weak = widget.as_ref().downgrade();
    let pending = Rc::new(StdCell::new(0.0));
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let select = Rc::new(select);
    let cancel = {
        let pending = pending.clone();
        let timer = timer.clone();
        Rc::new(move || {
            if let Some(source) = timer.borrow_mut().take() {
                source.remove();
            }
            pending.set(0.0);
        })
    };

    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    let cancel_scroll = cancel.clone();
    scroll.connect_scroll(move |_, _, dy| {
        if dy == 0.0 || !dy.is_finite() {
            return glib::Propagation::Proceed;
        }
        let Some(widget) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        if !widget.is_sensitive() {
            cancel_scroll();
            return glib::Propagation::Proceed;
        }
        if let Some(source) = timer.borrow_mut().take() {
            source.remove();
        }
        let total = pending.get() + dy;
        if !total.is_finite() {
            pending.set(0.0);
            return glib::Propagation::Stop;
        }
        pending.set(total);

        let weak = weak.clone();
        let pending = pending.clone();
        let done_timer = timer.clone();
        let done_select = select.clone();
        let source = glib::timeout_add_local_once(SCROLL_COMMIT_DELAY, move || {
            *done_timer.borrow_mut() = None;
            let total = pending.replace(0.0);
            let steps = total.trunc();
            if steps.abs() < SCROLL_STEP_DELTA {
                pending.set(total);
                return;
            }
            // Keep a fractional trackpad delta for the next burst.
            pending.set(total - steps);
            if weak.upgrade().is_some_and(|widget| widget.is_sensitive()) {
                done_select(steps);
            }
        });
        *timer.borrow_mut() = Some(source);
        glib::Propagation::Stop
    });
    widget.add_controller(scroll);

    // Capture direct input at the window so a click or key anywhere wins over
    // an older pending wheel commit, matching the dropdown scroll behavior.
    let wired_root: Rc<RefCell<Option<glib::WeakRef<gtk4::Window>>>> = Rc::new(RefCell::new(None));
    let install = Rc::new(move |widget: &gtk4::Widget| {
        let Some(root) = widget
            .root()
            .and_then(|root| root.downcast::<gtk4::Window>().ok())
        else {
            return;
        };
        if wired_root
            .borrow()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|current| current == root)
        {
            return;
        }
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let cancel_click = cancel.clone();
        click.connect_pressed(move |_, _, _, _| cancel_click());
        root.add_controller(click);
        let key = gtk4::EventControllerKey::new();
        key.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let cancel_key = cancel.clone();
        key.connect_key_pressed(move |_, _, _, _| {
            cancel_key();
            glib::Propagation::Proceed
        });
        root.add_controller(key);
        *wired_root.borrow_mut() = Some(root.downgrade());
    });
    let install_realize = install.clone();
    widget.connect_realize(move |widget| install_realize(widget.as_ref()));
    if widget.is_realized() {
        install(widget.as_ref());
    }
}

/// Return the next wrapping index for a vertical scroll delta.
pub(crate) fn cycle_index(current: usize, len: usize, delta: f64) -> Option<usize> {
    if len == 0 || !delta.is_finite() {
        return None;
    }
    let steps = delta.abs().trunc() as usize;
    if steps == 0 {
        return None;
    }
    if current >= len {
        let offset = (steps - 1) % len;
        return Some(if delta > 0.0 {
            offset
        } else {
            len - 1 - offset
        });
    }
    let offset = steps % len;
    Some(if delta > 0.0 {
        (current + offset) % len
    } else {
        (current + len - offset) % len
    })
}

/// Compact labeled ASC/DESC toggle shared by sorting surfaces.
pub(crate) fn direction_toggle(descending: bool) -> ToggleButton {
    let button = ToggleButton::new();
    button.add_css_class("custom-direction-toggle");
    button.set_tooltip_text(Some("Toggle ascending/descending order"));
    button.connect_toggled(update_direction_toggle);
    set_direction_toggle(&button, descending);
    button
}

pub(crate) fn set_direction_toggle(button: &ToggleButton, descending: bool) {
    if button.is_active() != descending {
        button.set_active(descending);
    }
    update_direction_toggle(button);
}

fn update_direction_toggle(button: &ToggleButton) {
    button.set_label(if button.is_active() { "DESC" } else { "ASC" });
}

pub(crate) fn stat(label: &str) -> (gtk4::Box, Label) {
    let container = gtk4::Box::new(Orientation::Vertical, 1);
    container.add_css_class("stat");
    let name = Label::new(Some(label));
    name.add_css_class("stat-label");
    name.set_xalign(0.0);
    let value = Label::new(Some("—"));
    value.add_css_class("stat-value");
    value.set_xalign(0.0);
    value.set_ellipsize(pango::EllipsizeMode::End);
    container.append(&name);
    container.append(&value);
    (container, value)
}

pub(crate) fn reorder_symbols(order: &mut Vec<String>, from: &str, to: &str) -> bool {
    let Some(from_index) = order.iter().position(|value| value == from) else {
        return false;
    };
    let Some(to_index) = order.iter().position(|value| value == to) else {
        return false;
    };
    if from_index == to_index {
        return false;
    }
    let item = order.remove(from_index);
    let insert = if from_index < to_index {
        to_index - 1
    } else {
        to_index
    };
    order.insert(insert, item);
    true
}

pub(crate) fn animate_pane_width(
    paned: &Paned,
    token: &Rc<StdCell<u64>>,
    from_width: i32,
    to_width: i32,
    done: impl FnOnce() + 'static,
) {
    let id = token.get().wrapping_add(1);
    token.set(id);
    let paned = paned.clone();
    let token = token.clone();
    let start = std::time::Instant::now();
    let duration = std::time::Duration::from_millis(170);
    let mut done = Some(done);
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if token.get() != id {
            return glib::ControlFlow::Break;
        }
        let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let width = from_width + ((to_width - from_width) as f64 * eased).round() as i32;
        let base = (paned.width() - PANED_HANDLE_WIDTH).max(0);
        paned.set_position((base - width).max(0));
        if progress >= 1.0 {
            if let Some(done) = done.take() {
                done();
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

pub(crate) fn animate_paned_position(
    paned: &Paned,
    token: &Rc<StdCell<u64>>,
    from: i32,
    to: i32,
    done: impl FnOnce() + 'static,
) {
    let id = token.get().wrapping_add(1);
    token.set(id);
    let paned = paned.clone();
    let token = token.clone();
    let start = std::time::Instant::now();
    let duration = std::time::Duration::from_millis(170);
    let mut done = Some(done);
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if token.get() != id {
            return glib::ControlFlow::Break;
        }
        let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let position = from + ((to - from) as f64 * eased).round() as i32;
        paned.set_position(position);
        if progress >= 1.0 {
            if let Some(done) = done.take() {
                done();
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

pub(crate) fn rail_button(icon: &str, tooltip: &str) -> ToggleButton {
    let button = ToggleButton::new();
    button.add_css_class("rail-button");
    let image = Image::from_icon_name(icon);
    crate::gui::ui_scale::pixel_size(&image, 18);
    button.set_child(Some(&image));
    button.set_tooltip_text(Some(tooltip));
    button.set_active(false);
    button
}

#[cfg(test)]
mod tests {
    use super::cycle_index;

    #[test]
    fn scrolling_cycles_and_wraps_in_both_directions() {
        assert_eq!(cycle_index(0, 3, 1.0), Some(1));
        assert_eq!(cycle_index(2, 3, 1.0), Some(0));
        assert_eq!(cycle_index(0, 3, -1.0), Some(2));
        assert_eq!(cycle_index(2, 3, -1.0), Some(1));
        assert_eq!(cycle_index(0, 1, 1.0), Some(0));
    }

    #[test]
    fn scrolling_handles_empty_invalid_and_stationary_input() {
        assert_eq!(cycle_index(0, 0, 1.0), None);
        assert_eq!(cycle_index(0, 3, 0.0), None);
        assert_eq!(cycle_index(0, 3, f64::NAN), None);
        assert_eq!(cycle_index(0, 3, f64::INFINITY), None);
        assert_eq!(cycle_index(99, 3, 1.0), Some(0));
        assert_eq!(cycle_index(99, 3, -1.0), Some(2));
        assert_eq!(cycle_index(0, 3, 0.99), None);
        assert_eq!(cycle_index(0, 3, -0.99), None);
    }

    #[test]
    fn accumulated_deltas_commit_the_final_wrapped_position() {
        assert_eq!(cycle_index(0, 8, 12.0), Some(4));
        assert_eq!(cycle_index(4, 8, -12.0), Some(0));
        assert_eq!(cycle_index(0, 3, 3.0), Some(0));
        assert_eq!(cycle_index(0, 3, -4.0), Some(2));
        assert_eq!(cycle_index(2, 3, 1.9), Some(0));
        assert_eq!(cycle_index(99, 3, 5.0), Some(1));
        assert_eq!(cycle_index(99, 3, -5.0), Some(1));
        assert!(cycle_index(0, 3, f64::MAX).is_some());
    }
}
