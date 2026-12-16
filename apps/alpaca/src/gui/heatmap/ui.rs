//! Heatmap window layout, sidebar, controls, and the custom-map editor.

use super::*;
use crate::gui::chrome;
use alpa_domain::{format_amount, format_price, HeatmapMetric};
use chrono::Local;
use gtk4::prelude::*;
use gtk4::{pango, Entry, Label, Orientation};

pub(crate) fn build(
    parent: &ApplicationWindow,
    ctx: &WatchCtx,
    state: &Rc<RefCell<HeatmapState>>,
    store: &Rc<RefCell<HeatmapStore>>,
) -> Rc<HeatmapWindow> {
    let frame = chrome::dialog(parent, "Market heatmap", 1280, 820, true, false, true);
    let dialog = frame.window.clone();

    let root = gtk4::Box::new(Orientation::Horizontal, 0);
    root.set_vexpand(true);
    frame.content.append(&root);

    let sidebar_box = gtk4::Box::new(Orientation::Vertical, 8);
    sidebar_box.set_size_request(238, -1);
    sidebar_box.set_margin_top(12);
    sidebar_box.set_margin_bottom(12);
    sidebar_box.set_margin_start(12);
    sidebar_box.set_margin_end(6);

    let heading = Label::new(Some("MARKETS"));
    heading.add_css_class("settings-section");
    heading.set_xalign(0.0);
    let filter = Entry::new();
    filter.set_placeholder_text(Some("Filter markets"));
    filter.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("system-search-symbolic"),
    );
    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("heatmap-sources");
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    let new_button = gtk4::Button::new();
    let new_content = gtk4::Box::new(Orientation::Horizontal, 6);
    new_content.append(&gtk4::Image::from_icon_name("list-add-symbolic"));
    new_content.append(&Label::new(Some("New custom heatmap")));
    new_button.set_child(Some(&new_content));
    new_button.add_css_class("flat");
    new_button.set_halign(gtk4::Align::Start);
    sidebar_box.append(&heading);
    sidebar_box.append(&filter);
    sidebar_box.append(&scroll);
    sidebar_box.append(&new_button);
    root.append(&sidebar_box);
    root.append(&gtk4::Separator::new(Orientation::Vertical));

    let main = gtk4::Box::new(Orientation::Vertical, 8);
    main.set_hexpand(true);
    main.set_vexpand(true);
    main.set_margin_top(12);
    main.set_margin_bottom(12);
    main.set_margin_start(6);
    main.set_margin_end(12);

    let header = gtk4::Box::new(Orientation::Horizontal, 8);
    let title = Label::new(None);
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    let subtitle = Label::new(None);
    subtitle.add_css_class("settings-row-detail");
    subtitle.set_xalign(0.0);
    subtitle.set_hexpand(true);
    subtitle.set_ellipsize(pango::EllipsizeMode::End);
    let refresh_button = Button::from_icon_name("view-refresh-symbolic");
    refresh_button.add_css_class("toolbar-button");
    refresh_button.set_tooltip_text(Some("Refresh now"));
    let save = Button::with_label("Save as custom…");
    header.append(&title);
    header.append(&subtitle);
    header.append(&refresh_button);
    header.append(&save);

    let controls = gtk4::Box::new(Orientation::Horizontal, 12);
    let metric = DropDown::from_strings(&["Day"]);
    let size = DropDown::from_strings(&["Market cap"]);
    let scale_labels = SCALES
        .iter()
        .map(|value| format!("±{value:.0}%"))
        .collect::<Vec<_>>();
    let scale_refs = scale_labels.iter().map(String::as_str).collect::<Vec<_>>();
    let scale = DropDown::from_strings(&scale_refs);
    let sectors = ToggleButton::with_label("Sectors");
    sectors.set_active(true);
    controls.append(&control("Colour", &metric));
    controls.append(&control("Size", &size));
    controls.append(&control("Scale", &scale));
    controls.append(&sectors);

    let status = Label::new(None);
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);

    let drawing = gtk4::DrawingArea::new();
    drawing.set_hexpand(true);
    drawing.set_vexpand(true);
    drawing.set_size_request(-1, 360);
    drawing.add_css_class("heatmap-canvas");

    let footer = gtk4::Box::new(Orientation::Horizontal, 10);
    let detail = Label::new(None);
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_hexpand(true);
    detail.set_ellipsize(pango::EllipsizeMode::End);
    let legend = gtk4::DrawingArea::new();
    legend.set_size_request(230, 18);
    legend.set_valign(gtk4::Align::Center);
    footer.append(&detail);
    footer.append(&legend);

    let warning = Label::new(None);
    warning.add_css_class("settings-row-detail");
    warning.set_xalign(0.0);
    warning.set_wrap(true);
    warning.set_markup(&format!(
        "<span foreground=\"{}\">Index and custom maps use TradingView's public scanner (unofficial, may be delayed). Portfolio values come from Alpaca positions.</span>",
        theme::warning_hex()
    ));

    main.append(&header);
    main.append(&controls);
    main.append(&status);
    main.append(&drawing);
    main.append(&footer);
    main.append(&warning);
    root.append(&main);

    let window = Rc::new(HeatmapWindow {
        window: dialog,
        ctx: ctx.clone(),
        state: state.clone(),
        store: store.clone(),
        drawing,
        legend,
        sidebar: list,
        sidebar_filter: filter,
        new_button: new_button.clone(),
        sidebar_rows: RefCell::new(Vec::new()),
        title,
        subtitle,
        status,
        detail,
        metric,
        size,
        scale,
        sectors,
        save,
        refresh_button,
        syncing: std::cell::Cell::new(false),
        layout: RefCell::new(view::LayoutCache::default()),
    });
    wire(&window);
    fill_sidebar(&window);
    frame.window.present();
    window
}

