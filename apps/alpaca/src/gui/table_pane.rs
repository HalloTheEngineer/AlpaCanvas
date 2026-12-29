//! Positions/orders table pane and its compact header.

use crate::gui::tables::{
    open_table_reference, order_columns_compact, position_columns_compact, table_page,
};
use crate::gui::widgets::rail_button;
use crate::gui::AppState;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Button, Label, ListBox, Orientation, Stack, ToggleButton};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) struct TablePane {
    pub(crate) panel: gtk4::Box,
    pub(crate) stack: Stack,
    pub(crate) header: gtk4::Box,
    pub(crate) title: Label,
    pub(crate) positions_tab: ToggleButton,
    pub(crate) orders_tab: ToggleButton,
    pub(crate) detail_button: Button,
    pub(crate) positions_list: ListBox,
    pub(crate) orders_list: ListBox,
    pub(crate) positions_content: gtk4::Box,
    pub(crate) orders_content: gtk4::Box,
}

pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    window: &ApplicationWindow,
    tradingview: bool,
) -> TablePane {
    let (positions_page, positions_list, positions_content) =
        table_page(&position_columns_compact());
    let (orders_page, orders_list, orders_content) = table_page(&order_columns_compact());

    let stack = Stack::new();
    stack.add_named(&positions_page, Some("positions"));
    stack.add_named(&orders_page, Some("orders"));
    stack.set_visible_child_name("positions");

    let title = Label::new(Some("POSITIONS"));
    title.add_css_class("panel-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    let detail_button = Button::with_label("Full");
    detail_button.add_css_class("flat");
    detail_button.add_css_class("table-detail-button");
    detail_button.set_tooltip_text(Some("Open the full positions and orders table"));
    {
        let st = state.clone();
        let parent = window.clone();
        detail_button.connect_clicked(move |_| open_table_reference(&parent, &st));
    }
    let positions_tab = rail_button("view-grid-symbolic", "Positions");
    let orders_tab = rail_button("view-sort-ascending-symbolic", "Orders");
    let header = gtk4::Box::new(Orientation::Horizontal, 6);
    header.add_css_class("panel-header");
    if tradingview {
        header.append(&positions_tab);
        header.append(&orders_tab);
    }
    header.append(&title);
    header.append(&detail_button);

    let panel = gtk4::Box::new(Orientation::Vertical, 0);
    panel.add_css_class("table-panel");
    panel.append(&header);
    panel.append(&stack);

    TablePane {
        panel,
        stack,
        header,
        title,
        positions_tab,
        orders_tab,
        detail_button,
        positions_list,
        orders_list,
        positions_content,
        orders_content,
    }
}
