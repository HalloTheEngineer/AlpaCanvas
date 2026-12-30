//! Building a single watchlist row and its in-row interactions.

use crate::gui::app::{MoveWatch, QuotePhase, RemoveWatch, WatchDrag};
use crate::gui::logos;
use crate::gui::state as ui_state;
use gtk4::glib;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Button, Label, ListBox, ListBoxRow, Orientation};
use rust_decimal::Decimal;
use std::cell::Cell as StdCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::gui::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChangeDirection {
    Up,
    Down,
}

impl ChangeDirection {
    fn css_class(self) -> &'static str {
        match self {
            Self::Up => "flash-up",
            Self::Down => "flash-down",
        }
    }
}

thread_local! {
    static FLASH_ENABLED: StdCell<bool> = const { StdCell::new(true) };
}

pub(crate) fn set_flash_enabled(enabled: bool) {
    FLASH_ENABLED.with(|value| value.set(enabled));
}

pub(crate) struct WatchRow {
    pub(crate) row: ListBoxRow,
    pub(crate) symbol: String,
    pub(crate) symbol_label: Label,
    pub(crate) price: Label,
    pub(crate) change: Label,
    pub(crate) extended: Label,
    /// Next scheduled earnings, filled by the watch earnings refresh.
    pub(crate) earnings: Label,
    /// Every column's cell, so a reorder or a hide moves labels instead of
    /// rebuilding the row and losing its quote and flash state.
    pub(crate) cells: HashMap<ui_state::WatchColumn, Label>,
    pub(crate) grid: gtk4::Grid,
    flash_token: Rc<StdCell<u64>>,
}

impl WatchRow {
    /// Re-attach the cells to the saved column order and visibility.
    pub(crate) fn relayout(&self, columns: &ui_state::WatchColumns) {
        super::watch_columns::attach_cells(&self.grid, &self.cells, columns);
        super::watch_columns::apply_widths(&self.cells, columns);
    }

    /// Fill one metric column. A missing metric keeps its em dash.
    pub(crate) fn set_metric(&self, column: ui_state::WatchColumn, text: &str) {
        if let Some(cell) = self.cells.get(&column) {
            cell.set_text(text);
        }
    }

    /// Briefly tint the row after a quote change, then fade back out.
    pub(crate) fn flash(&self, direction: ChangeDirection) {
        if !FLASH_ENABLED.with(StdCell::get) {
            return;
        }
        let Some(settings) = gtk4::Settings::default() else {
            return;
        };
        if !settings.is_gtk_enable_animations() {
            return;
        }
        let token = self.flash_token.get().wrapping_add(1);
        self.flash_token.set(token);
        self.row.remove_css_class("flash-up");
        self.row.remove_css_class("flash-down");
        let class = direction.css_class();
        let row = self.row.clone();
        let token_cell = self.flash_token.clone();
        // Re-add on idle so an update during an active flash starts a new
        // fade-in instead of leaving the class already applied.
        glib::idle_add_local_once(move || {
            if token_cell.get() != token {
                return;
            }
            row.add_css_class(class);
            let row = row.clone();
            let token_cell = token_cell.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
                if token_cell.get() == token {
                    row.remove_css_class(class);
                }
            });
        });
    }
}

