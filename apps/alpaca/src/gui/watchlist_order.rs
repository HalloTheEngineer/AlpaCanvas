//! Drag reordering for watchlist picker entries.

use crate::gui::state as ui_state;
use crate::gui::watchlist::WatchCtx;
use gtk4::glib;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Default)]
pub(crate) struct DragState {
    active: bool,
    suppress_click: bool,
}

pub(crate) fn click_suppressed(ctx: &WatchCtx) -> bool {
    let state = ctx.list_drag.borrow();
    state.active || state.suppress_click
}

/// Move a list before or after a target, returning whether the order changed.
pub(crate) fn reorder_lists(
    lists: &mut Vec<ui_state::Watchlist>,
    source: u64,
    target: u64,
    after: bool,
) -> bool {
    let Some(from_index) = lists.iter().position(|list| list.id == source) else {
        return false;
    };
    if !lists.iter().any(|list| list.id == target) || source == target {
        return false;
    }
    let list = lists.remove(from_index);
    let target_index = lists
        .iter()
        .position(|list| list.id == target)
        .expect("target existed before removal");
    let insert = target_index + usize::from(after);
    if insert == from_index {
        lists.insert(from_index, list);
        return false;
    }
    lists.insert(insert, list);
    true
}

fn set_indicator(button: &gtk4::ToggleButton, after: Option<bool>) {
    button.remove_css_class("watch-list-drop-before");
    button.remove_css_class("watch-list-drop-after");
    match after {
        Some(true) => button.add_css_class("watch-list-drop-after"),
        Some(false) => button.add_css_class("watch-list-drop-before"),
        None => {}
    }
}

fn clear_indicators(ctx: &WatchCtx) {
    for ui in ctx.watches.borrow().values() {
        set_indicator(&ui.rail_button, None);
    }
}

fn drop_after(button: &gtk4::ToggleButton, y: f64) -> bool {
    y >= f64::from(button.allocation().height()) / 2.0
}

fn sync_buttons(ctx: &WatchCtx) {
    let buttons = {
        let state = ctx.state.borrow();
        let watches = ctx.watches.borrow();
        state
            .watchlist
            .lists
            .iter()
            .filter_map(|list| watches.get(&list.id).map(|ui| ui.rail_button.clone()))
            .collect::<Vec<_>>()
    };
    let mut previous: Option<gtk4::Widget> = None;
    for button in buttons {
        ctx.rail_entries
            .reorder_child_after(&button, previous.as_ref());
        previous = Some(button.upcast());
    }
}

pub(crate) fn reorder(ctx: &WatchCtx, source: u64, target: u64, after: bool) -> bool {
    let (changed, name) = {
        let mut state = ctx.state.borrow_mut();
        let changed = reorder_lists(&mut state.watchlist.lists, source, target, after);
        let name = state
            .watchlist
            .lists
            .iter()
            .find(|list| list.id == source)
            .map(|list| list.name.clone())
            .unwrap_or_default();
        (changed, name)
    };
    if !changed {
        return false;
    }
    sync_buttons(ctx);
    ctx.save();
    ctx.status.set_text(&format!("Moved watchlist {name}"));
    true
}

pub(crate) fn install(ctx: &WatchCtx, button: &gtk4::ToggleButton, id: u64) {
    if !ctx.selector_mode {
        return;
    }
    button.set_widget_name(&format!("watchlist-{id}"));

    let source = gtk4::DragSource::new();
    source.set_actions(gtk4::gdk::DragAction::MOVE);
    source.connect_prepare(move |_, _, _| {
        Some(gtk4::gdk::ContentProvider::for_value(&id.to_value()))
    });
    let drag_state = ctx.list_drag.clone();
    source.connect_drag_begin(move |_, _| {
        let mut state = drag_state.borrow_mut();
        state.active = true;
        state.suppress_click = true;
    });
    let drag_state = ctx.list_drag.clone();
    let drag_ctx = ctx.clone();
    source.connect_drag_end(move |_, _, _| {
        drag_state.borrow_mut().active = false;
        clear_indicators(&drag_ctx);
    });
    button.add_controller(source);

    let target = gtk4::DropTarget::new(u64::static_type(), gtk4::gdk::DragAction::MOVE);
    let target_button = button.clone();
    target.connect_motion(move |_, _, y| {
        set_indicator(&target_button, Some(drop_after(&target_button, y)));
        gtk4::gdk::DragAction::MOVE
    });
    let target_button = button.clone();
    target.connect_leave(move |_| set_indicator(&target_button, None));
    let target_button = button.clone();
    let ctx = ctx.clone();
    target.connect_drop(move |_, value, _, y| {
        set_indicator(&target_button, None);
        let Ok(source) = value.get::<u64>() else {
            return false;
        };
        reorder(&ctx, source, id, drop_after(&target_button, y))
    });
    button.add_controller(target);
}

/// Replace the picker's unconditional click-to-close behavior while dragging.
pub(crate) fn install_picker(ctx: &WatchCtx, body: &gtk4::Box) {
    if !ctx.selector_mode {
        return;
    }
    // A drag ends with a released click. Clear that suppression on the next
    // genuine press anywhere in the picker, including its blank space, so the
    // release neither selects a list nor leaves the picker stuck open.
    let press_state = ctx.list_drag.clone();
    let press = gtk4::GestureClick::new();
    press.set_button(1);
    press.set_propagation_phase(gtk4::PropagationPhase::Capture);
    press.connect_pressed(move |_, _, _, _| {
        let mut state = press_state.borrow_mut();
        if !state.active {
            state.suppress_click = false;
        }
    });
    body.add_controller(press);

    let gesture = gtk4::GestureClick::new();
    gesture.set_button(1);
    gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let ctx = ctx.clone();
    gesture.connect_released(move |_, _, _, _| {
        if click_suppressed(&ctx) {
            return;
        }
        let selector = ctx.picker.clone();
        glib::idle_add_local_once(move || selector.popdown());
    });
    body.add_controller(gesture);
}

