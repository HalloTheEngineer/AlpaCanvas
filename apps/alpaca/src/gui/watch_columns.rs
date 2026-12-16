//! Watchlist column headers, boundary drag-to-resize, and persisted widths.

use super::*;

#[derive(Clone)]
pub(crate) struct WatchColumnHeader {
    pub(crate) bar: gtk4::Box,
    pub(crate) symbol: Label,
    pub(crate) last: Label,
    pub(crate) chg: Label,
    pub(crate) ext: Label,
}

/// A draggable divider between two watchlist columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WatchBoundary {
    SymbolLast,
    LastChg,
    ChgExt,
}

#[derive(Clone, Copy)]
struct DragStart {
    boundary: WatchBoundary,
    widths: ui_state::WatchColumns,
}

impl WatchCtx {
    fn apply_widths(&self, widths: ui_state::WatchColumns) {
        {
            let mut state = self.state.borrow_mut();
            state.watch_columns = widths;
        }
        for entry in self.rows.borrow().values() {
            entry.symbol_label.set_size_request(widths.symbol, -1);
            entry.price.set_size_request(widths.last, -1);
            entry.change.set_size_request(widths.chg, -1);
            entry.extended.set_size_request(widths.ext, -1);
        }
        self.column_header
            .symbol
            .set_size_request(widths.symbol, -1);
        self.column_header.last.set_size_request(widths.last, -1);
        self.column_header.chg.set_size_request(widths.chg, -1);
        self.column_header.ext.set_size_request(widths.ext, -1);
    }

