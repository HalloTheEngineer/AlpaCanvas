//! Keep the preferred watchlist width separate from GTK's current allocation.
use super::{persist, AppState, ResolveOptions, StdCell};
use crate::gui::prefs::LayoutPrefs;
use gtk4::{gdk, glib, graphene, prelude::*, ApplicationWindow, Paned};
use std::{cell::RefCell, rc::Rc};

type SaveWidth = Rc<dyn Fn(&Paned, i32)>;

#[derive(Clone, Copy)]
struct DragStart {
    position: i32,
    available: i32,
}

/// Reapply the preference once GTK has allocated both sides of the divider.
pub(super) fn install(
    paned: &Paned,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    open: &Rc<StdCell<bool>>,
    animating: &Rc<StdCell<bool>>,
) -> Rc<dyn Fn()> {
    let drag_start = Rc::new(StdCell::new(None));
    let queue_restore: Rc<dyn Fn()> = Rc::new({
        let pending = Rc::new(StdCell::new(false));
        let paned = paned.downgrade();
        let state = state.clone();
        let open = open.clone();
        let animating = animating.clone();
        let drag_start = drag_start.clone();
        move || {
            if pending.replace(true) {
                return;
            }
            let (pending, paned, state, open, animating, drag_start) = (
                pending.clone(),
                paned.clone(),
                state.clone(),
                open.clone(),
                animating.clone(),
                drag_start.clone(),
            );
            glib::idle_add_local_once(move || {
                pending.set(false);
                if !open.get() || animating.get() || drag_start.get().is_some() {
                    return;
                }
                let Some(paned) = paned.upgrade().filter(WidgetExt::is_mapped) else {
                    return;
                };
                let Some(available) = pane_space(&paned) else {
                    return;
                };
                let preferred = state.borrow().settings.layout.watch_width;
                let position =
                    (available - preferred).clamp(paned.min_position(), paned.max_position());
                if paned.position() != position {
                    paned.set_position(position);
                }
            });
        }
    });
    for signal in ["map", "notify::min-position", "notify::max-position"] {
        let queue_restore = queue_restore.clone();
        paned.connect_local(signal, false, move |_| {
            queue_restore();
            None
        });
    }

    let save: SaveWidth = Rc::new({
        let state = state.clone();
        let options = options.clone();
        let open = open.clone();
        let animating = animating.clone();
        move |paned, before| {
            if !open.get() || animating.get() || !paned.is_mapped() || before == paned.position() {
                return;
            }
            let Some(available) = pane_space(paned) else {
                return;
            };
            let position = paned
                .position()
                .clamp(paned.min_position(), paned.max_position());
            persist_width(available - position, &state, &options);
        }
    });
    install_pointer_resize(paned, open, animating, drag_start, &save, &queue_restore);
    install_keyboard_resize(paned, state, options, &save, &queue_restore);
    super::dev_actions::watch::register_drawer(paned);
    queue_restore
}

fn persist_width(width: i32, state: &Rc<RefCell<AppState>>, options: &ResolveOptions) {
    let width = width.clamp(LayoutPrefs::WATCH_MIN, LayoutPrefs::WATCH_MAX);
    let mut prefs = state.borrow_mut();
    if prefs.settings.layout.watch_width != width {
        prefs.settings.layout.watch_width = width;
        drop(prefs);
        persist::schedule(options, state);
    }
}

fn install_keyboard_resize(
    paned: &Paned,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    save: &SaveWidth,
    queue_restore: &Rc<dyn Fn()>,
) {
    let original = Rc::new(StdCell::new(None));
    paned.connect_has_focus_notify({
        let original = original.clone();
        move |paned| {
            if !paned.has_focus() {
                original.set(None);
            }
        }
    });
    paned.connect_local("move-handle", false, {
        let original = original.clone();
        let state = state.clone();
        let save = save.clone();
        move |values| {
            let paned = values[0].get::<Paned>().expect("paned handle action");
            if paned.has_focus() {
                if original.get().is_none() {
                    original.set(Some(state.borrow().settings.layout.watch_width));
                }
                let before = paned.position();
                let save = save.clone();
                glib::idle_add_local_once(move || save(&paned, before));
            }
            Some(false.to_value())
        }
    });
    paned.connect_local("cancel-position", false, {
        let state = state.clone();
        let options = options.clone();
        let queue_restore = queue_restore.clone();
        move |_| {
            if let Some(width) = original.take() {
                persist_width(width, &state, &options);
                queue_restore();
            }
            Some(false.to_value())
        }
    });
}

