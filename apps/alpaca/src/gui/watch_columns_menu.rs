//! The watchlist header menu: column visibility, moving one column, and the
//! way back to the built-in table.

use crate::gui::state as ui_state;
use crate::gui::watch_columns::WatchColumnHeader;
use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use super::watch_columns::{available, label, tooltip};
use ui_state::WatchColumn;

/// Builds the menu body for the column that was right-clicked.
type MenuBuild = Rc<dyn Fn(Option<WatchColumn>) -> gtk4::Box>;

thread_local! {
    /// The header's own menu, so a developer check can open what a right-click
    /// opens and a screenshot shows the real popover.
    static MENU: RefCell<Option<(gtk4::Popover, gtk4::Box, MenuBuild)>> =
        const { RefCell::new(None) };
}

/// Open the header menu for a column, as a right-click would.
pub(crate) fn dev_open(column: Option<WatchColumn>) -> bool {
    MENU.with(|slot| {
        let slot = slot.borrow();
        let Some((popover, bar, build)) = slot.as_ref() else {
            return false;
        };
        popover.set_child(Some(&build(column)));
        popover.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(bar.width() / 2, 4, 1, 1)));
        popover.popup();
        true
    })
}

pub(crate) fn dev_close() -> bool {
    MENU.with(|slot| {
        let slot = slot.borrow();
        let Some((popover, _, _)) = slot.as_ref() else {
            return false;
        };
        popover.popdown();
        true
    })
}

/// Whether the header menu is open, for the status snapshot.
pub(crate) fn menu_open() -> bool {
    MENU.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|(popover, _, _)| popover.is_visible())
    })
}