    pub(crate) fn install_column_drags(&self) {
        for label in [
            &self.column_header.symbol,
            &self.column_header.last,
            &self.column_header.chg,
            &self.column_header.ext,
        ] {
            label.set_cursor_from_name(Some("col-resize"));
            label.set_tooltip_text(Some("Drag to resize the column"));
        }

        let header = self.column_header.clone();
        let active: Rc<RefCell<Option<DragStart>>> = Rc::new(RefCell::new(None));
        let gesture = gtk4::GestureDrag::new();
        gesture.set_button(1);
        let ctx = self.clone();
        let gesture_active = active.clone();
        let drag_header = header.clone();
        gesture.connect_drag_begin(move |_, start_x, start_y| {
            let boundary = drag_header.boundary_at(start_x, start_y);
            *gesture_active.borrow_mut() = boundary.map(|boundary| DragStart {
                boundary,
                widths: ctx.state.borrow().watch_columns,
            });
        });
        let ctx = self.clone();
        let gesture_active = active.clone();
        gesture.connect_drag_update(move |_, offset_x, _| {
            let Some(start) = *gesture_active.borrow() else {
                return;
            };
            ctx.apply_widths(resized_widths(
                start.widths,
                start.boundary,
                offset_x.round() as i32,
            ));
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
    /// Pick the divider nearest the press. The whole numeric header is a
    /// generous hit target, but the divider itself follows the pointer.
    fn boundary_at(&self, x: f64, y: f64) -> Option<WatchBoundary> {
        let point = gtk4::graphene::Point::new(x as f32, y as f32);
        // Dragging anywhere on the Symbol header moves the whole numeric block;
        // the Last label still exposes the same boundary at its left edge.
        if let Some(bounds) = self.symbol.compute_bounds(&self.bar) {
            if bounds.contains_point(&point) {
                return Some(WatchBoundary::SymbolLast);
            }
        }
        let bounds = [
            (
                WatchBoundary::SymbolLast,
                self.last.compute_bounds(&self.bar)?,
            ),
            (WatchBoundary::LastChg, self.chg.compute_bounds(&self.bar)?),
            (WatchBoundary::ChgExt, self.ext.compute_bounds(&self.bar)?),
        ];
        let (nearest, distance) = bounds
            .iter()
            .map(|(boundary, rect)| (*boundary, (rect.x() - point.x()).abs()))
            .min_by(|left, right| left.1.total_cmp(&right.1))?;
        if distance <= 10.0 {
            return Some(nearest);
        }
        bounds
            .iter()
            .find(|(_, rect)| rect.contains_point(&point))
            .map(|(boundary, _)| match boundary {
                WatchBoundary::SymbolLast => WatchBoundary::LastChg,
                WatchBoundary::LastChg => WatchBoundary::ChgExt,
                // The pane edge cannot move, so Ext resizes from its left edge.
                WatchBoundary::ChgExt => WatchBoundary::ChgExt,
            })
    }
}

/// Apply a divider drag to the adjacent columns. The Symbol|Last divider
/// moves the whole numeric block by resizing the symbol column; the other two
/// keep their pair's combined width constant and clamp both sides to the
/// configured range.
fn resized_widths(
    start: ui_state::WatchColumns,
    boundary: WatchBoundary,
    delta: i32,
) -> ui_state::WatchColumns {
    let min = ui_state::WatchColumns::MIN;
    let max = ui_state::WatchColumns::MAX;
    let mut widths = start;
    match boundary {
        WatchBoundary::SymbolLast => {
            widths.symbol = (start.symbol + delta).clamp(
                ui_state::WatchColumns::SYMBOL_MIN,
                ui_state::WatchColumns::SYMBOL_MAX,
            );
        }
        WatchBoundary::LastChg => {
            let last_min = ui_state::WatchColumns::LAST_MIN;
            let delta = delta.clamp(
                (last_min - start.last).max(start.chg - max),
                (max - start.last).min(start.chg - min),
            );
            widths.last = start.last + delta;
            widths.chg = start.chg - delta;
        }
        WatchBoundary::ChgExt => {
            let delta = delta.clamp(
                (min - start.chg).max(start.ext - max),
                (max - start.chg).min(start.ext - min),
            );
            widths.chg = start.chg + delta;
            widths.ext = start.ext - delta;
        }
    }
    widths
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(symbol: i32, last: i32, chg: i32, ext: i32) -> ui_state::WatchColumns {
        ui_state::WatchColumns {
            symbol,
            last,
            chg,
            ext,
        }
    }

    #[test]
    fn dragging_a_divider_right_moves_it_right() {
        let start = widths(96, 58, 96, 96);
        let moved = resized_widths(start, WatchBoundary::LastChg, 12);
        assert_eq!(moved.last, 70);
        assert_eq!(moved.chg, 84);
        assert_eq!(moved.last + moved.chg, start.last + start.chg);

        let moved = resized_widths(start, WatchBoundary::ChgExt, 12);
        assert_eq!(moved.chg, 108);
        assert_eq!(moved.ext, 84);
        assert_eq!(moved.chg + moved.ext, start.chg + start.ext);
    }

    #[test]
    fn the_symbol_boundary_moves_the_numeric_block() {
        let start = widths(96, 58, 46, 46);
        let moved = resized_widths(start, WatchBoundary::SymbolLast, 12);
        assert_eq!(moved.symbol, 108);
        assert_eq!(moved.last, start.last);
        assert_eq!(moved.chg, start.chg);
        assert_eq!(moved.ext, start.ext);

        let moved = resized_widths(start, WatchBoundary::SymbolLast, -60);
        assert_eq!(moved.symbol, ui_state::WatchColumns::SYMBOL_MIN);
        assert_eq!(moved.last, start.last);

        let moved = resized_widths(start, WatchBoundary::SymbolLast, 500);
        assert_eq!(moved.symbol, ui_state::WatchColumns::SYMBOL_MAX);
    }

    #[test]
    fn the_price_column_keeps_room_for_two_decimals() {
        let start = widths(64, 58, 100, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, -80);
        assert_eq!(moved.last, ui_state::WatchColumns::LAST_MIN);
        assert_eq!(moved.last + moved.chg, start.last + start.chg);

        // Chg% and Ext still shrink to their own smaller minimum.
        let start = widths(64, 58, 60, 46);
        let moved = resized_widths(start, WatchBoundary::ChgExt, -80);
        assert_eq!(moved.chg, ui_state::WatchColumns::MIN);
        assert_eq!(moved.chg + moved.ext, start.chg + start.ext);
    }

    #[test]
    fn neighbors_stop_at_the_configured_limits() {
        let start = widths(96, 158, 60, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, 40);
        assert_eq!(moved.last, ui_state::WatchColumns::MAX);
        assert_eq!(moved.last + moved.chg, start.last + start.chg);

        let start = widths(96, 50, 158, 60);
        let moved = resized_widths(start, WatchBoundary::ChgExt, 40);
        assert_eq!(moved.chg, ui_state::WatchColumns::MAX);
        assert_eq!(moved.chg + moved.ext, start.chg + start.ext);
    }
}