pub(crate) fn watchlist_color(id: u64) -> String {
    theme::series_hex(id as usize)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn add_watch_row(
    list: &ListBox,
    list_id: u64,
    symbol: &str,
    columns: ui_state::WatchColumns,
    on_remove: &RemoveWatch,
    on_move: &MoveWatch,
    on_drag: &WatchDrag,
    on_overview: &Rc<dyn Fn(&str)>,
) -> WatchRow {
    let row = super::watchlist_motion::AnimatedRow::new();
    row.set_widget_name(symbol);
    row.add_css_class("watch-row");
    row.set_tooltip_text(Some(
        "Click to show on a Chart\nMiddle-click to open a new Chart tab\nRight-click for watchlist actions",
    ));

    let grid = super::watch_columns::column_grid();
    grid.set_margin_top(3);
    grid.set_margin_bottom(3);
    grid.set_hexpand(true);
    grid.set_valign(gtk4::Align::Center);

    let logo = logos::widget(symbol, 16);
    logo.set_valign(gtk4::Align::Center);
    let logo_cell = gtk4::Box::new(Orientation::Horizontal, 0);
    crate::gui::ui_scale::size_request(&logo_cell, super::watch_columns::LOGO_CELL_WIDTH, -1);
    logo_cell.append(&logo);

    let symbol_label = Label::new(Some(symbol));
    symbol_label.set_xalign(0.0);
    symbol_label.set_valign(gtk4::Align::Center);
    symbol_label.add_css_class("watch-symbol");
    // Full symbol text is a hard content requirement. The shared size group
    // reserves it before the flexible Last column receives spare width.
    symbol_label.set_ellipsize(pango::EllipsizeMode::None);
    symbol_label.set_max_width_chars(-1);

    let price = Label::new(Some("—"));
    price.set_xalign(1.0);
    price.set_valign(gtk4::Align::Center);
    price.add_css_class("watch-price");
    price.set_hexpand(true);
    price.set_ellipsize(pango::EllipsizeMode::End);
    price.set_max_width_chars(8);
    crate::gui::ui_scale::size_request(&price, columns.last, -1);

    let change = Label::new(None);
    change.set_xalign(1.0);
    change.set_valign(gtk4::Align::Center);
    change.add_css_class("watch-change");
    change.set_ellipsize(pango::EllipsizeMode::End);
    change.set_max_width_chars(7);
    crate::gui::ui_scale::size_request(&change, columns.chg, -1);

    let extended = Label::new(None);
    extended.set_xalign(1.0);
    extended.set_valign(gtk4::Align::Center);
    extended.add_css_class("watch-ext");
    extended.set_ellipsize(pango::EllipsizeMode::End);
    extended.set_max_width_chars(7);
    crate::gui::ui_scale::size_request(&extended, columns.ext, -1);

    let earnings = Label::new(Some("—"));
    earnings.set_xalign(1.0);
    earnings.set_valign(gtk4::Align::Center);
    earnings.add_css_class("watch-earn");
    earnings.set_ellipsize(pango::EllipsizeMode::End);
    earnings.set_max_width_chars(8);
    crate::gui::ui_scale::size_request(&earnings, columns.earn, -1);
    earnings.set_tooltip_text(Some("Next scheduled earnings (Webull guest calendar)"));

    let mut cells = HashMap::new();
    cells.insert(ui_state::WatchColumn::Symbol, symbol_label.clone());
    cells.insert(ui_state::WatchColumn::Last, price.clone());
    cells.insert(ui_state::WatchColumn::Change, change.clone());
    cells.insert(ui_state::WatchColumn::Extended, extended.clone());
    cells.insert(ui_state::WatchColumn::Earnings, earnings.clone());
    // The optional metric columns start empty; the metric refresh fills them.
    for column in [
        ui_state::WatchColumn::Volume,
        ui_state::WatchColumn::AverageVolume,
        ui_state::WatchColumn::RelativeVolume,
        ui_state::WatchColumn::MarketCap,
    ] {
        let cell = Label::new(Some("—"));
        cell.set_xalign(1.0);
        cell.set_valign(gtk4::Align::Center);
        cell.add_css_class("watch-metric");
        cell.set_ellipsize(pango::EllipsizeMode::End);
        cell.set_max_width_chars(8);
        crate::gui::ui_scale::size_request(&cell, columns.width(column), -1);
        cell.set_tooltip_text(Some(super::watch_columns::tooltip(column)));
        cells.insert(column, cell);
    }

    grid.attach(&logo_cell, 0, 0, 1, 1);
    grid.attach(&symbol_label, 1, 0, 1, 1);
    super::watch_columns::attach_cells(&grid, &cells, &columns);
    super::watch_columns::apply_widths(&cells, &columns);

    row.set_child(Some(&grid));
    list.append(&row);

    {
        let popover = gtk4::Popover::new();
        popover.set_parent(&row);
        popover.add_css_class("context-menu");
        let content = gtk4::Box::new(Orientation::Vertical, 2);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(6);
        content.set_margin_end(6);
        let overview = Button::with_label("Overview");
        overview.add_css_class("flat");
        overview.set_halign(gtk4::Align::Fill);
        let on_overview = on_overview.clone();
        let overview_symbol = symbol.to_string();
        let popover_for_overview = popover.clone();
        overview.connect_clicked(move |_| {
            popover_for_overview.popdown();
            on_overview(&overview_symbol);
        });
        content.append(&overview);
        let remove = Button::with_label(&format!("Remove {symbol}"));
        remove.add_css_class("flat");
        remove.set_halign(gtk4::Align::Fill);
        let on_remove = on_remove.clone();
        let symbol_owned = symbol.to_string();
        let popover_for_click = popover.clone();
        remove.connect_clicked(move |_| {
            popover_for_click.popdown();
            on_remove(list_id, &symbol_owned);
        });
        content.append(&remove);
        popover.set_child(Some(&content));

        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        let popover_for_menu = popover.clone();
        gesture.connect_pressed(move |gesture, _, x, y| {
            if gesture.current_button() == 3 {
                popover_for_menu
                    .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                popover_for_menu.popup();
            }
        });
        row.add_controller(gesture);
    }

    {
        let source = gtk4::DragSource::new();
        source.set_actions(gtk4::gdk::DragAction::MOVE);
        let drag_symbol = symbol.to_string();
        source.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(
                &drag_symbol.to_value(),
            ))
        });
        let on_drag_begin = on_drag.clone();
        source.connect_drag_begin(move |_, _| on_drag_begin(true));
        let on_drag = on_drag.clone();
        source.connect_drag_end(move |_, _, _| on_drag(false));
        row.add_controller(source);

        let target = gtk4::DropTarget::new(String::static_type(), gtk4::gdk::DragAction::MOVE);
        let target_symbol = symbol.to_string();
        let on_move = on_move.clone();
        let row_for_enter = row.clone();
        target.connect_enter(move |_, _, _| {
            row_for_enter.add_css_class("drop-target");
            gtk4::gdk::DragAction::MOVE
        });
        let row_for_leave = row.clone();
        target.connect_leave(move |_| {
            row_for_leave.remove_css_class("drop-target");
        });
        target.connect_drop(move |_, value, _, _| {
            if let Ok(source) = value.get::<String>() {
                if source != target_symbol {
                    on_move(list_id, &source, &target_symbol);
                    return true;
                }
            }
            false
        });
        row.add_controller(target);
    }

    WatchRow {
        row: row.upcast(),
        symbol: symbol.to_string(),
        symbol_label,
        price,
        change,
        extended,
        earnings,
        cells,
        grid,
        flash_token: Rc::new(StdCell::new(0)),
    }
}

