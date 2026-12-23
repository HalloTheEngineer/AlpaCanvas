//! tables.

use super::*;
use crate::gui::theme;
use alpa_theme::Token;

pub(crate) struct Cell {
    text: String,
    width: i32,
    right: bool,
    color: Option<String>,
    logo: Option<String>,
}

impl Cell {
    pub(crate) fn new(text: impl Into<String>, width: i32, right: bool) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: None,
            logo: None,
        }
    }

    pub(crate) fn symbol(text: impl Into<String>, width: i32) -> Self {
        let text = text.into();
        Self {
            text: text.clone(),
            width,
            right: false,
            color: None,
            logo: Some(text),
        }
    }

    pub(crate) fn colored(
        text: impl Into<String>,
        width: i32,
        right: bool,
        color: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: Some(color.into()),
            logo: None,
        }
    }
}

pub(crate) fn position_columns_compact() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 78, false),
        Cell::new("SIDE", 34, false),
        Cell::new("QTY", 48, true),
        Cell::new("LAST", 62, true),
        Cell::new("P&L%", 56, true),
    ]
}

pub(crate) fn position_columns_full() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 90, false),
        Cell::new("SIDE", 44, false),
        Cell::new("QTY", 56, true),
        Cell::new("AVG", 70, true),
        Cell::new("LAST", 70, true),
        Cell::new("MKT VAL", 90, true),
        Cell::new("UNREAL", 84, true),
        Cell::new("P&L%", 64, true),
        Cell::new("DAY%", 56, true),
    ]
}

pub(crate) fn order_columns_compact() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 78, false),
        Cell::new("SIDE", 34, false),
        Cell::new("TYPE", 48, false),
        Cell::new("QTY", 44, true),
        Cell::new("STATUS", 72, false),
    ]
}

pub(crate) fn order_columns_full() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 90, false),
        Cell::new("SIDE", 44, false),
        Cell::new("TYPE", 64, false),
        Cell::new("QTY", 56, true),
        Cell::new("FILLED", 56, true),
        Cell::new("LIMIT", 70, true),
        Cell::new("STATUS", 96, false),
        Cell::new("SUBMITTED", 120, false),
    ]
}

pub(crate) fn table_page(columns: &[Cell]) -> (gtk4::Box, ListBox, gtk4::Box) {
    let header = table_grid(columns, true);
    header.add_css_class("table-header");
    let separator = gtk4::Separator::new(Orientation::Horizontal);
    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);

    let scroll = scroll_window();
    crate::gui::scroll_motion::probe(&scroll, "table-vertical");
    scroll.set_child(Some(&list));
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_min_content_width(0);
    scroll.set_min_content_height(0);
    scroll.set_vexpand(true);

    list.add_css_class("data-table");
    let container = gtk4::Box::new(Orientation::Vertical, 0);
    container.add_css_class("table-page");
    container.append(&header);
    container.append(&separator);
    container.append(&scroll);

    let horizontal = scroll_window();
    crate::gui::scroll_motion::probe(&horizontal, "table-horizontal");
    horizontal.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    horizontal.set_min_content_width(0);
    horizontal.set_min_content_height(0);
    horizontal.set_child(Some(&container));
    horizontal.set_vexpand(true);

    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.add_css_class("table-page-scroll");
    page.set_vexpand(true);
    page.append(&horizontal);
    (page, list, container)
}

