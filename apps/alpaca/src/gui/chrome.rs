//! Shared window chrome: borderless dialogs, custom titlebars, and resize edges.

use super::theme;

use gtk4::gdk::prelude::ToplevelExt;
use gtk4::gio::prelude::ListModelExt;
use gtk4::prelude::*;
use gtk4::{
    pango, ApplicationWindow, Box as GtkBox, Button, Image, Label, Orientation, Window,
    WindowHandle,
};

pub(super) fn borderless() -> bool {
    std::env::var("ALPA_NATIVE_DECORATIONS")
        .map(|value| value != "1")
        .unwrap_or(true)
}

/// Keep a dialog's default size inside the monitor that holds the parent.
///
/// A wide table such as the screener needs more room than a small laptop
/// offers. Clamping the requested size keeps the window on-screen; the dialog
/// stays resizable and its content scrolls.
fn clamp_to_monitor(parent: &Window, width: i32, height: i32) -> (i32, i32) {
    if width <= 0 && height <= 0 {
        return (width, height);
    }
    let display = gtk4::prelude::WidgetExt::display(parent);
    let monitor = parent
        .surface()
        .and_then(|surface| display.monitor_at_surface(&surface))
        .or_else(|| {
            display
                .monitors()
                .item(0)
                .and_downcast::<gtk4::gdk::Monitor>()
        });
    let Some(monitor) = monitor else {
        return (width, height);
    };
    let geometry = monitor.geometry();
    clamp_size((geometry.width(), geometry.height()), width, height)
}

pub(super) fn scaled_size(parent: &Window, width: i32, height: i32) -> (i32, i32) {
    clamp_to_monitor(parent, theme::scaled_px(width), theme::scaled_px(height))
}

/// Clamp a requested size to an available area, leaving room for panels,
/// window buttons, and a margin around the dialog.
fn clamp_size(available: (i32, i32), width: i32, height: i32) -> (i32, i32) {
    let max_width = (available.0 - 48).max(320);
    let max_height = (available.1 - 72).max(240);
    let width = if width > 0 {
        width.min(max_width)
    } else {
        width
    };
    let height = if height > 0 {
        height.min(max_height)
    } else {
        height
    };
    (width, height)
}

/// True while a text field owns the keyboard.
pub(super) fn blur_text_input(window: &Window) -> bool {
    let Some(focus) = GtkWindowExt::focus(window) else {
        return false;
    };
    if !focus.is::<gtk4::Editable>() {
        return false;
    }
    GtkWindowExt::set_focus(window, None::<&gtk4::Widget>);
    true
}

/// Drop text focus when a press lands outside the focused field.
fn blur_on_outside_click(window: &Window, x: f64, y: f64) {
    let Some(focus) = GtkWindowExt::focus(window) else {
        return;
    };
    if !focus.is::<gtk4::Editable>() {
        return;
    }
    let inside = window
        .pick(x, y, gtk4::PickFlags::DEFAULT)
        .is_some_and(|target| target == focus || target.is_ancestor(&focus));
    if !inside {
        GtkWindowExt::set_focus(window, None::<&gtk4::Widget>);
    }
}

/// Clicking any non-input area releases the field, in windows and dialogs alike.
pub(super) fn install_focus_release(window: &Window) {
    let clicks = gtk4::GestureClick::new();
    clicks.set_propagation_phase(gtk4::PropagationPhase::Capture);
    clicks.set_button(0);
    let target = window.clone();
    clicks.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk4::EventSequenceState::Denied);
        blur_on_outside_click(&target, x, y);
    });
    window.add_controller(clicks);
}

pub(super) fn window_control(label: &str, tooltip: &str) -> Button {
    let button = Button::with_label(label);
    button.add_css_class("window-control");
    button.set_tooltip_text(Some(tooltip));
    button
}

#[derive(Clone)]
pub(super) struct DialogWindow {
    pub window: Window,
    pub content: GtkBox,
    close_button: Option<Button>,
    escape_closes: std::rc::Rc<std::cell::Cell<bool>>,
}

impl DialogWindow {
    pub fn set_close_enabled(&self, enabled: bool) {
        self.window.set_deletable(enabled);
        if let Some(button) = &self.close_button {
            button.set_sensitive(enabled);
        }
    }

    /// Opt out of the shared Escape handler when a dialog gives Escape a
    /// different meaning, such as reverting an edit or cancelling a capture.
    pub fn set_escape_closes(&self, enabled: bool) {
        self.escape_closes.set(enabled);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dialog(
    parent: &ApplicationWindow,
    title: &str,
    width: i32,
    height: i32,
    resizable: bool,
    modal: bool,
    destroy_with_parent: bool,
) -> DialogWindow {
    dialog_window(
        parent.upcast_ref(),
        title,
        width,
        height,
        resizable,
        modal,
        destroy_with_parent,
    )
}

/// Dialog for a non-application parent, such as another dialog.
#[allow(clippy::too_many_arguments)]
pub(super) fn dialog_window(
    parent: &Window,
    title: &str,
    width: i32,
    height: i32,
    resizable: bool,
    modal: bool,
    destroy_with_parent: bool,
) -> DialogWindow {
    // Scale the request first, then clamp the physical size to the monitor.
    let (width, height) = scaled_size(parent, width, height);
    let borderless = borderless();
    let mut builder = Window::builder()
        .transient_for(parent)
        .modal(modal)
        .resizable(resizable)
        .destroy_with_parent(destroy_with_parent)
        .title(title);
    if width > 0 {
        builder = builder.default_width(width);
    }
    if height > 0 {
        builder = builder.default_height(height);
    }
    if let Some(app) = parent.application() {
        builder = builder.application(&app);
    }
    let window = builder.build();
    window.set_decorated(!borderless);
    window.add_css_class("settings-window");

    let content = GtkBox::new(Orientation::Vertical, 0);
    content.set_vexpand(true);
    let close_button = if borderless {
        window.add_css_class("app-window");
        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("dialog-root");
        root.set_margin_top(6);
        root.set_margin_bottom(6);
        root.set_margin_start(6);
        root.set_margin_end(6);
        let (titlebar, close) = build_titlebar(&window, title);
        root.append(&titlebar);
        root.append(&content);
        window.set_child(Some(&root));
        if resizable {
            install_resize(&window);
        }
        Some(close)
    } else {
        window.set_child(Some(&content));
        None
    };

    let escape_closes = std::rc::Rc::new(std::cell::Cell::new(true));
    {
        let escape_closes = escape_closes.clone();
        let dialog = window.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape && escape_closes.get() {
                dialog.close();
                return gtk4::glib::Propagation::Stop;
            }
            gtk4::glib::Propagation::Proceed
        });
        window.add_controller(keys);
    }
    install_focus_release(&window);