fn control<W: IsA<gtk4::Widget>>(label: &str, widget: &W) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 5);
    let text = Label::new(Some(label));
    text.add_css_class("settings-row-detail");
    row.append(&text);
    row.append(widget);
    row
}

fn wire(window: &Rc<HeatmapWindow>) {
    {
        let weak = Rc::downgrade(window);
        window.refresh_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                refresh(&window, true);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.save.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                editor::save_current(&window);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.metric.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let scan = window.state.borrow().source.is_scan();
            let metrics = if scan {
                HeatmapMetric::SCAN.as_slice()
            } else {
                HeatmapMetric::PORTFOLIO.as_slice()
            };
            if let Some(metric) = metrics.get(dropdown.selected() as usize) {
                set_metric(&window, *metric);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.size.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let size = if dropdown.selected() == 1 {
                HeatmapSize::Equal
            } else {
                HeatmapSize::MarketCap
            };
            set_size(&window, size);
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.scale.connect_selected_notify(move |dropdown| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            if let Some(limit) = SCALES.get(dropdown.selected() as usize) {
                set_scale(&window, *limit);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.sectors.connect_toggled(move |button| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            set_sector_groups(&window, button.is_active());
        });
    }
    {
        let weak = Rc::downgrade(window);
        window
            .drawing
            .set_draw_func(move |area, cr, width, height| {
                if let Some(window) = weak.upgrade() {
                    view::draw(&window, area, cr, width, height);
                }
            });
    }
    {
        let weak = Rc::downgrade(window);
        window.legend.set_draw_func(move |area, cr, width, height| {
            if let Some(window) = weak.upgrade() {
                view::draw_legend(&window, area, cr, width, height);
            }
        });
    }
    {
        let motion = gtk4::EventControllerMotion::new();
        let weak = Rc::downgrade(window);
        motion.connect_motion(move |_, x, y| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if view::set_hover(&window, x, y) {
                view::redraw(&window);
                update_detail(&window);
            }
        });
        let weak = Rc::downgrade(window);
        motion.connect_leave(move |_| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if view::clear_hover(&window) {
                view::redraw(&window);
                update_detail(&window);
            }
        });
        window.drawing.add_controller(motion);
    }
    {
        let click = gtk4::GestureClick::new();
        click.set_button(1);
        let weak = Rc::downgrade(window);
        click.connect_pressed(move |_, _, x, y| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if let Some(index) = view::hit_test(&window, x, y) {
                activate_tile(&window, index);
            }
        });
        window.drawing.add_controller(click);
    }
    {
        let weak = Rc::downgrade(window);
        window.sidebar.connect_row_selected(move |_, row| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if window.syncing.get() {
                return;
            }
            let Some(row) = row else {
                return;
            };
            let id = row.widget_name().to_string();
            if id.is_empty() {
                return;
            }
            let source = {
                let store = window.store.borrow();
                HeatmapSource::parse(&id, &store)
            };
            if let Some(source) = source {
                select_source(&window, source);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.sidebar_filter.connect_changed(move |_| {
            if let Some(window) = weak.upgrade() {
                apply_filter(&window);
            }
        });
    }
    {
        let weak = Rc::downgrade(window);
        window.new_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                editor::open_editor(&window, None);
            }
        });
    }
}

pub(crate) fn sync(window: &HeatmapWindow) {
    let title = window.state.borrow().source.label(&window.store.borrow());
    window.title.set_text(&title);
    sync_controls(window);
    sync_status(window);
    sync_sidebar(window);
    update_detail(window);
    view::redraw(window);
}

