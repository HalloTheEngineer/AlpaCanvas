//! Watchlist column headers, boundary drag-to-resize, and persisted widths.

use super::*;
use alpa_theme::Token;

pub(crate) const LOGO_CELL_WIDTH: i32 = 20;

/// Shared horizontal geometry keeps the fixed header aligned with every row.
/// Vertical margins remain specific to the header or row.
pub(crate) fn column_grid() -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(0);
    grid.set_margin_start(8);
    grid.set_margin_end(6);
    grid
}

#[derive(Clone)]
pub(crate) struct WatchColumnHeader {
    pub(crate) bar: gtk4::Box,
    pub(crate) last: Label,
    pub(crate) chg: Label,
    pub(crate) ext: Label,
    pub(crate) earn: Label,
    lines: gtk4::DrawingArea,
    hover: Rc<StdCell<HeaderHover>>,
    symbol_group: gtk4::SizeGroup,
}

/// A draggable divider between two watchlist columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WatchBoundary {
    LastChg,
    ChgExt,
    ExtEarn,
}

#[derive(Clone, Copy, Default)]
struct HeaderHover {
    inside: bool,
    visible: bool,
    active: Option<WatchBoundary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NumericWidths {
    last: i32,
    chg: i32,
    ext: i32,
    earn: i32,
}

#[derive(Clone, Copy)]
struct DragStart {
    boundary: WatchBoundary,
    widths: ui_state::WatchColumns,
    actual: NumericWidths,
}

impl WatchCtx {
    /// Keep the natural Symbol width shared by the header and visible rows.
    /// SizeGroup follows font and UI-scale changes without stale pixel requests.
    pub(crate) fn sync_symbol_group(&self) {
        let selected = self.selected.get();
        for ((list_id, _), entry) in self.rows.borrow().iter() {
            self.column_header
                .set_symbol_grouped(&entry.symbol_label, *list_id == selected);
        }
        self.column_header.lines.queue_draw();
    }

    fn apply_widths(&self, widths: ui_state::WatchColumns) {
        {
            let mut state = self.state.borrow_mut();
            state.watch_columns = widths;
        }
        for entry in self.rows.borrow().values() {
            crate::gui::ui_scale::size_request(&entry.price, widths.last, -1);
            crate::gui::ui_scale::size_request(&entry.change, widths.chg, -1);
            crate::gui::ui_scale::size_request(&entry.extended, widths.ext, -1);
            crate::gui::ui_scale::size_request(&entry.earnings, widths.earn, -1);
        }
        crate::gui::ui_scale::size_request(&self.column_header.last, widths.last, -1);
        crate::gui::ui_scale::size_request(&self.column_header.chg, widths.chg, -1);
        crate::gui::ui_scale::size_request(&self.column_header.ext, widths.ext, -1);
        crate::gui::ui_scale::size_request(&self.column_header.earn, widths.earn, -1);
        self.column_header.lines.queue_draw();
    }