    DialogWindow {
        window,
        content,
        close_button,
        escape_closes,
    }
}

fn build_titlebar(window: &Window, title: &str) -> (GtkBox, Button) {
    let icon = Image::from_icon_name(super::app_icon_name());
    crate::gui::ui_scale::pixel_size(&icon, 18);

    let label = Label::new(Some(title));
    label.add_css_class("dialog-title");
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_max_width_chars(44);

    let text = GtkBox::new(Orientation::Horizontal, 8);
    text.set_valign(gtk4::Align::Center);
    text.append(&icon);
    text.append(&label);

    let handle = WindowHandle::new();
    handle.add_css_class("dialog-drag");
    handle.set_hexpand(true);
    handle.set_child(Some(&text));

    let close = window_control("×", "Close");
    close.add_css_class("window-close");
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }

    let bar = GtkBox::new(Orientation::Horizontal, 6);
    bar.add_css_class("dialog-titlebar");
    bar.append(&handle);
    bar.append(&close);
    (bar, close)
}

pub(super) fn install_resize(window: &Window) {
    let motion = gtk4::EventControllerMotion::new();
    let window_motion = window.clone();
    motion.connect_motion(move |_, x, y| {
        let edge = edge_at(
            x,
            y,
            f64::from(window_motion.width()),
            f64::from(window_motion.height()),
        );
        window_motion.set_cursor_from_name(edge_cursor(edge));
    });
    let window_leave = window.clone();
    motion.connect_leave(move |_| window_leave.set_cursor_from_name(None));
    window.add_controller(motion);

    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let window_click = window.clone();
    click.connect_pressed(move |gesture, _n_press, x, y| {
        let edge = edge_at(
            x,
            y,
            f64::from(window_click.width()),
            f64::from(window_click.height()),
        );
        let Some(edge) = edge else {
            return;
        };
        let (Some(device), Some(surface)) =
            (gesture.current_event_device(), window_click.surface())
        else {
            return;
        };
        let Ok(toplevel) = surface.downcast::<gtk4::gdk::Toplevel>() else {
            return;
        };
        toplevel.begin_resize(edge, Some(&device), 1, x, y, gesture.current_event_time());
        gesture.set_state(gtk4::EventSequenceState::Claimed);
    });
    window.add_controller(click);
}

fn edge_at(x: f64, y: f64, width: f64, height: f64) -> Option<gtk4::gdk::SurfaceEdge> {
    const MARGIN: f64 = 6.0;
    let left = x <= MARGIN;
    let right = x >= width - MARGIN;
    let top = y <= MARGIN;
    let bottom = y >= height - MARGIN;
    use gtk4::gdk::SurfaceEdge;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(SurfaceEdge::NorthWest),
        (true, _, _, true) => Some(SurfaceEdge::SouthWest),
        (_, true, true, _) => Some(SurfaceEdge::NorthEast),
        (_, true, _, true) => Some(SurfaceEdge::SouthEast),
        (true, _, _, _) => Some(SurfaceEdge::West),
        (_, true, _, _) => Some(SurfaceEdge::East),
        (_, _, true, _) => Some(SurfaceEdge::North),
        (_, _, _, true) => Some(SurfaceEdge::South),
        _ => None,
    }
}

fn edge_cursor(edge: Option<gtk4::gdk::SurfaceEdge>) -> Option<&'static str> {
    use gtk4::gdk::SurfaceEdge;
    match edge {
        Some(SurfaceEdge::NorthWest | SurfaceEdge::SouthEast) => Some("nwse-resize"),
        Some(SurfaceEdge::NorthEast | SurfaceEdge::SouthWest) => Some("nesw-resize"),
        Some(SurfaceEdge::North | SurfaceEdge::South) => Some("ns-resize"),
        Some(SurfaceEdge::West | SurfaceEdge::East) => Some("ew-resize"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::clamp_size;

    #[test]
    fn wide_dialogs_shrink_to_a_small_screen() {
        assert_eq!(clamp_size((1366, 768), 1380, 780), (1318, 696));
    }

    #[test]
    fn wide_screens_keep_the_requested_size() {
        assert_eq!(clamp_size((1920, 1080), 1380, 780), (1380, 780));
    }

    #[test]
    fn zero_sizes_pass_through_and_tiny_areas_get_a_floor() {
        assert_eq!(clamp_size((1366, 768), 540, 0), (540, 0));
        assert_eq!(clamp_size((200, 200), 1380, 780), (320, 240));
    }
}