type ReorderCallback = Rc<dyn Fn(u64, u64, bool) -> bool>;
thread_local! {
    static DEV_REORDER: RefCell<Option<ReorderCallback>> = const { RefCell::new(None) };
}

pub(crate) fn register_dev(ctx: &WatchCtx) {
    let reorder_ctx = ctx.clone();
    DEV_REORDER.with(|slot| {
        *slot.borrow_mut() = Some(Rc::new(move |source, target, after| {
            reorder(&reorder_ctx, source, target, after)
        }));
    });
    let remove_ctx = ctx.clone();
    DEV_REMOVE.with(|slot| {
        *slot.borrow_mut() = Some(Rc::new(move |symbol: &str| {
            // Removal goes through the same path the row menu uses, so the
            // calendar's own filtering is what a check exercises.
            let list_id = remove_ctx.selected.get();
            remove_ctx.remove(list_id, &symbol.trim().to_ascii_uppercase());
        }));
    });
}

/// A developer-only hook that removes one symbol from the visible list.
type RemoveHook = Rc<dyn Fn(&str)>;

thread_local! {
    static DEV_REMOVE: RefCell<Option<RemoveHook>> = const { RefCell::new(None) };
}

pub(crate) fn dev_remove_symbol(value: &str) -> bool {
    let symbol = value.trim();
    if symbol.is_empty() {
        return false;
    }
    DEV_REMOVE.with(|slot| {
        let Some(callback) = slot.borrow().clone() else {
            return false;
        };
        callback(symbol);
        true
    })
}

pub(crate) fn dev_reorder(value: &str) -> bool {
    let mut parts = value.trim().split('|');
    let (Some(source), Some(target), Some(direction), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let (Ok(source), Ok(target)) = (source.parse::<u64>(), target.parse::<u64>()) else {
        return false;
    };
    let after = match direction.trim() {
        "after" => true,
        "before" => false,
        _ => return false,
    };
    DEV_REORDER.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|callback| callback(source, target, after))
    })
}

pub(crate) fn status_json(ctx: &WatchCtx) -> serde_json::Value {
    let (ids, names, selected) = {
        let state = ctx.state.borrow();
        (
            state
                .watchlist
                .lists
                .iter()
                .map(|list| list.id)
                .collect::<Vec<_>>(),
            state
                .watchlist
                .lists
                .iter()
                .map(|list| list.name.clone())
                .collect::<Vec<_>>(),
            ctx.selected.get(),
        )
    };
    let mut buttons = Vec::new();
    let mut child = ctx.rail_entries.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if let Ok(button) = widget.downcast::<gtk4::ToggleButton>() {
            let name = button.widget_name();
            if let Some(id) = name
                .strip_prefix("watchlist-")
                .and_then(|value| value.parse::<u64>().ok())
            {
                buttons.push(id);
            }
        }
    }
    let drag = ctx.list_drag.borrow();
    serde_json::json!({
        "ids": ids,
        "names": names,
        "buttons": buttons,
        "selected": selected,
        "drag_active": drag.active,
        "click_suppressed": drag.suppress_click,
        "picker_open": ctx.picker.popover().is_some_and(|popover| popover.is_visible()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists() -> Vec<ui_state::Watchlist> {
        (0..4)
            .map(|id| ui_state::Watchlist::new(id, format!("List {id}"), Vec::new()))
            .collect()
    }

    fn ids(lists: &[ui_state::Watchlist]) -> Vec<u64> {
        lists.iter().map(|list| list.id).collect()
    }

    #[test]
    fn reorder_moves_forward_and_backward() {
        let mut order = lists();
        assert!(reorder_lists(&mut order, 0, 2, true));
        assert_eq!(ids(&order), vec![1, 2, 0, 3]);
        assert!(reorder_lists(&mut order, 3, 1, false));
        assert_eq!(ids(&order), vec![3, 1, 2, 0]);
        assert!(reorder_lists(&mut order, 0, 3, false));
        assert_eq!(ids(&order), vec![0, 3, 1, 2]);
    }

    #[test]
    fn reorder_supports_both_boundaries() {
        let mut order = lists();
        assert!(reorder_lists(&mut order, 0, 3, true));
        assert_eq!(ids(&order), vec![1, 2, 3, 0]);
        assert!(reorder_lists(&mut order, 0, 1, false));
        assert_eq!(ids(&order), vec![0, 1, 2, 3]);
    }

    #[test]
    fn reorder_rejects_noops_and_unknown_ids() {
        let mut order = lists();
        assert!(!reorder_lists(&mut order, 1, 1, true));
        assert!(!reorder_lists(&mut order, 1, 2, false));
        assert!(!reorder_lists(&mut order, 2, 1, true));
        assert!(!reorder_lists(&mut order, 9, 2, true));
        assert!(!reorder_lists(&mut order, 1, 9, true));
        assert_eq!(ids(&order), vec![0, 1, 2, 3]);
    }
}
