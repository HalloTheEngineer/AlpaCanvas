//! Watchlist columns: identity, order, visibility, headers, and the drag
//! gestures that resize and reorder them.

use crate::gui::state as ui_state;
use crate::gui::theme;
use crate::gui::watch_sort_data;
use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use gtk4::{Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use super::watch_columns_values::{paint_metrics, PROBE};
use alpa_theme::Token;
use std::collections::HashMap;
use ui_state::{WatchColumn, WatchColumns};

pub(crate) const LOGO_CELL_WIDTH: i32 = 20;

/// Shared horizontal geometry keeps the fixed header aligned with every row.
/// Vertical margins remain specific to the header or row.
pub(crate) fn column_grid() -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(0);
    grid.set_margin_start(6);
    grid.set_margin_end(4);
    grid
}

/// The header text for one column.
pub(crate) fn label(column: WatchColumn) -> &'static str {
    match column {
        WatchColumn::Symbol => "Symbol",
        WatchColumn::Last => "Last",
        WatchColumn::Change => "Chg%",
        WatchColumn::Extended => "Ext",
        WatchColumn::Earnings => "Next",
        WatchColumn::Volume => "Vol",
        WatchColumn::AverageVolume => "Avg",
        WatchColumn::RelativeVolume => "RVOL",
        WatchColumn::MarketCap => "Cap",
    }
}

pub(crate) fn tooltip(column: WatchColumn) -> &'static str {
    match column {
        WatchColumn::Symbol => "The ticker. Always shown, always first",
        WatchColumn::Last => "Last regular-session price",
        WatchColumn::Change => "Change since the previous close",
        WatchColumn::Extended => "Change in pre- or post-market trading",
        WatchColumn::Earnings => "Next earnings report, from the configured calendar",
        WatchColumn::Volume => "Volume in today's session",
        WatchColumn::AverageVolume => "Average volume over ten sessions",
        WatchColumn::RelativeVolume => "Today's volume against its ten-day average",
        WatchColumn::MarketCap => "Market capitalisation",
    }
}

/// Every column is offered. Next earnings used to require the opt-in Webull
/// calendar; the date now comes from Finnhub or Alpaca as well, and a row with
/// no scheduled report shows an em dash with a tooltip that says why.
pub(crate) fn available(_column: WatchColumn) -> bool {
    true
}

/// The columns on screen, left to right.
pub(crate) fn shown(columns: &WatchColumns) -> Vec<WatchColumn> {
    columns
        .visible()
        .into_iter()
        .filter(|column| available(*column))
        .collect()
}

/// The narrowest sensible width for the shown columns: the logo gutter, a
/// short ticker, and each column at its saved width, plus the grid margins.
///
/// The header asks for this width so every column fits side by side. Spare
/// pane width still goes to Last, which is flexible.
fn compact_width(columns: &WatchColumns) -> i32 {
    let mut width = LOGO_CELL_WIDTH + 10;
    // Four monospace characters at the symbol font size, without asking the
    // header label itself: the size group measures the real text elsewhere.
    width += 36;
    for column in shown(columns) {
        if column != WatchColumn::Symbol {
            width += columns.width(column);
        }
    }
    width
}

/// Attach the visible columns to one grid row.
///
/// Symbol keeps its fixed second cell: the ticker logo's gutter is first. The
/// remaining cells are detached and re-attached in the saved order, which is
/// also what moves them when the user reorders a column.
pub(crate) fn attach_cells(
    grid: &gtk4::Grid,
    cells: &HashMap<WatchColumn, Label>,
    columns: &WatchColumns,
) {
    for (column, cell) in cells {
        if *column == WatchColumn::Symbol {
            continue;
        }
        let attached = cell
            .parent()
            .and_then(|parent| parent.downcast::<gtk4::Grid>().ok())
            .is_some_and(|parent| parent == *grid);
        if attached {
            grid.remove(cell);
        }
        cell.set_visible(false);
    }
    let mut index = 2;
    for column in shown(columns) {
        if column == WatchColumn::Symbol {
            continue;
        }
        let Some(cell) = cells.get(&column) else {
            continue;
        };
        cell.set_visible(true);
        grid.attach(cell, index, 0, 1, 1);
        index += 1;
    }
}