pub(crate) fn table_grid(cells: &[Cell], header: bool) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(10);
    grid.set_hexpand(true);
    grid.set_margin_start(12);
    grid.set_margin_end(12);
    grid.set_margin_top(if header { 6 } else { 2 });
    grid.set_margin_bottom(if header { 4 } else { 2 });

    let last = cells.len().saturating_sub(1);
    for (index, cell) in cells.iter().enumerate() {
        let label = Label::new(None);
        if header {
            label.set_text(&cell.text);
            label.add_css_class("table-heading");
        } else if let Some(color) = cell.color.as_deref() {
            label.set_markup(&format!(
                "<span foreground=\"{color}\">{}</span>",
                glib::markup_escape_text(&cell.text)
            ));
        } else {
            label.set_text(&cell.text);
        }
        label.set_xalign(if cell.right { 1.0 } else { 0.0 });
        label.set_ellipsize(pango::EllipsizeMode::End);
        if !header {
            label.add_css_class("monospace");
        }

        if let Some(symbol) = &cell.logo {
            let content = gtk4::Box::new(Orientation::Horizontal, 6);
            crate::gui::ui_scale::size_request(&content, cell.width, -1);
            content.append(&logos::widget(symbol, 18));
            crate::gui::ui_scale::size_request(&label, (cell.width - 24).max(1), -1);
            content.append(&label);
            if index == last {
                content.set_hexpand(true);
            }
            grid.attach(&content, index as i32, 0, 1, 1);
        } else {
            if header && index == 0 {
                label.set_margin_start(24);
                crate::gui::ui_scale::size_request(&label, (cell.width - 24).max(1), -1);
            } else {
                crate::gui::ui_scale::size_request(&label, cell.width, -1);
            }
            if index == last {
                label.set_hexpand(true);
            }
            grid.attach(&label, index as i32, 0, 1, 1);
        }
    }
    grid
}

pub(crate) fn clear_list(list: &ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

pub(crate) fn select_table_row(list: &ListBox, symbol: &str) {
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.widget_name() == symbol {
            list.select_row(Some(&row));
            return;
        }
        index += 1;
    }
}

pub(crate) fn add_empty_row(list: &ListBox, text: &str) {
    let row = ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let label = Label::new(Some(text));
    label.add_css_class("empty-row");
    label.set_xalign(0.0);
    label.set_margin_top(12);
    label.set_margin_bottom(12);
    label.set_margin_start(12);
    row.set_child(Some(&label));
    list.append(&row);
}

pub(crate) fn refresh_position_prices(state: &Rc<RefCell<AppState>>) -> bool {
    let mut state = state.borrow_mut();
    let quotes = state.quotes.clone();
    let mut changed = false;
    for position in &mut state.positions {
        let Some(quote) = quotes.get(position.symbol.as_str()).copied() else {
            continue;
        };
        if position.current_price == Some(quote.price) {
            continue;
        }
        position.current_price = Some(quote.price);
        let qty = position.qty;
        position.market_value = Some(quote.price * qty);
        if let Some(average) = position.avg_entry_price.filter(|value| !value.is_zero()) {
            position.unrealized_pl = Some((quote.price - average) * qty);
            let direction = if qty.is_sign_negative() {
                Decimal::NEGATIVE_ONE
            } else {
                Decimal::ONE
            };
            position.unrealized_plpc = Some((quote.price / average - Decimal::ONE) * direction);
        }
        if let Some(previous) = quote.last_close.filter(|value| !value.is_zero()) {
            position.change_today = Some((quote.price - previous) / previous);
        }
        changed = true;
    }
    changed
}

pub(crate) fn update_positions_list(list: &ListBox, positions: &[Position]) {
    let by_symbol = positions
        .iter()
        .map(|position| (position.symbol.as_str(), position))
        .collect::<HashMap<_, _>>();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if let Some(position) = by_symbol.get(row.widget_name().as_str()) {
            update_position_row(&row, position, false);
        }
        index += 1;
    }
}

pub(crate) fn update_position_row(row: &ListBoxRow, position: &Position, full: bool) {
    let Some(grid) = row
        .child()
        .and_then(|child| child.downcast::<gtk4::Grid>().ok())
    else {
        return;
    };
    let mut labels = Vec::new();
    let mut child = grid.first_child();
    while let Some(widget) = child {
        if let Some(label) = find_label(&widget) {
            labels.push(label);
        }
        child = widget.next_sibling();
    }
    let pl = position.unrealized_pl.unwrap_or_default();
    let color = if pl >= Decimal::ZERO {
        theme::up_hex()
    } else {
        theme::down_hex()
    };
    let plpc = position.unrealized_plpc.unwrap_or_default() * Decimal::from(100);
    if full {
        if let Some(label) = labels.get(4) {
            label.set_text(&money(position.current_price));
        }
        if let Some(label) = labels.get(5) {
            label.set_text(&money(position.market_value));
        }
        if let Some(label) = labels.get(6) {
            label.set_markup(&format!(
                "<span foreground=\"{color}\">{}</span>",
                glib::markup_escape_text(&signed(Some(pl)))
            ));
        }
        if let Some(label) = labels.get(7) {
            label.set_markup(&format!("<span foreground=\"{color}\">{plpc:+.2}%</span>"));
        }
        if let Some(label) = labels.get(8) {
            match position.day_pl_pct() {
                Some(day) => {
                    let day = day * Decimal::from(100);
                    let day_color = if day >= Decimal::ZERO {
                        theme::up_hex()
                    } else {
                        theme::down_hex()
                    };
                    label.set_markup(&format!(
                        "<span foreground=\"{day_color}\">{day:+.2}%</span>"
                    ));
                }
                None => label.set_text("—"),
            }
        }
    } else {
        if let Some(label) = labels.get(3) {
            label.set_text(&money(position.current_price));
        }
        if let Some(label) = labels.get(4) {
            label.set_markup(&format!("<span foreground=\"{color}\">{plpc:+.2}%</span>"));
        }
    }
}