    pub(crate) fn install_column_drags(&self) {
        let header = self.column_header.clone();
        header.install_indicator();
        let active: Rc<RefCell<Option<DragStart>>> = Rc::new(RefCell::new(None));

        let motion = gtk4::EventControllerMotion::new();
        let motion_header = header.clone();
        let motion_active = active.clone();
        let motion_bar = header.bar.clone();
        motion.connect_motion(move |_, x, y| {
            let dragged = (*motion_active.borrow()).map(|start| start.boundary);
            let nearest = motion_header.boundary_at(x, y);
            motion_header.set_hover(true, dragged.or(nearest));
            motion_bar.set_cursor_from_name(Some(if dragged.is_some() || nearest.is_some() {
                "col-resize"
            } else {
                "default"
            }));
        });
        let leave_header = header.clone();
        let leave_active = active.clone();
        let leave_bar = header.bar.clone();
        motion.connect_leave(move |_| {
            let dragged = (*leave_active.borrow()).map(|start| start.boundary);
            leave_header.set_hover(false, dragged);
            leave_bar.set_cursor_from_name(Some("default"));
        });
        header.bar.add_controller(motion);

        let gesture = gtk4::GestureDrag::new();
        gesture.set_button(1);
        let ctx = self.clone();
        let gesture_active = active.clone();
        let drag_header = header.clone();
        gesture.connect_drag_begin(move |_, start_x, start_y| {
            let boundary = drag_header.boundary_at(start_x, start_y);
            drag_header.set_hover(true, boundary);
            *gesture_active.borrow_mut() = boundary.map(|boundary| {
                let widths = ctx.state.borrow().watch_columns;
                let factor = theme::ui_factor();
                let logical_width =
                    |label: &Label| (f64::from(label.width()) / factor).round() as i32;
                DragStart {
                    boundary,
                    widths,
                    actual: NumericWidths {
                        last: logical_width(&drag_header.last),
                        chg: logical_width(&drag_header.chg),
                        ext: logical_width(&drag_header.ext),
                        earn: logical_width(&drag_header.earn),
                    },
                }
            });
        });
        let ctx = self.clone();
        let gesture_active = active.clone();
        gesture.connect_drag_update(move |_, offset_x, _| {
            let Some(start) = *gesture_active.borrow() else {
                return;
            };
            let logical_offset = offset_x / theme::ui_factor();
            ctx.apply_widths(resized_widths(
                start.widths,
                start.boundary,
                logical_offset.round() as i32,
                start.actual,
            ));
        });
        let ctx = self.clone();
        gesture.connect_drag_end(move |_, _, _| {
            if active.borrow_mut().take().is_some() {
                ctx.save();
            }
            let inside = ctx.column_header.hover.get().inside;
            ctx.column_header.set_hover(inside, None);
        });
        header.bar.add_controller(gesture);
    }
}

impl WatchColumnHeader {
    pub(crate) fn new(
        bar: gtk4::Box,
        last: Label,
        chg: Label,
        ext: Label,
        earn: Label,
        lines: gtk4::DrawingArea,
        symbol_group: gtk4::SizeGroup,
    ) -> Self {
        Self {
            bar,
            last,
            chg,
            ext,
            earn,
            lines,
            hover: Rc::new(StdCell::new(HeaderHover::default())),
            symbol_group,
        }
    }

    pub(crate) fn set_symbol_grouped(&self, label: &Label, grouped: bool) {
        let widget = label.upcast_ref::<gtk4::Widget>();
        let present = self
            .symbol_group
            .widgets()
            .iter()
            .any(|candidate| candidate == widget);
        if grouped && !present {
            self.symbol_group.add_widget(label);
        } else if !grouped && present {
            self.symbol_group.remove_widget(label);
        }
    }

    fn set_hover(&self, inside: bool, active: Option<WatchBoundary>) {
        let visible = inside || active.is_some();
        self.hover.set(HeaderHover {
            inside,
            visible,
            active,
        });
        self.lines.queue_draw();
    }

    fn boundaries(&self, relative_to: &gtk4::Widget) -> Option<Vec<(WatchBoundary, f64)>> {
        let last = self.last.compute_bounds(relative_to)?;
        let chg = self.chg.compute_bounds(relative_to)?;
        let ext = self.ext.compute_bounds(relative_to)?;
        let mut edges = vec![
            (WatchBoundary::LastChg, f64::from(last.x() + last.width())),
            (WatchBoundary::ChgExt, f64::from(chg.x() + chg.width())),
        ];
        // Without Webull earnings the column is hidden and Ext ends the row,
        // so its right edge is the pane edge rather than a draggable divider.
        if self.earn.is_visible() {
            edges.push((WatchBoundary::ExtEarn, f64::from(ext.x() + ext.width())));
        }
        Some(edges)
    }