/// Give every cell the saved width of its column.
pub(crate) fn apply_widths(cells: &HashMap<WatchColumn, Label>, columns: &WatchColumns) {
    for (column, cell) in cells {
        if *column == WatchColumn::Symbol {
            // Symbol is sized from its own content and shared through a
            // SizeGroup, so a pixel request would only fight the group.
            continue;
        }
        crate::gui::ui_scale::size_request(cell, columns.width(*column), -1);
    }
}

/// A divider between two adjacent visible columns, by position in the visible
/// list. The Symbol | first-column boundary is deliberately not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WatchBoundary {
    pub(crate) index: usize,
}

#[derive(Clone, Copy, Default)]
struct HeaderHover {
    inside: bool,
    active: Option<WatchBoundary>,
}

/// A drag that started on the header: either a divider resize or a reorder.
#[derive(Clone)]
enum HeaderDrag {
    Resize {
        boundary: WatchBoundary,
        columns: WatchColumns,
        actual: Vec<(WatchColumn, i32)>,
    },
    Reorder {
        column: WatchColumn,
        start_x: f64,
    },
}

#[derive(Clone)]
pub(crate) struct WatchColumnHeader {
    pub(crate) bar: gtk4::Box,
    pub(crate) grid: gtk4::Grid,
    cells: HashMap<WatchColumn, Label>,
    lines: gtk4::DrawingArea,
    hover: Rc<StdCell<HeaderHover>>,
    symbol_group: gtk4::SizeGroup,
    /// The columns currently attached, left to right.
    visible: Rc<RefCell<Vec<WatchColumn>>>,
    /// Where a reorder drag would insert, in widget coordinates.
    marker: Rc<StdCell<Option<f64>>>,
}

impl WatchColumnHeader {
    pub(crate) fn build(columns: &WatchColumns) -> Self {
        let grid = column_grid();
        grid.set_hexpand(true);
        grid.set_margin_top(3);
        grid.set_margin_bottom(2);

        let gutter = gtk4::Box::new(Orientation::Horizontal, 0);
        crate::gui::ui_scale::size_request(&gutter, LOGO_CELL_WIDTH, -1);
        grid.attach(&gutter, 0, 0, 1, 1);

        let symbol_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
        let mut cells = HashMap::new();
        let symbol = Label::new(Some(label(WatchColumn::Symbol)));
        symbol.set_xalign(0.0);
        symbol.add_css_class("watch-column-heading");
        symbol_group.add_widget(&symbol);
        grid.attach(&symbol, 1, 0, 1, 1);
        cells.insert(WatchColumn::Symbol, symbol);

        for column in WatchColumn::OPTIONAL {
            let heading = Label::new(Some(label(column)));
            heading.set_xalign(1.0);
            heading.add_css_class("watch-column-heading");
            heading.set_tooltip_text(Some(tooltip(column)));
            // The price column absorbs spare pane width wherever it sits.
            if column == WatchColumn::Last {
                heading.set_hexpand(true);
            }
            cells.insert(column, heading);
        }
        attach_cells(&grid, &cells, columns);
        apply_widths(&cells, columns);

        let lines = gtk4::DrawingArea::new();
        lines.set_can_target(false);
        lines.set_hexpand(true);
        lines.set_vexpand(true);
        let overlay = gtk4::Overlay::new();
        overlay.set_child(Some(&grid));
        overlay.add_overlay(&lines);
        overlay.set_hexpand(true);
        let bar = gtk4::Box::new(Orientation::Vertical, 0);
        bar.add_css_class("watch-columns");
        bar.append(&overlay);

        let header = Self {
            bar,
            grid,
            cells,
            lines,
            hover: Rc::new(StdCell::new(HeaderHover::default())),
            symbol_group,
            visible: Rc::new(RefCell::new(shown(columns))),
            marker: Rc::new(StdCell::new(None)),
        };
        header.install_indicator();
        header.request_width(columns);
        header
    }

    /// Claim enough width for every shown column, so the pane cannot be
    /// narrowed into clipping them and no horizontal scrollbar is needed.
    fn request_width(&self, columns: &WatchColumns) {
        crate::gui::ui_scale::size_request(&self.bar, compact_width(columns), -1);
    }