pub(crate) fn sync_status(window: &HeatmapWindow) {
    let (subtitle, status, save_label, save_sensitive) = {
        let state = window.state.borrow();
        let subtitle = subtitle_text(&state);
        let status = if let Some(error) = &state.error {
            format!("Refresh failed: {error}")
        } else if let Some(data) = &state.data {
            if data.missing.is_empty() {
                String::new()
            } else {
                format!(
                    "{} not found: {}",
                    count_label(data.missing.len(), "symbol", "symbols"),
                    data.missing
                        .iter()
                        .take(8)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
        } else {
            String::new()
        };
        let has_data = state
            .data
            .as_ref()
            .is_some_and(|data| !data.tiles.is_empty());
        let save_label = if matches!(state.source, HeatmapSource::Custom(_)) {
            "Edit…"
        } else {
            "Save as custom…"
        };
        (subtitle, status, save_label, has_data)
    };
    window.subtitle.set_text(&subtitle);
    if status.is_empty() {
        window.status.set_text("");
    } else {
        window.status.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            theme::warning_hex(),
            gtk4::glib::markup_escape_text(&status)
        ));
    }
    window.save.set_label(save_label);
    window.save.set_sensitive(save_sensitive);
}

pub(crate) fn sync_age(window: &HeatmapWindow) {
    let subtitle = subtitle_text(&window.state.borrow());
    window.subtitle.set_text(&subtitle);
}

pub(crate) fn sync_data(window: &HeatmapWindow) {
    sync_status(window);
    update_detail(window);
    view::redraw(window);
}

fn sync_controls(window: &HeatmapWindow) {
    window.syncing.set(true);
    {
        let state = window.state.borrow();
        let scan = state.source.is_scan();
        let metrics = if scan {
            HeatmapMetric::SCAN.as_slice()
        } else {
            HeatmapMetric::PORTFOLIO.as_slice()
        };
        let labels = metrics
            .iter()
            .map(|metric| metric.label())
            .collect::<Vec<_>>();
        window
            .metric
            .set_model(Some(&gtk4::StringList::new(&labels)));
        let selected = metrics
            .iter()
            .position(|metric| *metric == state.metric)
            .unwrap_or(0);
        window.metric.set_selected(selected as u32);

        let sizes: &[&str] = if scan {
            &["Market cap", "Equal"]
        } else {
            &["Market value"]
        };
        window.size.set_model(Some(&gtk4::StringList::new(sizes)));
        window
            .size
            .set_selected(if scan && state.size_mode == HeatmapSize::Equal {
                1
            } else {
                0
            });
        window.size.set_sensitive(scan);

        let selected = SCALES
            .iter()
            .position(|value| (*value - state.color_limit).abs() < 0.01)
            .unwrap_or(2);
        window.scale.set_selected(selected as u32);
        window.sectors.set_sensitive(scan);
        window.sectors.set_active(scan && state.group_sector);
    }
    window.syncing.set(false);
}

fn sync_sidebar(window: &HeatmapWindow) {
    let target = window.state.borrow().source.id();
    window.syncing.set(true);
    for entry in window.sidebar_rows.borrow().iter() {
        if entry.row.widget_name().as_str() == target {
            window.sidebar.select_row(Some(&entry.row));
            break;
        }
    }
    window.syncing.set(false);
}

pub(crate) fn update_detail(window: &HeatmapWindow) {
    let state = window.state.borrow();
    let Some(data) = state.data.as_ref() else {
        window.detail.set_text("");
        return;
    };
    let Some(index) = state.hover.filter(|index| *index < data.tiles.len()) else {
        window.detail.set_text(&format!(
            "{}  ·  hover a tile for details",
            count_label(data.tiles.len(), "tile", "tiles")
        ));
        return;
    };
    let tile = &data.tiles[index];
    let mut text = format!(
        "{}  ·  {}",
        tile.ticker,
        if tile.name.is_empty() {
            "—"
        } else {
            &tile.name
        }
    );
    if tile.price.is_some() {
        text.push_str(&format!("  ·  {}", format_price(tile.price)));
    }
    text.push_str(&format!(
        "  ·  {} {}",
        state.metric.label(),
        state
            .metric
            .value(tile)
            .map_or_else(|| "—".to_string(), |value| format!("{value:+.2}%"))
    ));
    if let Some(cap) = tile.market_cap {
        text.push_str(&format!("  ·  cap {}", format_amount(Some(cap))));
    } else if tile.size > 0.0 {
        text.push_str(&format!("  ·  value {}", format_amount(Some(tile.size))));
    }
    if let Some(pnl) = tile.pnl_pct {
        text.push_str(&format!("  ·  P&L {pnl:+.2}%"));
    }
    window.detail.set_text(&text);
}

