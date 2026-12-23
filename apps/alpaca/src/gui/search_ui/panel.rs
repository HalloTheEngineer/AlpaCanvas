//! GTK widgets for the centered asset-search modal.

use crate::gui::scroll_window;
use crate::gui::search::SearchCategory;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, Entry, FlowBox, FlowBoxChild, Label, ListBox, MenuButton, Orientation,
    Popover, ScrolledWindow, ToggleButton,
};

pub(crate) struct PanelWidgets {
    pub(crate) scrim: Button,
    pub(crate) panel: GtkBox,
    pub(crate) entry: Entry,
    pub(crate) clear: Button,
    pub(crate) chips: Vec<(SearchCategory, ToggleButton, FlowBoxChild)>,
    pub(crate) status: Label,
    pub(crate) scroll: ScrolledWindow,
    pub(crate) list: ListBox,
}

pub(crate) fn build(overlay: &gtk4::Overlay) -> PanelWidgets {
    let scrim = Button::new();
    scrim.add_css_class("asset-search-scrim");
    scrim.set_hexpand(true);
    scrim.set_vexpand(true);
    scrim.set_halign(gtk4::Align::Fill);
    scrim.set_valign(gtk4::Align::Fill);
    scrim.set_can_focus(false);
    scrim.set_focus_on_click(false);
    scrim.set_visible(false);
    overlay.add_overlay(&scrim);

    let panel = GtkBox::new(Orientation::Vertical, 0);
    panel.add_css_class("asset-search-panel");
    panel.set_halign(gtk4::Align::Center);
    panel.set_valign(gtk4::Align::Center);
    panel.set_visible(false);
    crate::gui::ui_scale::size_request(&panel, 920, 680);

    let header = GtkBox::new(Orientation::Horizontal, 8);
    header.add_css_class("asset-search-header");
    let entry = Entry::new();
    entry.set_widget_name("asset-search-input");
    entry.add_css_class("asset-search-input");
    entry.set_placeholder_text(Some("Search symbols and companies"));
    entry.set_hexpand(true);
    entry.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("system-search-symbolic"),
    );
    entry.set_icon_tooltip_text(gtk4::EntryIconPosition::Primary, Some("Asset search"));
    let clear = Button::with_label("Clear");
    clear.add_css_class("flat");
    clear.add_css_class("asset-search-clear");
    clear.set_tooltip_text(Some("Clear the current search"));
    clear.set_sensitive(false);
    let keyboard = MenuButton::new();
    keyboard.set_icon_name("input-keyboard-symbolic");
    keyboard.add_css_class("flat");
    keyboard.add_css_class("asset-search-keyboard");
    keyboard.set_tooltip_text(Some("Search keyboard shortcuts"));
    let shortcuts = Label::new(Some(
        "↑ / ↓  Move selection\nEnter  Open selected symbol\nMiddle-click  Open in a new Chart tab\nEsc  Close search",
    ));
    shortcuts.add_css_class("asset-search-shortcuts");
    shortcuts.set_xalign(0.0);
    let popover = Popover::new();
    popover.add_css_class("asset-search-shortcuts-popover");
    popover.set_child(Some(&shortcuts));
    keyboard.set_popover(Some(&popover));
    header.append(&entry);
    header.append(&clear);
    header.append(&keyboard);
    panel.append(&header);

    let categories = FlowBox::new();
    categories.add_css_class("asset-search-categories");
    categories.set_halign(gtk4::Align::Start);
    categories.set_hexpand(false);
    categories.set_selection_mode(gtk4::SelectionMode::None);
    categories.set_homogeneous(false);
    categories.set_row_spacing(6);
    categories.set_column_spacing(6);
    categories.set_min_children_per_line(1);
    categories.set_max_children_per_line(4);
    categories.set_margin_top(14);
    categories.set_margin_bottom(4);
    let mut chips = Vec::new();
    for category in SearchCategory::ALL {
        let button = ToggleButton::with_label(category.label());
        button.add_css_class("asset-search-category");
        button.set_halign(gtk4::Align::Start);
        button.set_active(category == SearchCategory::All);
        let child = FlowBoxChild::new();
        child.set_halign(gtk4::Align::Start);
        child.set_child(Some(&button));
        categories.append(&child);
        chips.push((category, button, child));
    }
    panel.append(&categories);

    let status = Label::new(Some("Type a symbol or company name"));
    status.add_css_class("asset-search-status");
    status.set_xalign(0.5);
    status.set_justify(gtk4::Justification::Center);
    status.set_wrap(true);
    status.set_vexpand(true);
    status.set_valign(gtk4::Align::Center);
    status.set_margin_start(8);
    status.set_margin_end(8);
    status.set_margin_top(12);
    status.set_margin_bottom(12);
    panel.append(&status);

    let scroll = scroll_window();
    crate::gui::scroll_motion::probe(&scroll, "asset-search-results");
    scroll.add_css_class("asset-search-scroll");
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_margin_top(4);
    scroll.set_visible(false);
    crate::gui::ui_scale::size_request(&scroll, -1, 240);
    let list = ListBox::new();
    list.add_css_class("asset-search-results");
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.set_can_focus(false);
    list.set_focus_on_click(false);
    list.set_tooltip_text(Some(
        "Click to show on a Chart\nMiddle-click to open a new Chart tab",
    ));
    scroll.set_child(Some(&list));
    panel.append(&scroll);

    let footer = Label::new(Some(
        "Click or Enter: current Chart  ·  Middle-click: new Chart tab  ·  Esc: close",
    ));
    footer.add_css_class("asset-search-footer");
    footer.set_xalign(0.0);
    footer.set_wrap(true);
    footer.set_margin_top(12);
    panel.append(&footer);
    overlay.add_overlay(&panel);

    PanelWidgets {
        scrim,
        panel,
        entry,
        clear,
        chips,
        status,
        scroll,
        list,
    }
}

pub(crate) fn fit(overlay: &gtk4::Overlay, panel: &GtkBox) {
    let factor = crate::gui::theme::ui_factor();
    let (width, height) =
        crate::gui::ui_scale::logical_size(overlay.width(), overlay.height(), factor);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let horizontal = if width >= 600.0 { 48.0 } else { 24.0 };
    let vertical = if height >= 500.0 { 48.0 } else { 24.0 };
    let panel_width = (width - horizontal).clamp(1.0, 920.0) as i32;
    let panel_height = (height - vertical).clamp(1.0, 680.0) as i32;
    if width < 960.0 {
        panel.add_css_class("compact");
    } else {
        panel.remove_css_class("compact");
    }
    crate::gui::ui_scale::size_request(panel, panel_width, panel_height);
}
