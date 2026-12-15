//! Watchlist column headers, drag-to-resize, and persisted widths.

use super::*;

#[derive(Clone)]
pub(crate) struct WatchColumnHeader {
    pub(crate) bar: gtk4::Box,
    pub(crate) last: Label,
    pub(crate) chg: Label,
    pub(crate) ext: Label,
}

#[derive(Clone, Copy)]
enum WatchColumn {
    Last,
    Chg,
    Ext,
}

impl WatchCtx {
    fn column_width(&self, column: WatchColumn) -> i32 {
        let columns = self.state.borrow().watch_columns;
        match column {
            WatchColumn::Last => columns.last,
            WatchColumn::Chg => columns.chg,
            WatchColumn::Ext => columns.ext,
        }
    }

    fn set_column_width(&self, column: WatchColumn, width: i32) {
        let columns = {
            let mut state = self.state.borrow_mut();
            let width = width.clamp(ui_state::WatchColumns::MIN, ui_state::WatchColumns::MAX);
            match column {
                WatchColumn::Last => state.watch_columns.last = width,
                WatchColumn::Chg => state.watch_columns.chg = width,
                WatchColumn::Ext => state.watch_columns.ext = width,
            }
            state.watch_columns
        };
        for entry in self.rows.borrow().values() {
            match column {
                WatchColumn::Last => entry.price.set_size_request(columns.last, -1),
                WatchColumn::Chg => entry.change.set_size_request(columns.chg, -1),
                WatchColumn::Ext => entry.extended.set_size_request(columns.ext, -1),
            }
        }
        match column {
            WatchColumn::Last => self.column_header.last.set_size_request(columns.last, -1),
            WatchColumn::Chg => self.column_header.chg.set_size_request(columns.chg, -1),
            WatchColumn::Ext => self.column_header.ext.set_size_request(columns.ext, -1),
        }
    }

    pub(crate) fn install_column_drags(&self) {
        for label in [
            &self.column_header.last,
            &self.column_header.chg,
            &self.column_header.ext,
        ] {
            label.set_cursor_from_name(Some("col-resize"));
            label.set_tooltip_text(Some("Drag to resize"));
        }
        let header = self.column_header.clone();
        let active: Rc<RefCell<Option<(WatchColumn, i32)>>> = Rc::new(RefCell::new(None));
        let gesture = gtk4::GestureDrag::new();
        gesture.set_button(1);
        let ctx = self.clone();
        let gesture_active = active.clone();
        let drag_header = header.clone();
        gesture.connect_drag_begin(move |_, start_x, start_y| {
            let column = drag_header.column_at(start_x, start_y);
            *gesture_active.borrow_mut() = column.map(|column| (column, ctx.column_width(column)));
        });
        let ctx = self.clone();
        let gesture_active = active.clone();
        gesture.connect_drag_update(move |_, offset_x, _| {
            let Some((column, start)) = *gesture_active.borrow() else {
                return;
            };
            ctx.set_column_width(column, resized_width(start, offset_x));
        });
        let ctx = self.clone();
        gesture.connect_drag_end(move |_, _, _| {
            if active.borrow_mut().take().is_some() {
                ctx.save();
            }
        });
        header.bar.add_controller(gesture);
    }
}

impl WatchColumnHeader {
    /// Hit-test the fixed header strip, not the labels: their allocations move
    /// while a width changes, which would feed back into the drag offset.
    fn column_at(&self, x: f64, y: f64) -> Option<WatchColumn> {
        let point = gtk4::graphene::Point::new(x as f32, y as f32);
        for (column, label) in [
            (WatchColumn::Last, &self.last),
            (WatchColumn::Chg, &self.chg),
            (WatchColumn::Ext, &self.ext),
        ] {
            if label
                .compute_bounds(&self.bar)
                .is_some_and(|bounds| bounds.contains_point(&point))
            {
                return Some(column);
            }
        }
        None
    }
}

fn resized_width(start: i32, offset_x: f64) -> i32 {
    (start + offset_x.round() as i32)
        .clamp(ui_state::WatchColumns::MIN, ui_state::WatchColumns::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_right_widens_and_left_narrows() {
        assert!(resized_width(58, 12.0) > 58);
        assert!(resized_width(58, -12.0) < 58);
        assert_eq!(resized_width(58, 0.0), 58);
    }

    #[test]
    fn dragged_widths_are_clamped() {
        assert_eq!(resized_width(58, 1000.0), ui_state::WatchColumns::MAX);
        assert_eq!(resized_width(58, -1000.0), ui_state::WatchColumns::MIN);
    }
}
