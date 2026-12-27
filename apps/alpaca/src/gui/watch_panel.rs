//! Watchlist content pane, header, rail entries, and open/close slots.

use super::*;

pub(crate) struct WatchPanelParts {
    pub(crate) rows: WatchRows,
    pub(crate) watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    pub(crate) watch_body: gtk4::Stack,
    pub(crate) next_id: Rc<StdCell<u64>>,
    pub(crate) status: Label,
    pub(crate) watch_header_dot: Label,
    pub(crate) watch_header_label: Label,
    pub(crate) watch_header_name: Label,
    pub(crate) watch_selector: gtk4::MenuButton,
    pub(crate) watch_selector_body: gtk4::Box,
    pub(crate) add_ticker: Button,
    pub(crate) watch_rail_entries: gtk4::Box,
    pub(crate) column_header: WatchColumnHeader,
    pub(crate) sort_controls: watch_sort_ui::WatchSortControls,
    pub(crate) selected_watch_id: Rc<StdCell<u64>>,
    pub(crate) right_open: Rc<StdCell<bool>>,
    pub(crate) open_right_slot: OpenRightSlot,
    pub(crate) close_right_slot: OpenRightSlot,
    pub(crate) open_right_for_ctx: Rc<dyn Fn()>,
    pub(crate) close_right_for_ctx: Rc<dyn Fn()>,
    pub(crate) watch_panel: gtk4::Box,
    pub(crate) watch_scroll: gtk4::ScrolledWindow,
}

pub(crate) fn build_watch_panel(
    state: &Rc<RefCell<AppState>>,
    next_watch_id: u64,
) -> WatchPanelParts {
    let rows: WatchRows = Rc::new(RefCell::new(HashMap::new()));
    let watches: Rc<RefCell<HashMap<u64, WatchListUi>>> = Rc::new(RefCell::new(HashMap::new()));
    let watch_body = gtk4::Stack::new();
    watch_body.set_hhomogeneous(false);
    watch_body.set_vhomogeneous(false);
    watch_body.set_interpolate_size(true);
    watch_body.set_transition_duration(160);
    watch_body.add_css_class("watch-list-body");
    let next_id = Rc::new(StdCell::new(next_watch_id));

    let status = Label::new(Some("starting…"));
    status.set_xalign(0.0);
    status.set_hexpand(true);
    status.set_ellipsize(pango::EllipsizeMode::End);
    status.set_margin_start(14);
    status.set_margin_end(8);
    status.set_margin_top(6);
    status.set_margin_bottom(6);

    let tradingview = state.borrow().look == ui_state::Look::TradingView;
    let watch_header_dot = Label::new(None);
    watch_header_dot.add_css_class("watch-header-dot");
    watch_header_dot.set_xalign(0.0);
    let watch_header_label = Label::new(Some("Watchlists"));
    watch_header_label.add_css_class("panel-title");
    watch_header_label.add_css_class("watch-header-label");
    watch_header_label.set_xalign(0.0);
    watch_header_label.set_hexpand(true);
    watch_header_label.set_ellipsize(pango::EllipsizeMode::End);
    let watch_header_name = Label::new(None);
    watch_header_name.add_css_class("watch-picker-name");
    watch_header_name.set_xalign(0.0);
    watch_header_name.set_ellipsize(pango::EllipsizeMode::End);
    watch_header_name.set_max_width_chars(18);
    let picker_chevron = Image::from_icon_name("pan-down-symbolic");
    picker_chevron.add_css_class("watch-picker-chevron");
    let picker_row = gtk4::Box::new(Orientation::Horizontal, 6);
    picker_row.set_valign(gtk4::Align::Center);
    if tradingview {
        picker_row.append(&watch_header_dot);
        picker_row.append(&watch_header_name);
        picker_row.append(&picker_chevron);
    }
    let watch_selector = gtk4::MenuButton::new();
    watch_selector.add_css_class("flat");
    watch_selector.add_css_class("tv-watch-picker");
    watch_selector.set_child(Some(&picker_row));
    watch_selector.set_tooltip_text(Some("Switch watchlist"));
    watch_selector.set_visible(tradingview);
    let watch_selector_body = gtk4::Box::new(Orientation::Vertical, 4);
    watch_selector_body.add_css_class("watch-selector-popover");
    let selector_popover = gtk4::Popover::new();
    selector_popover.add_css_class("watch-selector");
    selector_popover.set_child(Some(&watch_selector_body));
    watch_selector.set_popover(Some(&selector_popover));

    let add_ticker = Button::from_icon_name("list-add-symbolic");
    add_ticker.add_css_class("flat");
    add_ticker.add_css_class("watch-header-button");
    add_ticker.set_tooltip_text(Some("Add the current chart symbol"));
    let watch_header = gtk4::Box::new(Orientation::Horizontal, 6);
    watch_header.add_css_class("watch-panel-header");
    watch_header.set_margin_top(10);
    watch_header.set_margin_bottom(6);
    watch_header.set_margin_start(12);
    watch_header.set_margin_end(8);
    if tradingview {
        watch_header.append(&watch_header_label);
        watch_header.append(&watch_selector);
    } else {
        watch_header.append(&watch_header_dot);
        watch_header.append(&watch_header_label);
    }
    let sort_controls = watch_sort_ui::build(state);
    let selected_watch_id = {
        let state = state.borrow();
        let saved = state.layout.watchlist_name(&state.watchlists);
        state
            .watchlists
            .iter()
            .find(|list| saved.as_deref() == Some(list.name.as_str()))
            .or_else(|| state.watchlists.first())
            .map(|list| list.id)
            .unwrap_or(0)
    };
    let selected_watch_id = Rc::new(StdCell::new(selected_watch_id));
    let snapshots = watch_snapshots::build(state, &selected_watch_id);
    watch_header.append(&add_ticker);
    watch_header.append(&snapshots.button);
    watch_header.append(&sort_controls.button);
    let (column_bar, column_header) = build_column_header(state.borrow().watch_columns);

    let rail_spacing = if tradingview { 2 } else { 6 };
    let watch_rail_entries = gtk4::Box::new(Orientation::Vertical, rail_spacing);
    watch_rail_entries.add_css_class("watch-rail-entries");
    let right_open = Rc::new(StdCell::new(state.borrow().layout.watch_open));
    let open_right_slot: OpenRightSlot = Rc::new(RefCell::new(None));
    let open_right_for_ctx: Rc<dyn Fn()> = Rc::new({
        let slot = open_right_slot.clone();
        move || {
            if let Some(open) = slot.borrow().as_ref() {
                open();
            }
        }
    });
    let close_right_slot: OpenRightSlot = Rc::new(RefCell::new(None));
    let close_right_for_ctx: Rc<dyn Fn()> = Rc::new({
        let slot = close_right_slot.clone();
        move || {
            if let Some(close) = slot.borrow().as_ref() {
                close();
            }
        }
    });

    let watch_scroll = scroll_window();
    crate::gui::scroll_motion::probe(&watch_scroll, "watchlist");
    watch_scroll.set_child(Some(&watch_body));
    watch_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    watch_scroll.set_vexpand(true);

    let watch_panel = gtk4::Box::new(Orientation::Vertical, 0);
    watch_panel.add_css_class("watch-panel");
    watch_panel.append(&watch_header);
    watch_panel.append(&column_bar);
    watch_panel.append(&watch_scroll);

    WatchPanelParts {
        rows,
        watches,
        watch_body,
        next_id,
        status,
        watch_header_dot,
        watch_header_label,
        watch_header_name,
        watch_selector,
        watch_selector_body,
        add_ticker,
        watch_rail_entries,
        column_header,
        sort_controls,
        selected_watch_id,
        right_open,
        open_right_slot,
        close_right_slot,
        open_right_for_ctx,
        close_right_for_ctx,
        watch_panel,
        watch_scroll,
    }
}