pub(crate) fn find_label(widget: &gtk4::Widget) -> Option<Label> {
    if let Some(label) = widget.clone().downcast_ref::<Label>() {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(label) = find_label(&widget) {
            return Some(label);
        }
        child = widget.next_sibling();
    }
    None
}

pub(crate) fn fill_positions(list: &ListBox, positions: &[Position]) {
    fill_positions_mode(list, positions, false);
}

pub(crate) fn fill_positions_full(list: &ListBox, positions: &[Position]) {
    fill_positions_mode(list, positions, true);
}

pub(crate) fn fill_positions_mode(list: &ListBox, positions: &[Position], full: bool) {
    clear_list(list);
    if positions.is_empty() {
        add_empty_row(list, "No open positions");
        return;
    }

    let mut sorted: Vec<&Position> = positions.iter().collect();
    sorted.sort_by(|a, b| {
        b.market_value
            .unwrap_or_default()
            .abs()
            .cmp(&a.market_value.unwrap_or_default().abs())
    });

    for (index, position) in sorted.into_iter().enumerate() {
        let pl = position.unrealized_pl.unwrap_or_default();
        let color = if pl >= Decimal::ZERO {
            theme::hex(Token::Up)
        } else {
            theme::hex(Token::Down)
        };
        let plpc = position.unrealized_plpc.unwrap_or_default() * Decimal::from(100);
        let side = position.side.clone().unwrap_or_else(|| "long".to_string());
        let day = position
            .day_pl_pct()
            .map(|value| value * Decimal::from(100));
        let day_text = day.map_or_else(|| "—".to_string(), |value| format!("{value:+.2}%"));
        let day_color = day.map_or_else(
            || theme::hex(Token::Muted),
            |value| {
                if value >= Decimal::ZERO {
                    theme::hex(Token::Up)
                } else {
                    theme::hex(Token::Down)
                }
            },
        );

        let cells = if full {
            vec![
                Cell::symbol(position.symbol.as_str(), 90),
                Cell::new(side, 44, false),
                Cell::new(format_qty(position.qty), 56, true),
                Cell::new(money(position.avg_entry_price), 70, true),
                Cell::new(money(position.current_price), 70, true),
                Cell::new(money(position.market_value), 90, true),
                Cell::colored(signed(Some(pl)), 84, true, color.clone()),
                Cell::colored(format!("{plpc:+.2}%"), 64, true, color),
                Cell::colored(day_text, 56, true, day_color),
            ]
        } else {
            vec![
                Cell::symbol(position.symbol.as_str(), 78),
                Cell::new(side, 34, false),
                Cell::new(format_qty(position.qty), 48, true),
                Cell::new(money(position.current_price), 62, true),
                Cell::colored(format!("{plpc:+.2}%"), 56, true, color),
            ]
        };

        let row = ListBoxRow::new();
        row.set_widget_name(position.symbol.as_str());
        row.add_css_class("data-row");
        row.add_css_class(if index % 2 == 0 {
            "data-row-even"
        } else {
            "data-row-odd"
        });
        row.set_child(Some(&table_grid(&cells, false)));
        list.append(&row);
    }
    list.unselect_all();
}

pub(crate) fn fill_orders(list: &ListBox, orders: &[Order]) {
    fill_orders_mode(list, orders, false);
}

