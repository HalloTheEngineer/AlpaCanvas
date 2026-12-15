//! Watchlist column headers, drag-to-resize, and persisted widths.

use super::*;

#[derive(Clone)]
pub(crate) struct WatchColumnHeader {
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
        self.attach_column_drag(&self.column_header.last, WatchColumn::Last);
        self.attach_column_drag(&self.column_header.chg, WatchColumn::Chg);
        self.attach_column_drag(&self.column_header.ext, WatchColumn::Ext);
    }

    fn attach_column_drag(&self, label: &Label, column: WatchColumn) {
        label.set_cursor_from_name(Some("col-resize"));
        label.set_tooltip_text(Some("Drag to resize"));
        let start = Rc::new(StdCell::new(0));
        let gesture = gtk4::GestureDrag::new();
        let ctx = self.clone();
        let begin = start.clone();
        gesture.connect_drag_begin(move |_, _, _| begin.set(ctx.column_width(column)));
        let ctx = self.clone();
        let begin = start.clone();
        gesture.connect_drag_update(move |_, offset_x, _| {
            ctx.set_column_width(column, begin.get() + offset_x.round() as i32);
        });
        let ctx = self.clone();
        gesture.connect_drag_end(move |_, _, _| ctx.save());
        label.add_controller(gesture);
    }
}
