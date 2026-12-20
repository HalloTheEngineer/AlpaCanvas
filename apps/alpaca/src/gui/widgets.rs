//! widgets.

use super::*;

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

/// Centre `child` as a content-sized column. Labels wrap and ellipsize at
/// their own limits, so the column keeps a readable width instead of stretching
/// edge to edge on a wide window.
pub(crate) fn centered(child: &impl IsA<gtk4::Widget>) -> gtk4::Box {
    let outer = gtk4::Box::new(Orientation::Vertical, 0);
    outer.set_hexpand(true);
    outer.set_halign(gtk4::Align::Fill);
    let inner = gtk4::Box::new(Orientation::Vertical, 0);
    inner.set_halign(gtk4::Align::Center);
    inner.set_hexpand(false);
    inner.append(child);
    outer.append(&inner);
    outer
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