fn count_label(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

fn subtitle_text(state: &HeatmapState) -> String {
    let Some(data) = state.data.as_ref() else {
        return if state.loading {
            "Loading…".to_string()
        } else if state.error.is_some() {
            "Unavailable".to_string()
        } else {
            "No data".to_string()
        };
    };
    let mut parts = Vec::new();
    if state.loading {
        parts.push("Refreshing…".to_string());
    }
    if matches!(state.source, HeatmapSource::Portfolio) {
        parts.push(count_label(data.tiles.len(), "position", "positions"));
        parts.push("live".to_string());
    } else {
        parts.push(count_label(data.tiles.len(), "tile", "tiles"));
        if data.truncated() {
            parts.push(format!("showing {} of {}", data.tiles.len(), data.total));
        }
        if !data.missing.is_empty() {
            parts.push(format!(
                "{} missing",
                count_label(data.missing.len(), "symbol", "symbols")
            ));
        }
        if let Some(updated) = state.updated {
            parts.push(format!(
                "updated {}",
                updated.with_timezone(&Local).format("%H:%M")
            ));
        }
    }
    parts.join("  ·  ")
}

fn clear_list(list: &gtk4::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn header_row(text: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let label = Label::new(Some(&text.to_ascii_uppercase()));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    label.set_margin_top(8);
    label.set_margin_bottom(2);
    label.set_margin_start(6);
    label.set_margin_end(6);
    row.set_child(Some(&label));
    row
}

fn source_row(id: &str, text: &str) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_widget_name(id);
    let label = Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label.set_margin_start(6);
    label.set_margin_end(6);
    row.set_child(Some(&label));
    row
}

fn custom_row(name: &str, window: &Rc<HeatmapWindow>) -> gtk4::ListBoxRow {
    let row = gtk4::ListBoxRow::new();
    row.set_widget_name(&format!("custom:{name}"));
    let content = gtk4::Box::new(Orientation::Horizontal, 4);
    let label = Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.set_margin_top(6);
    label.set_margin_bottom(6);
    label.set_margin_start(6);
    let edit = Button::from_icon_name("document-edit-symbolic");
    edit.add_css_class("flat");
    edit.set_tooltip_text(Some("Edit custom heatmap"));
    edit.set_valign(gtk4::Align::Center);
    let weak = Rc::downgrade(window);
    let name = name.to_string();
    edit.connect_clicked(move |_| {
        if let Some(window) = weak.upgrade() {
            editor::open_editor(&window, Some(&name));
        }
    });
    content.append(&label);
    content.append(&edit);
    row.set_child(Some(&content));
    row
}

fn fill_sidebar(window: &Rc<HeatmapWindow>) {
    clear_list(&window.sidebar);
    window.sidebar_rows.borrow_mut().clear();
    let mut rows = Vec::new();

    let portfolio = source_row("portfolio", "Portfolio");
    window.sidebar.append(&portfolio);
    rows.push(SidebarRow {
        row: portfolio,
        text: "Portfolio".to_string(),
        header: false,
    });

    for region in tv::HeatmapRegion::ALL {
        let header = header_row(region.label());
        window.sidebar.append(&header);
        rows.push(SidebarRow {
            row: header,
            text: region.label().to_string(),
            header: true,
        });
        for index in tv::INDICES.iter().filter(|index| index.region == region) {
            let row = source_row(&format!("index:{}", index.id), index.label);
            window.sidebar.append(&row);
            rows.push(SidebarRow {
                row,
                text: format!("{} {}", region.label(), index.label),
                header: false,
            });
        }
    }

    let custom_header = header_row("Custom heatmaps");
    window.sidebar.append(&custom_header);
    rows.push(SidebarRow {
        row: custom_header,
        text: "Custom heatmaps".to_string(),
        header: true,
    });
    let saved = window.store.borrow().heatmaps.clone();
    if saved.is_empty() {
        let hint = header_row("No custom heatmaps yet");
        window.sidebar.append(&hint);
        rows.push(SidebarRow {
            row: hint,
            text: "No custom heatmaps yet".to_string(),
            header: true,
        });
    } else {
        for saved in saved {
            let row = custom_row(&saved.name, window);
            window.sidebar.append(&row);
            rows.push(SidebarRow {
                row,
                text: saved.name,
                header: false,
            });
        }
    }

    *window.sidebar_rows.borrow_mut() = rows;
    apply_filter(window);
}

pub(crate) fn rebuild_sidebar(window: &Rc<HeatmapWindow>) {
    fill_sidebar(window);
    sync_sidebar(window);
}

fn apply_filter(window: &HeatmapWindow) {
    let query = window
        .sidebar_filter
        .text()
        .to_string()
        .trim()
        .to_ascii_lowercase();
    for entry in window.sidebar_rows.borrow().iter() {
        let visible = if query.is_empty() {
            true
        } else if entry.header {
            false
        } else {
            entry.text.to_ascii_lowercase().contains(&query)
        };
        entry.row.set_visible(visible);
    }
}