fn build_column_header(columns: ui_state::WatchColumns) -> (gtk4::Box, WatchColumnHeader) {
    let symbol = Label::new(Some("Symbol"));
    symbol.set_xalign(0.0);
    symbol.add_css_class("watch-column-heading");
    let symbol_group = gtk4::SizeGroup::new(gtk4::SizeGroupMode::Horizontal);
    symbol_group.add_widget(&symbol);
    let last = column_heading("Last", columns.last);
    last.set_hexpand(true);
    let chg = column_heading("Chg%", columns.chg);
    let ext = column_heading("Ext", columns.ext);
    let earn = column_heading("Next", columns.earn);
    earn.set_tooltip_text(Some("Next scheduled earnings (Webull guest calendar)"));
    // Webull is opt-in; without it the column would only ever show an em dash.
    earn.set_visible(crate::research::webull_earnings_visible());
    let grid = super::watch_columns::column_grid();
    grid.set_hexpand(true);
    grid.set_margin_top(3);
    grid.set_margin_bottom(2);
    let gutter = gtk4::Box::new(Orientation::Horizontal, 0);
    crate::gui::ui_scale::size_request(&gutter, super::watch_columns::LOGO_CELL_WIDTH, -1);
    grid.attach(&gutter, 0, 0, 1, 1);
    grid.attach(&symbol, 1, 0, 1, 1);
    grid.attach(&last, 2, 0, 1, 1);
    grid.attach(&chg, 3, 0, 1, 1);
    grid.attach(&ext, 4, 0, 1, 1);
    grid.attach(&earn, 5, 0, 1, 1);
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
    (
        bar.clone(),
        WatchColumnHeader::new(bar, last, chg, ext, earn, lines, symbol_group),
    )
}

fn column_heading(text: &str, width: i32) -> Label {
    let label = Label::new(Some(text));
    label.set_xalign(1.0);
    crate::gui::ui_scale::size_request(&label, width, -1);
    label.add_css_class("watch-column-heading");
    label
}