/// The header menu: every column's visibility, plus moving the one that was
/// right-clicked and a way back to the built-in table.
pub(crate) fn menu_body(ctx: &WatchCtx, clicked: Option<WatchColumn>) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 2);
    body.add_css_class("watch-columns-menu");
    body.set_margin_top(6);
    body.set_margin_bottom(6);
    body.set_margin_start(6);
    body.set_margin_end(6);
    let title = Label::new(Some("Columns"));
    title.set_xalign(0.0);
    title.add_css_class("watch-column-heading");
    title.set_margin_start(8);
    title.set_margin_bottom(4);
    body.append(&title);

    let columns = ctx.state.borrow().settings.watch_columns.clone();
    for column in columns.order() {
        let check = gtk4::CheckButton::with_label(label(column));
        check.set_tooltip_text(Some(tooltip(column)));
        if available(column) {
            check.set_active(!columns.is_hidden(column));
        } else {
            check.set_sensitive(false);
            check.set_tooltip_text(Some(
                "Turn on ALPA_WEBULL=earnings to show the next earnings date",
            ));
        }
        if available(column) {
            let ctx = ctx.clone();
            let check_for_toggle = check.clone();
            check.connect_toggled(move |_| {
                let mut columns = ctx.state.borrow().settings.watch_columns.clone();
                let hidden = !check_for_toggle.is_active();
                if columns.is_hidden(column) == hidden {
                    return;
                }
                columns.set_hidden(column, hidden);
                ctx.apply_columns(columns);
            });
        }
        body.append(&check);
    }

    body.append(&gtk4::Separator::new(Orientation::Horizontal));

    let movable = clicked.filter(|column| *column != WatchColumn::Symbol);
    let position = movable.and_then(|column| {
        columns
            .order()
            .iter()
            .position(|candidate| *candidate == column)
    });
    let moves = gtk4::Box::new(Orientation::Horizontal, 4);
    moves.set_margin_top(4);
    moves.set_margin_bottom(4);
    let left = Button::from_icon_name("go-previous-symbolic");
    left.add_css_class("flat");
    left.set_tooltip_text(Some("Move this column left"));
    left.set_sensitive(position.is_some_and(|index| index > 0));
    {
        let ctx = ctx.clone();
        let column = movable;
        let order = columns.order();
        let before = position
            .filter(|index| *index > 0)
            .map(|index| order[index - 1]);
        left.connect_clicked(move |button| {
            if let (Some(column), Some(before)) = (column, before) {
                let mut columns = ctx.state.borrow().settings.watch_columns.clone();
                if columns.move_column(column, Some(before)) {
                    ctx.apply_columns(columns);
                }
            }
            if let Some(popover) = button
                .ancestor(gtk4::Popover::static_type())
                .and_then(|widget| widget.downcast::<gtk4::Popover>().ok())
            {
                popover.popdown();
            }
        });
    }
    let right = Button::from_icon_name("go-next-symbolic");
    right.add_css_class("flat");
    right.set_tooltip_text(Some("Move this column right"));
    right.set_sensitive(position.is_some_and(|index| index + 1 < columns.order().len()));
    {
        let ctx = ctx.clone();
        let column = movable;
        let order = columns.order();
        let before = position
            .map(|index| index + 2)
            .filter(|index| *index < order.len())
            .map(|index| order[index]);
        right.connect_clicked(move |button| {
            if let Some(column) = column {
                let mut columns = ctx.state.borrow().settings.watch_columns.clone();
                if columns.move_column(column, before) {
                    ctx.apply_columns(columns);
                }
            }
            if let Some(popover) = button
                .ancestor(gtk4::Popover::static_type())
                .and_then(|widget| widget.downcast::<gtk4::Popover>().ok())
            {
                popover.popdown();
            }
        });
    }
    let move_label = Label::new(Some("Move"));
    move_label.set_xalign(0.0);
    move_label.set_hexpand(true);
    move_label.set_margin_start(8);
    move_label.add_css_class("settings-row-detail");
    moves.append(&move_label);
    moves.append(&left);
    moves.append(&right);
    body.append(&moves);

    let reset = Button::with_label("Reset columns");
    reset.add_css_class("flat");
    reset.set_halign(gtk4::Align::Fill);
    {
        let ctx = ctx.clone();
        reset.connect_clicked(move |button| {
            let mut columns = ctx.state.borrow().settings.watch_columns.clone();
            if columns.reset_columns() {
                ctx.apply_columns(columns);
            }
            if let Some(popover) = button
                .ancestor(gtk4::Popover::static_type())
                .and_then(|widget| widget.downcast::<gtk4::Popover>().ok())
            {
                popover.popdown();
            }
        });
    }
    body.append(&reset);

    let hint = Label::new(Some(
        "Right-click a header to change columns. Drag a header to reorder, or a divider to resize.",
    ));
    hint.set_xalign(0.0);
    hint.set_wrap(true);
    hint.set_max_width_chars(34);
    hint.set_margin_start(8);
    hint.set_margin_top(4);
    hint.add_css_class("settings-row-detail");
    body.append(&hint);
    body
}

impl WatchColumnHeader {
    pub(crate) fn install_menu(&self, ctx: &WatchCtx) {
        let popover = gtk4::Popover::new();
        let build: Rc<dyn Fn(Option<WatchColumn>) -> gtk4::Box> = {
            let ctx = ctx.clone();
            Rc::new(move |column| menu_body(&ctx, column))
        };
        if crate::gui::dev_actions::enabled() {
            MENU.with(|slot| {
                *slot.borrow_mut() = Some((popover.clone(), self.bar.clone(), build.clone()));
            });
        }
        popover.set_parent(&self.bar);
        popover.add_css_class("context-menu");
        popover.set_has_arrow(false);
        let header = self.clone();
        let menu = popover.clone();
        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        gesture.connect_pressed(move |gesture, _, x, y| {
            if gesture.current_button() != 3 {
                return;
            }
            let column = header.column_at(x);
            menu.set_child(Some(&build(column)));
            menu.set_pointing_to(Some(&gtk4::gdk::Rectangle::new(
                x.round() as i32,
                y.round() as i32,
                1,
                1,
            )));
            menu.popup();
        });
        self.bar.add_controller(gesture);
        // The menu is parented to the header, which owns it for the life of
        // the window.
        std::mem::forget(popover);
    }
}