pub(crate) fn set_watch_change(
    entry: &WatchRow,
    daily: Option<Decimal>,
    extended: Option<Decimal>,
    meta: super::updates::WatchQuoteMeta,
) {
    set_percent(&entry.change, daily);
    set_percent(&entry.extended, extended);
    let baseline = meta.baseline.map(|date| {
        format!(
            "Compared with the {date} regular close ({} feed)",
            meta.feed.as_api().to_uppercase()
        )
    });
    let session = match meta.phase {
        QuotePhase::PreMarket => "Pre-market",
        QuotePhase::AfterHours => "After-hours",
        QuotePhase::Regular => "Regular session",
        QuotePhase::Closed => "Closed",
    };
    let daily = if meta.phase == QuotePhase::Regular {
        "Daily move"
    } else {
        "Last regular-session move"
    };
    let daily_tip = baseline
        .as_ref()
        .map_or_else(|| daily.to_string(), |line| format!("{daily}. {line}"));
    entry.change.set_tooltip_text(Some(&daily_tip));
    let extended_tip =
        matches!(meta.phase, QuotePhase::PreMarket | QuotePhase::AfterHours).then(|| {
            baseline.as_ref().map_or_else(
                || format!("{session} move since the last regular close."),
                |line| format!("{session} move since the last regular close. {line}"),
            )
        });
    entry.extended.set_tooltip_text(extended_tip.as_deref());
}

fn set_percent(label: &Label, value: Option<Decimal>) {
    match value {
        Some(value) => label.set_markup(&super::updates::percent_markup(value)),
        None => label.set_text(""),
    }
}