fn pane_space(paned: &Paned) -> Option<i32> {
    // Allocations already exclude the divider, including theme/UI-scale changes.
    let start = paned.start_child()?.allocated_width();
    let end = paned.end_child()?.allocated_width();
    (start > 0 && end > 0 && paned.min_position() <= paned.max_position()).then_some(start + end)
}

fn install_pointer_resize(
    paned: &Paned,
    open: &Rc<StdCell<bool>>,
    animating: &Rc<StdCell<bool>>,
    drag_start: Rc<StdCell<Option<DragStart>>>,
    save: &SaveWidth,
    queue_restore: &Rc<dyn Fn()>,
) {
    let capture = gtk4::EventControllerLegacy::new();
    capture.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let open = open.clone();
    let animating = animating.clone();
    let save = save.clone();
    let queue_restore = queue_restore.clone();
    let drag = drag_start.clone();
    capture.connect_event(move |controller, event| {
        let Some(paned) = controller.widget().and_downcast::<Paned>() else {
            return glib::Propagation::Proceed;
        };
        let kind = event.event_type();
        if event
            .downcast_ref::<gdk::ButtonEvent>()
            .is_some_and(|event| event.button() != 1)
        {
            return glib::Propagation::Proceed;
        }
        match kind {
            gdk::EventType::ButtonPress | gdk::EventType::TouchBegin => {
                let start = if open.get() && !animating.get() && divider_hit(&paned, event) {
                    pane_space(&paned).map(|available| DragStart {
                        position: paned.position(),
                        available,
                    })
                } else {
                    None
                };
                drag.set(start);
            }
            gdk::EventType::ButtonRelease | gdk::EventType::TouchEnd => {
                if let Some(before) = drag.take() {
                    if pane_space(&paned) == Some(before.available) {
                        save(&paned, before.position);
                    }
                    queue_restore();
                }
            }
            gdk::EventType::GrabBroken | gdk::EventType::TouchCancel if drag.take().is_some() => {
                queue_restore();
            }
            _ => {}
        }
        // GTK still moves the divider and handles the pointer grab itself.
        glib::Propagation::Proceed
    });
    paned.add_controller(capture);
    paned.connect_unmap(move |_| drag_start.set(None));
}

fn divider_hit(paned: &Paned, event: &gdk::Event) -> bool {
    let Some(window) = paned.root().and_downcast::<ApplicationWindow>() else {
        return false;
    };
    let Some((x, y)) = event.position() else {
        return false;
    };
    let (offset_x, offset_y) = window.surface_transform();
    let point = graphene::Point::new((x + offset_x) as f32, (y + offset_y) as f32);
    let Some(point) = window.compute_point(paned, &point) else {
        return false;
    };
    divider_center(paned).is_some_and(|center| {
        // GTK lets the mouse grab a few pixels on either side of the handle.
        let Some(space) = pane_space(paned) else {
            return false;
        };
        let half_width = (paned.allocated_width() - space).max(0) as f32 / 2.0;
        (point.x() - center).abs() <= half_width + 6.0
    })
}

pub(super) fn divider_center(paned: &Paned) -> Option<f32> {
    let start = paned.start_child()?.compute_bounds(paned)?;
    let end = paned.end_child()?.compute_bounds(paned)?;
    let (left, right) = if start.x() < end.x() {
        (start, end)
    } else {
        (end, start)
    };
    Some((left.x() + left.width() + right.x()) / 2.0)
}