    /// The three numeric dividers are draggable; Symbol and the pane edge are not.
    fn boundary_at(&self, x: f64, _y: f64) -> Option<WatchBoundary> {
        let boundaries = self.boundaries(self.bar.upcast_ref())?;
        nearest_boundary(&boundaries, x, 10.0 * theme::ui_factor())
    }

    fn install_indicator(&self) {
        let header = self.clone();
        self.lines.set_draw_func(move |area, cr, _, height| {
            let hover = header.hover.get();
            if !hover.visible {
                return;
            }
            let Some(boundaries) = header.boundaries(area.upcast_ref()) else {
                return;
            };
            for (boundary, x) in boundaries {
                let active = hover.active == Some(boundary);
                let token = if active {
                    Token::AccentBright
                } else {
                    Token::Accent
                };
                let (red, green, blue, alpha) = theme::rgba(token);
                cr.set_source_rgba(red, green, blue, if active { alpha } else { alpha * 0.55 });
                cr.set_line_width((if active { 2.0 } else { 1.0 }) * theme::ui_factor());
                cr.move_to(x, 0.0);
                cr.line_to(x, f64::from(height));
                cr.stroke().ok();
            }
        });
    }
}

fn nearest_boundary(
    boundaries: &[(WatchBoundary, f64)],
    x: f64,
    slop: f64,
) -> Option<WatchBoundary> {
    let (boundary, distance) = boundaries
        .iter()
        .map(|(boundary, edge)| (*boundary, (edge - x).abs()))
        .min_by(|left, right| left.1.total_cmp(&right.1))?;
    (distance <= slop).then_some(boundary)
}

fn clamp_delta(delta: i32, lower: i32, upper: i32) -> i32 {
    if lower <= upper {
        delta.clamp(lower, upper)
    } else {
        0
    }
}

/// Apply a numeric divider drag using the actual allocated widths. Last is
/// flexible, so its on-screen width can exceed the bounded saved preference.
/// The saved preference stays compatible with existing ui.toml files while the
/// flexible allocation absorbs any difference during and after the drag.
fn resized_widths(
    start: ui_state::WatchColumns,
    boundary: WatchBoundary,
    delta: i32,
    actual: NumericWidths,
) -> ui_state::WatchColumns {
    let min = ui_state::WatchColumns::MIN;
    let max = ui_state::WatchColumns::MAX;
    let mut widths = start;
    match boundary {
        WatchBoundary::LastChg => {
            let lower = (ui_state::WatchColumns::LAST_MIN - actual.last).max(actual.chg - max);
            let upper = actual.chg - min;
            let delta = clamp_delta(delta, lower, upper);
            widths.last = (actual.last + delta).clamp(ui_state::WatchColumns::LAST_MIN, max);
            widths.chg = actual.chg - delta;
        }
        WatchBoundary::ChgExt => {
            let delta = clamp_delta(
                delta,
                (min - actual.chg).max(actual.ext - max),
                (max - actual.chg).min(actual.ext - min),
            );
            widths.chg = actual.chg + delta;
            widths.ext = actual.ext - delta;
        }
        WatchBoundary::ExtEarn => {
            let delta = clamp_delta(
                delta,
                (min - actual.ext).max(actual.earn - max),
                (max - actual.ext).min(actual.earn - min),
            );
            widths.ext = actual.ext + delta;
            widths.earn = actual.earn - delta;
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
            earn: 58,
        }
    }

    fn actual(last: i32, chg: i32, ext: i32) -> NumericWidths {
        NumericWidths {
            last,
            chg,
            ext,
            earn: 58,
        }
    }

    #[test]
    fn dragging_a_divider_right_moves_it_right() {
        let start = widths(64, 58, 96, 96);
        let moved = resized_widths(start, WatchBoundary::LastChg, 12, actual(58, 96, 96));
        assert_eq!(moved.last, 70);
        assert_eq!(moved.chg, 84);
        assert_eq!(moved.last + moved.chg, start.last + start.chg);

        let moved = resized_widths(start, WatchBoundary::ChgExt, 12, actual(58, 96, 96));
        assert_eq!(moved.chg, 108);
        assert_eq!(moved.ext, 84);
        assert_eq!(moved.chg + moved.ext, start.chg + start.ext);
    }

    #[test]
    fn flexible_last_uses_its_actual_allocation_and_reverses() {
        let start = widths(64, 58, 46, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, -20, actual(300, 46, 46));
        assert_eq!(moved.last, ui_state::WatchColumns::MAX);
        assert_eq!(moved.chg, 66);

        let reversed = resized_widths(moved, WatchBoundary::LastChg, 20, actual(280, 66, 46));
        assert_eq!(reversed.last, ui_state::WatchColumns::MAX);
        assert_eq!(reversed.chg, 46);
    }

    #[test]
    fn flexible_last_keeps_the_saved_preference_bounded() {
        let start = widths(64, 58, 46, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, 500, actual(300, 46, 46));
        assert_eq!(moved.last, ui_state::WatchColumns::MAX);
        assert_eq!(moved.chg, ui_state::WatchColumns::MIN);
    }

    #[test]
    fn the_price_column_keeps_room_for_two_decimals() {
        let start = widths(64, 58, 100, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, -80, actual(58, 100, 46));
        assert_eq!(moved.last, ui_state::WatchColumns::LAST_MIN);
        assert_eq!(moved.chg, 102);

        let moved = resized_widths(start, WatchBoundary::ChgExt, -80, actual(58, 60, 46));
        assert_eq!(moved.chg, ui_state::WatchColumns::MIN);
        assert_eq!(moved.ext, 64);
    }

    #[test]
    fn neighbors_stop_at_the_configured_limits() {
        let start = widths(64, 158, 60, 46);
        let moved = resized_widths(start, WatchBoundary::LastChg, 40, actual(158, 60, 46));
        assert_eq!(moved.last, ui_state::WatchColumns::MAX);
        assert_eq!(moved.chg, ui_state::WatchColumns::MIN);

        let moved = resized_widths(start, WatchBoundary::ChgExt, 40, actual(50, 158, 60));
        assert_eq!(moved.chg, ui_state::WatchColumns::MAX);
        assert_eq!(moved.ext, 58);
    }

    #[test]
    fn the_earnings_column_resizes_against_the_extended_column() {
        let start = widths(64, 58, 46, 46);
        let moved = resized_widths(start, WatchBoundary::ExtEarn, 12, actual(58, 46, 46));
        assert_eq!(moved.ext, 58);
        assert_eq!(moved.earn, 46);
        assert_eq!(moved.ext + moved.earn, start.ext + start.earn);
    }

    #[test]
    fn hit_testing_uses_only_the_numeric_content_edges() {
        let boundaries = [
            (WatchBoundary::LastChg, 180.0),
            (WatchBoundary::ChgExt, 260.0),
            (WatchBoundary::ExtEarn, 320.0),
        ];
        assert_eq!(nearest_boundary(&boundaries, 100.0, 10.0), None);
        assert_eq!(
            nearest_boundary(&boundaries, 179.0, 10.0),
            Some(WatchBoundary::LastChg)
        );
        assert_eq!(
            nearest_boundary(&boundaries, 260.0, 10.0),
            Some(WatchBoundary::ChgExt)
        );
        assert_eq!(nearest_boundary(&boundaries, 220.0, 10.0), None);
        assert_eq!(
            nearest_boundary(&boundaries, 320.0, 10.0),
            Some(WatchBoundary::ExtEarn)
        );
        assert_eq!(nearest_boundary(&boundaries, 300.0, 10.0), None);
        assert_eq!(nearest_boundary(&boundaries, 400.0, 10.0), None);
    }
}
