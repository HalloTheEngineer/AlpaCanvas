//! Dev-only geometry snapshots for responsive Overview checks.

use gtk4::prelude::*;
use gtk4::{glib, Box as GtkBox, FlowBox, ScrolledWindow, Stack, Widget};
use serde_json::{json, Value};
use std::cell::RefCell;

#[derive(Default)]
struct Refs {
    body: Option<glib::WeakRef<GtkBox>>,
    stack: Option<glib::WeakRef<Stack>>,
}

thread_local! {
    static REFS: RefCell<Refs> = RefCell::new(Refs::default());
}

pub(super) fn register(body: &GtkBox, stack: &Stack) {
    if !crate::gui::dev_actions::enabled() {
        return;
    }
    let body_ref: glib::WeakRef<GtkBox> = glib::WeakRef::new();
    body_ref.set(Some(body));
    let stack_ref: glib::WeakRef<Stack> = glib::WeakRef::new();
    stack_ref.set(Some(stack));
    REFS.with(|slot| {
        *slot.borrow_mut() = Refs {
            body: Some(body_ref),
            stack: Some(stack_ref),
        };
    });
}

fn rectangle(widget: &impl IsA<Widget>, root: &GtkBox) -> Option<Value> {
    widget.compute_bounds(root).map(|bounds| {
        json!({
            "x": bounds.x(),
            "y": bounds.y(),
            "width": bounds.width(),
            "height": bounds.height(),
        })
    })
}

fn find_flow(widget: &Widget, class: &str) -> Option<FlowBox> {
    if widget.has_css_class(class) {
        return widget.clone().downcast::<FlowBox>().ok();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        if current.is_visible() {
            if let Some(flow) = find_flow(&current, class) {
                return Some(flow);
            }
        }
    }
    None
}

fn flow_rectangles(flow: &FlowBox, root: &GtkBox) -> Vec<Value> {
    let mut rectangles = Vec::new();
    let mut index = 0;
    while let Some(child) = flow.child_at_index(index) {
        index += 1;
        if child.is_visible() {
            if let Some(rect) = rectangle(&child, root) {
                rectangles.push(rect);
            }
        }
    }
    rectangles
}

fn flows(content: &Widget, class: &str, root: &GtkBox) -> Vec<Value> {
    find_flow(content, class)
        .map(|flow| flow_rectangles(&flow, root))
        .unwrap_or_default()
}

pub(super) fn status() -> Value {
    REFS.with(|slot| {
        let refs = slot.borrow();
        let Some(body) = refs.body.as_ref().and_then(|weak| weak.upgrade()) else {
            return Value::Null;
        };
        let Some(stack) = refs.stack.as_ref().and_then(|weak| weak.upgrade()) else {
            return Value::Null;
        };
        let Some(scroll) = stack
            .visible_child()
            .and_then(|child| child.downcast::<ScrolledWindow>().ok())
        else {
            return Value::Null;
        };
        let Some(content) = scroll.child() else {
            return Value::Null;
        };
        let horizontal = scroll.hadjustment();
        json!({
            "viewport": rectangle(&scroll, &body),
            "content": rectangle(&content, &body),
            "content_width": content.width(),
            "horizontal_upper": horizontal.upper(),
            "horizontal_page_size": horizontal.page_size(),
            "dashboard": flows(&content, "overview-dashboard-grid", &body),
            "card_grid": flows(&content, "overview-card-grid", &body),
        })
    })
}
