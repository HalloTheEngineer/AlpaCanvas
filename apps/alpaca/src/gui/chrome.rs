//! Shared window chrome: borderless dialogs, custom titlebars, and resize edges.

use gtk4::gdk::prelude::ToplevelExt;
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
}

impl DialogWindow {
    pub fn set_close_enabled(&self, enabled: bool) {
        self.window.set_deletable(enabled);
        if let Some(button) = &self.close_button {
            button.set_sensitive(enabled);
        }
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

    DialogWindow {
        window,
        content,
        close_button,
    }
}

fn build_titlebar(window: &Window, title: &str) -> (GtkBox, Button) {
    let icon = Image::from_icon_name(super::app_icon_name());
    icon.set_pixel_size(18);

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
