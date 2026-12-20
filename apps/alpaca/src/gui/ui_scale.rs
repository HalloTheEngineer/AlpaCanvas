//! Logical coordinate conversion for app-wide UI scaling.

use gtk4::prelude::*;
use gtk4::{cairo, DrawingArea, Image, ScrolledWindow, Widget};
use std::cell::{Cell, RefCell};

pub(crate) fn factor(percent: u16) -> f64 {
    f64::from(percent.clamp(50, 250)) / 100.0
}

fn valid(factor: f64) -> f64 {
    if factor.is_finite() && factor > 0.0 {
        factor
    } else {
        1.0
    }
}

pub(crate) fn logical_size(width: i32, height: i32, factor: f64) -> (f64, f64) {
    let factor = valid(factor);
    (
        f64::from(width.max(0)) / factor,
        f64::from(height.max(0)) / factor,
    )
}

pub(crate) fn logical_widget(area: &DrawingArea, factor: f64) -> (f64, f64) {
    logical_size(area.width(), area.height(), factor)
}

pub(crate) fn logical_point(x: f64, y: f64, factor: f64) -> (f64, f64) {
    let factor = valid(factor);
    (x / factor, y / factor)
}

#[cfg(test)]
pub(crate) fn physical_point(x: f64, y: f64, factor: f64) -> (f64, f64) {
    let factor = valid(factor);
    (x * factor, y * factor)
}

/// Apply one Cairo transform and return the logical viewport it exposes.
pub(crate) fn begin(cr: &cairo::Context, width: i32, height: i32, factor: f64) -> (f64, f64) {
    let factor = valid(factor);
    cr.scale(factor, factor);
    logical_size(width, height, factor)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RequestKind {
    Size,
    Width,
    Height,
    ContentSize,
    MaxContentHeight,
    PixelSize,
}

struct Request {
    id: usize,
    widget: gtk4::glib::WeakRef<Widget>,
    kind: RequestKind,
    width: i32,
    height: i32,
}

thread_local! {
    static CURRENT: Cell<f64> = const { Cell::new(1.0) };
    static REQUESTS: RefCell<Vec<Request>> = const { RefCell::new(Vec::new()) };
}

fn current() -> f64 {
    CURRENT.with(Cell::get)
}

fn scaled(value: i32, factor: f64) -> i32 {
    if value < 0 {
        -1
    } else {
        (f64::from(value) * factor).round() as i32
    }
}

/// Update the active factor and reapply every live Rust-side size request.
pub(crate) fn apply(percent: u16) {
    CURRENT.with(|current| current.set(factor(percent)));
    refresh();
}

fn register(widget: &impl IsA<Widget>, kind: RequestKind, width: i32, height: i32) {
    let widget = widget.upcast_ref::<Widget>();
    let id = widget.as_ptr() as usize;
    let weak = gtk4::glib::WeakRef::new();
    weak.set(Some(widget));
    REQUESTS.with(|requests| {
        let mut requests = requests.borrow_mut();
        requests.retain(|request| request.id != id || request.kind != kind);
        requests.push(Request {
            id,
            widget: weak,
            kind,
            width,
            height,
        });
    });
}

pub(crate) fn size_request(widget: &impl IsA<Widget>, width: i32, height: i32) {
    let factor = current();
    widget.set_size_request(scaled(width, factor), scaled(height, factor));
    register(widget, RequestKind::Size, width, height);
}

pub(crate) fn width_request(widget: &impl IsA<Widget>, width: i32) {
    widget.set_width_request(scaled(width, current()));
    register(widget, RequestKind::Width, width, -1);
}

pub(crate) fn height_request(widget: &impl IsA<Widget>, height: i32) {
    widget.set_height_request(scaled(height, current()));
    register(widget, RequestKind::Height, -1, height);
}

pub(crate) fn content_size(area: &DrawingArea, width: i32, height: i32) {
    let factor = current();
    area.set_content_width(scaled(width, factor));
    area.set_content_height(scaled(height, factor));
    register(area, RequestKind::ContentSize, width, height);
}

pub(crate) fn max_content_height(scroll: &ScrolledWindow, height: i32) {
    scroll.set_max_content_height(scaled(height, current()));
    register(scroll, RequestKind::MaxContentHeight, -1, height);
}

pub(crate) fn pixel_size(image: &Image, size: i32) {
    image.set_pixel_size(scaled(size, current()));
    register(image, RequestKind::PixelSize, size, size);
}

fn refresh() {
    let requests = REQUESTS.with(|requests| std::mem::take(&mut *requests.borrow_mut()));
    let factor = current();
    let mut alive = Vec::with_capacity(requests.len());
    for request in requests {
        let Some(widget) = request.widget.upgrade() else {
            continue;
        };
        match request.kind {
            RequestKind::Size => widget.set_size_request(
                scaled(request.width, factor),
                scaled(request.height, factor),
            ),
            RequestKind::Width => widget.set_width_request(scaled(request.width, factor)),
            RequestKind::Height => widget.set_height_request(scaled(request.height, factor)),
            RequestKind::ContentSize => {
                if let Some(area) = widget.downcast_ref::<DrawingArea>() {
                    area.set_content_width(scaled(request.width, factor));
                    area.set_content_height(scaled(request.height, factor));
                }
            }
            RequestKind::MaxContentHeight => {
                if let Some(scroll) = widget.downcast_ref::<ScrolledWindow>() {
                    scroll.set_max_content_height(scaled(request.height, factor));
                }
            }
            RequestKind::PixelSize => {
                if let Some(image) = widget.downcast_ref::<Image>() {
                    image.set_pixel_size(scaled(request.width, factor));
                }
            }
        }
        alive.push(request);
    }
    REQUESTS.with(|requests| requests.borrow_mut().extend(alive));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_factors_are_validated() {
        assert_eq!(factor(100), 1.0);
        assert_eq!(factor(150), 1.5);
        assert_eq!(factor(0), 0.5);
        assert_eq!(factor(500), 2.5);
    }

    #[test]
    fn pointer_coordinates_round_trip_at_every_scale() {
        for percent in [100, 125, 150, 175, 200] {
            let factor = factor(percent);
            let logical = logical_point(300.0, 180.0, factor);
            let physical = physical_point(logical.0, logical.1, factor);
            assert!((physical.0 - 300.0).abs() < 0.0001);
            assert!((physical.1 - 180.0).abs() < 0.0001);
        }
    }

    #[test]
    fn logical_viewport_and_invalid_factors_are_stable() {
        assert_eq!(logical_size(900, 600, 1.5), (600.0, 400.0));
        assert_eq!(logical_point(90.0, 60.0, f64::NAN), (90.0, 60.0));
        assert_eq!(logical_size(-1, -1, 2.0), (0.0, 0.0));
    }
}
