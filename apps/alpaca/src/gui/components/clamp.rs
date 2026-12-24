//! Maximum-width content container.
//!
//! GTK CSS has no `max-width`, and every page otherwise stretches across the
//! whole window. A `GtkBox` cannot cap itself either: GTK asks its layout
//! manager for sizes instead of the class `measure` vfunc. This is therefore a
//! plain widget container with one child, measured and allocated by hand, so
//! the page fills up to the cap and is centred beyond it.

use crate::gui::theme;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{Align, Orientation, SizeRequestMode, Widget};
use std::cell::{Cell, RefCell};

mod imp {
    use super::*;

    #[derive(Debug, Default)]
    pub struct Clamp {
        pub max_width: Cell<i32>,
        pub child: RefCell<Option<Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Clamp {
        const NAME: &'static str = "AlpaClamp";
        type Type = super::Clamp;
        type ParentType = Widget;
    }

    impl ObjectImpl for Clamp {
        fn dispose(&self) {
            if let Some(child) = self.child.borrow_mut().take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for Clamp {
        fn request_mode(&self) -> SizeRequestMode {
            // The page wraps text, so its height depends on the width it ends
            // up with. Reporting ConstantSize measures the height at an
            // unconstrained width and then squeezes the content.
            self.child
                .borrow()
                .as_ref()
                .map_or(SizeRequestMode::ConstantSize, WidgetExt::request_mode)
        }

        fn measure(&self, orientation: Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some(child) = self.child.borrow().clone() else {
                return (0, 0, -1, -1);
            };
            let (minimum, natural, min_base, nat_base) = child.measure(orientation, for_size);
            let max_width = self.max_width.get();
            if orientation != Orientation::Horizontal || max_width <= 0 {
                return (minimum, natural, min_base, nat_base);
            }
            // Request exactly the cap: the content fills up to it and is
            // centred beyond it, while the minimum still lets the window
            // shrink below the cap.
            (cap(minimum, max_width), max_width, min_base, nat_base)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let Some(child) = self.child.borrow().clone() else {
                return;
            };
            let max_width = self.max_width.get();
            let child_width = cap(width, max_width).max(1);
            let x = (width - child_width) / 2;
            child.size_allocate(&gtk4::Allocation::new(x, 0, child_width, height), baseline);
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            if let Some(child) = self.child.borrow().as_ref() {
                self.obj().snapshot_child(child, snapshot);
            }
        }
    }
}

glib::wrapper! {
    /// Widget that centres a single child and never draws it wider than the cap.
    pub struct Clamp(ObjectSubclass<imp::Clamp>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// Centred container capped at `max_width` logical pixels.
pub(crate) fn clamp(max_width: i32) -> Clamp {
    let widget: Clamp = glib::Object::builder().build();
    widget.add_css_class("ui-clamp");
    widget.set_halign(Align::Center);
    widget.set_hexpand(true);
    widget.imp().max_width.set(theme::scaled_px(max_width));
    widget
}

impl Clamp {
    /// Add the single child this container caps and centres.
    ///
    /// A second call replaces the previous child, matching the one-child
    /// contract of the container.
    pub(crate) fn append(&self, child: &impl IsA<Widget>) {
        if let Some(previous) = self.imp().child.borrow_mut().take() {
            previous.unparent();
        }
        let child = child.clone().upcast::<Widget>();
        child.set_parent(self);
        self.imp().child.replace(Some(child));
        self.queue_resize();
    }

    /// Configured cap in logical pixels, for diagnostics.
    pub(crate) fn max_width(&self) -> i32 {
        self.imp().max_width.get()
    }
}

/// Apply a width cap; zero or negative means uncapped.
pub(crate) fn cap(value: i32, max_width: i32) -> i32 {
    if max_width <= 0 {
        value
    } else {
        value.min(max_width)
    }
}

#[cfg(test)]
mod tests {
    use super::cap;

    #[test]
    fn width_caps_above_the_limit_only() {
        assert_eq!(cap(2_000, 1_200), 1_200);
        assert_eq!(cap(800, 1_200), 800);
        assert_eq!(cap(800, 0), 800);
    }
}