pub(crate) fn fill_orders_full(list: &ListBox, orders: &[Order]) {
    fill_orders_mode(list, orders, true);
}

pub(crate) fn fill_orders_mode(list: &ListBox, orders: &[Order], full: bool) {
    clear_list(list);
    if orders.is_empty() {
        add_empty_row(list, "No open orders");
        return;
    }

    let mut sorted: Vec<&Order> = orders.iter().collect();
    sorted.sort_by_key(|order| std::cmp::Reverse(order.submitted_at));

    for (index, order) in sorted.into_iter().enumerate() {
        let status = order.status.clone().unwrap_or(OrderStatus::Unknown);

        let cells = if full {
            vec![
                Cell::symbol(order.symbol.as_str(), 90),
                Cell::new(order.side.to_string(), 44, false),
                Cell::new(order.order_type.to_string(), 64, false),
                Cell::new(format_qty(order.qty.unwrap_or_default()), 56, true),
                Cell::new(format_qty(order.filled_qty.unwrap_or_default()), 56, true),
                Cell::new(money(order.limit_price), 70, true),
                order_status_cell(&status, 96),
                Cell::new(
                    order
                        .submitted_at
                        .map(alpa_chart::et_datetime)
                        .unwrap_or_else(|| "—".to_string()),
                    120,
                    false,
                ),
            ]
        } else {
            vec![
                Cell::symbol(order.symbol.as_str(), 78),
                Cell::new(order.side.to_string(), 34, false),
                Cell::new(order.order_type.to_string(), 48, false),
                Cell::new(format_qty(order.qty.unwrap_or_default()), 44, true),
                order_status_cell(&status, 72),
            ]
        };

        let row = ListBoxRow::new();
        row.set_widget_name(order.symbol.as_str());
        row.add_css_class("data-row");
        row.add_css_class(if index % 2 == 0 {
            "data-row-even"
        } else {
            "data-row-odd"
        });
        row.set_child(Some(&table_grid(&cells, false)));
        list.append(&row);
    }
    list.unselect_all();
}

pub(crate) fn order_status_cell(status: &OrderStatus, width: i32) -> Cell {
    let text = status.to_string();
    match status {
        OrderStatus::Filled => Cell::colored(text, width, false, theme::hex(Token::OrderFilled)),
        OrderStatus::Rejected | OrderStatus::Canceled | OrderStatus::Expired => {
            Cell::colored(text, width, false, theme::hex(Token::OrderCanceled))
        }
        _ => Cell::new(text, width, false),
    }
}

pub(crate) fn format_qty(value: Decimal) -> String {
    value.normalize().to_string()
}

pub(crate) fn open_table_reference(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>) {
    let frame = chrome::dialog(
        parent,
        "Positions and orders",
        1060,
        620,
        true,
        false,
        false,
    );
    let dialog = frame.window.clone();

    let (positions_page, positions_list, _) = table_page(&position_columns_full());
    let (orders_page, orders_list, _) = table_page(&order_columns_full());

    let stack = Stack::new();
    stack.add_named(&positions_page, Some("positions"));
    stack.add_named(&orders_page, Some("orders"));
    stack.set_visible_child_name("positions");

    let positions_tab = ToggleButton::with_label("Positions");
    positions_tab.add_css_class("data-tab");
    positions_tab.set_active(true);
    let orders_tab = ToggleButton::with_label("Orders");
    orders_tab.add_css_class("data-tab");
    orders_tab.set_group(Some(&positions_tab));
    {
        let stack = stack.clone();
        positions_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("positions");
            }
        });
    }
    {
        let stack = stack.clone();
        orders_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("orders");
            }
        });
    }
    let tabs = gtk4::Box::new(Orientation::Horizontal, 0);
    tabs.add_css_class("table-tabs");
    tabs.append(&positions_tab);
    tabs.append(&orders_tab);

    frame.content.append(&tabs);
    frame.content.append(&stack);

    {
        let state = state.borrow();
        fill_positions_full(&positions_list, &state.positions);
        fill_orders_full(&orders_list, &state.orders);
        positions_tab.set_label(&format!("Positions ({})", state.positions.len()));
        orders_tab.set_label(&format!("Orders ({})", state.orders.len()));
    }

    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}