    /// Re-attach the cells in a new order or visibility, keeping every label.
    pub(crate) fn relayout(&self, columns: &WatchColumns) {
        attach_cells(&self.grid, &self.cells, columns);
        apply_widths(&self.cells, columns);
        *self.visible.borrow_mut() = shown(columns);
        self.request_width(columns);
        self.lines.queue_draw();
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

    pub(crate) fn set_hover(&self, inside: bool, active: Option<WatchBoundary>) {
        self.hover.set(HeaderHover { inside, active });
        self.lines.queue_draw();
    }

    pub(crate) fn set_marker(&self, x: Option<f64>) {
        if self.marker.get() == x {
            return;
        }
        self.marker.set(x);
        self.lines.queue_draw();
    }

    /// The right edge of every visible numeric cell, except the one against
    /// Symbol. A divider resizes the two cells it separates.
    pub(crate) fn boundaries(
        &self,
        relative_to: &gtk4::Widget,
    ) -> Option<Vec<(WatchBoundary, f64)>> {
        let visible = self.visible.borrow().clone();
        let mut edges = Vec::new();
        for (index, pair) in visible.windows(2).enumerate() {
            // Symbol | first column is not a resize handle.
            if index == 0 {
                continue;
            }
            let cell = self.cells.get(&pair[0])?;
            let bounds = cell.compute_bounds(relative_to)?;
            edges.push((
                WatchBoundary { index },
                f64::from(bounds.x() + bounds.width()),
            ));
        }
        Some(edges)
    }

    fn boundary_at(&self, x: f64) -> Option<WatchBoundary> {
        let boundaries = self.boundaries(self.bar.upcast_ref())?;
        nearest_boundary(&boundaries, x, 10.0 * theme::ui_factor())
    }

    /// The column under the pointer, if any.
    pub(crate) fn column_at(&self, x: f64) -> Option<WatchColumn> {
        let bar: &gtk4::Widget = self.bar.upcast_ref();
        let visible = self.visible.borrow().clone();
        visible.into_iter().find(|column| {
            self.cells.get(column).is_some_and(|cell| {
                cell.compute_bounds(bar).is_some_and(|bounds| {
                    x >= f64::from(bounds.x()) && x <= f64::from(bounds.x() + bounds.width())
                })
            })
        })
    }

    /// The centre of each shown heading, in the header's own coordinates.
    ///
    /// The offline pointer check presses on a heading, so it needs the same
    /// numbers the drag gesture reads instead of assuming a column layout.
    pub(crate) fn cell_centers(&self) -> Vec<(WatchColumn, f64, f64)> {
        let bar: &gtk4::Widget = self.bar.upcast_ref();
        let visible = self.visible.borrow().clone();
        visible
            .into_iter()
            .filter_map(|column| {
                let bounds = self.cells.get(&column)?.compute_bounds(bar)?;
                Some((
                    column,
                    f64::from(bounds.x() + bounds.width() / 2.0),
                    f64::from(bounds.y() + bounds.height() / 2.0),
                ))
            })
            .collect()
    }

    /// The width each numeric heading occupies on screen right now.
    pub(crate) fn actual_widths(&self) -> Vec<(WatchColumn, i32)> {
        let factor = theme::ui_factor();
        let visible = self.visible.borrow().clone();
        visible
            .into_iter()
            .filter(|column| *column != WatchColumn::Symbol)
            .filter_map(|column| {
                let cell = self.cells.get(&column)?;
                Some((column, (f64::from(cell.width()) / factor).round() as i32))
            })
            .collect()
    }

    /// Where a reorder drag at `x` would drop: the column to insert before
    /// (empty for the end) and the x to draw the marker at.
    pub(crate) fn drop_target(&self, x: f64) -> (Option<WatchColumn>, Option<f64>) {
        let bar: &gtk4::Widget = self.bar.upcast_ref();
        let visible = self.visible.borrow().clone();
        let mut right_edge = None;
        for column in visible.into_iter().skip(1) {
            let Some(cell) = self.cells.get(&column) else {
                continue;
            };
            let Some(bounds) = cell.compute_bounds(bar) else {
                continue;
            };
            let left = f64::from(bounds.x());
            let right = left + f64::from(bounds.width());
            right_edge = Some(right);
            if x < left + f64::from(bounds.width()) / 2.0 {
                return (Some(column), Some(left));
            }
        }
        (None, right_edge)
    }

    pub(crate) fn install_indicator(&self) {
        let header = self.clone();
        self.lines.set_draw_func(move |area, cr, _, height| {
            let factor = theme::ui_factor();
            if let Some(x) = header.marker.get() {
                let (red, green, blue, alpha) = theme::rgba(Token::AccentBright);
                cr.set_source_rgba(red, green, blue, alpha);
                cr.set_line_width(2.0 * factor);
                cr.move_to(x, 0.0);
                cr.line_to(x, f64::from(height));
                cr.stroke().ok();
            }
            let hover = header.hover.get();
            let Some(boundaries) = header.boundaries(area.upcast_ref()) else {
                return;
            };
            for (boundary, x) in boundaries {
                let active = hover.active == Some(boundary);
                if !hover.inside && !active {
                    continue;
                }
                let token = if active {
                    Token::AccentBright
                } else {
                    Token::Accent
                };
                let (red, green, blue, alpha) = theme::rgba(token);
                cr.set_source_rgba(red, green, blue, if active { alpha } else { alpha * 0.55 });
                cr.set_line_width((if active { 2.0 } else { 1.0 }) * factor);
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

/// Apply a divider drag to the two columns it separates.
///
/// Last is flexible, so its on-screen width can exceed the bounded saved
/// preference. The saved preference stays compatible with existing ui.toml
/// files while the flexible allocation absorbs the difference.
pub(crate) fn resized_columns(
    start: &WatchColumns,
    left: WatchColumn,
    right: WatchColumn,
    delta: i32,
    actual_left: i32,
    actual_right: i32,
) -> WatchColumns {
    let max = WatchColumns::MAX;
    // Last is flexible: its on-screen allocation may already exceed the bound
    // its saved preference is clamped to, so its maximum cannot limit the
    // drag. The saved width is still clamped by `set_width`.
    let left_max = if left == WatchColumn::Last {
        i32::MAX
    } else {
        max
    };
    let right_max = if right == WatchColumn::Last {
        i32::MAX
    } else {
        max
    };
    let delta = clamp_delta(
        delta,
        (WatchColumns::min_width(left) - actual_left).max(actual_right - right_max),
        (left_max - actual_left).min(actual_right - WatchColumns::min_width(right)),
    );
    let mut columns = start.clone();
    columns.set_width(left, actual_left + delta);
    columns.set_width(right, actual_right - delta);
    columns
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

    fn apply_widths(&self, widths: WatchColumns) {
        {
            let mut state = self.state.borrow_mut();
            state.settings.watch_columns = widths.clone();
        }
        for entry in self.rows.borrow().values() {
            apply_widths(&entry.cells, &widths);
        }
        apply_widths(&self.column_header.cells, &widths);
        self.column_header.lines.queue_draw();
    }

    /// Store a new column order or visibility and show it.
    pub(crate) fn apply_columns(&self, columns: WatchColumns) {
        {
            let mut state = self.state.borrow_mut();
            if state.settings.watch_columns == columns {
                return;
            }
            state.settings.watch_columns = columns;
        }
        self.relayout_columns();
        self.save();
        // A newly visible metric column needs its values.
        watch_sort_data::refresh_soon(true);
    }

    /// Re-attach every cell to the saved order. Rows keep their labels, so no
    /// quote, flash, or earnings state is lost.
    pub(crate) fn relayout_columns(&self) {
        let columns = self.state.borrow().settings.watch_columns.clone();
        self.column_header.relayout(&columns);
        for entry in self.rows.borrow().values() {
            entry.relayout(&columns);
        }
        paint_metrics(&self.rows, &self.state.borrow());
        self.sync_symbol_group();
    }

    pub(crate) fn install_column_drags(&self) {
        let header = self.column_header.clone();
        header.install_menu(self);
        if crate::gui::dev_actions::enabled() {
            PROBE.with(|slot| *slot.borrow_mut() = Some((header.clone(), self.rows.clone())));
        }

        let active: Rc<RefCell<Option<HeaderDrag>>> = Rc::new(RefCell::new(None));
        let motion = gtk4::EventControllerMotion::new();
        {
            let header = header.clone();
            let active = active.clone();
            let bar = header.bar.clone();
            motion.connect_motion(move |_, x, _y| {
                let drag = active.borrow().clone();
                // Keep the active divider visible for the whole resize; a
                // reorder drag shows its own insertion marker instead.
                let hovered = match &drag {
                    Some(HeaderDrag::Resize { boundary, .. }) => Some(*boundary),
                    Some(HeaderDrag::Reorder { .. }) => None,
                    None => header.boundary_at(x),
                };
                header.set_hover(true, hovered);
                let cursor = match drag {
                    Some(HeaderDrag::Resize { .. }) => "col-resize",
                    Some(HeaderDrag::Reorder { .. }) => "grabbing",
                    None if header.boundary_at(x).is_some() => "col-resize",
                    None if header
                        .column_at(x)
                        .is_some_and(|column| column != WatchColumn::Symbol) =>
                    {
                        "grab"
                    }
                    None => "default",
                };
                bar.set_cursor_from_name(Some(cursor));
            });
        }
        {
            let header = header.clone();
            let active = active.clone();
            let bar = header.bar.clone();
            motion.connect_leave(move |_| {
                if active.borrow().is_none() {
                    header.set_hover(false, None);
                }
                bar.set_cursor_from_name(Some("default"));
            });
        }
        header.bar.add_controller(motion);

        let gesture = gtk4::GestureDrag::new();
        gesture.set_button(1);
        {
            let ctx = self.clone();
            let header = header.clone();
            let active = active.clone();
            gesture.connect_drag_begin(move |_, start_x, _| {
                if let Some(boundary) = header.boundary_at(start_x) {
                    header.set_hover(true, Some(boundary));
                    let columns = ctx.state.borrow().settings.watch_columns.clone();
                    *active.borrow_mut() = Some(HeaderDrag::Resize {
                        boundary,
                        columns,
                        actual: header.actual_widths(),
                    });
                    return;
                }
                // A drag on a column itself reorders it; Symbol is pinned.
                if let Some(column) = header.column_at(start_x) {
                    if column != WatchColumn::Symbol {
                        header.bar.set_cursor_from_name(Some("grabbing"));
                        *active.borrow_mut() = Some(HeaderDrag::Reorder { column, start_x });
                    }
                }
            });
        }
        {
            let ctx = self.clone();
            let header = header.clone();
            let active = active.clone();
            gesture.connect_drag_update(move |_, offset_x, _| {
                let Some(drag) = active.borrow().clone() else {
                    return;
                };
                match drag {
                    HeaderDrag::Resize {
                        boundary,
                        columns,
                        actual,
                    } => {
                        let (Some(left), Some(right)) = (
                            header.visible.borrow().get(boundary.index).copied(),
                            header.visible.borrow().get(boundary.index + 1).copied(),
                        ) else {
                            return;
                        };
                        let width = |column: WatchColumn| {
                            actual
                                .iter()
                                .find(|(candidate, _)| *candidate == column)
                                .map(|(_, width)| *width)
                                .unwrap_or(columns.width(column))
                        };
                        let delta = (offset_x / theme::ui_factor()).round() as i32;
                        ctx.apply_widths(resized_columns(
                            &columns,
                            left,
                            right,
                            delta,
                            width(left),
                            width(right),
                        ));
                    }
                    HeaderDrag::Reorder { start_x, .. } => {
                        let (_, edge) = header.drop_target(start_x + offset_x);
                        header.set_marker(edge);
                    }
                }
            });
        }
        {
            let ctx = self.clone();
            let header = header.clone();
            let active = active.clone();
            gesture.connect_drag_end(move |_, offset_x, _| {
                let Some(drag) = active.borrow_mut().take() else {
                    header.set_hover(true, None);
                    return;
                };
                match drag {
                    HeaderDrag::Resize { .. } => ctx.save(),
                    HeaderDrag::Reorder { column, start_x } => {
                        header.set_marker(None);
                        let (before, _) = header.drop_target(start_x + offset_x);
                        let mut columns = ctx.state.borrow().settings.watch_columns.clone();
                        if columns.move_column(column, before) {
                            ctx.apply_columns(columns);
                        }
                    }
                }
                header.set_hover(true, None);
                header.bar.set_cursor_from_name(Some("grab"));
            });
        }
        header.bar.add_controller(gesture);
    }
}

#[cfg(test)]
mod tests;
