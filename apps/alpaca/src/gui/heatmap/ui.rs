//! Heatmap window layout, sidebar, controls, and the custom-map editor.

use super::store::HeatmapStore;
use super::{
    view, ColorScaleMode, HeatmapSize, HeatmapSource, HeatmapState, HeatmapWindow, SCALES,
};
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::theme;
use crate::gui::watchlist::WatchCtx;
use gtk4::{Button, ToggleButton};
use std::cell::RefCell;
use std::rc::Rc;

use alpa_domain::{format_amount, format_price, HeatmapMetric};
use chrono::Local;
use gtk4::prelude::*;
use gtk4::{pango, Entry, Label, Orientation};

mod sidebar;
mod wire;

pub(crate) use sidebar::rebuild_sidebar;

pub(crate) fn build(
    ctx: &WatchCtx,
    state: &Rc<RefCell<HeatmapState>>,
    store: &Rc<RefCell<HeatmapStore>>,
) -> Rc<HeatmapWindow> {
    let root = gtk4::Box::new(Orientation::Horizontal, 0);
    root.add_css_class("tab-page");
    root.set_vexpand(true);
    root.set_hexpand(true);
    let page = root.clone();

    let sidebar_box = gtk4::Box::new(Orientation::Vertical, 8);
    sidebar_box.add_css_class("heatmap-sidebar");
    crate::gui::ui_scale::size_request(&sidebar_box, 238, -1);
    sidebar_box.set_margin_top(12);
    sidebar_box.set_margin_bottom(12);
    sidebar_box.set_margin_start(12);
    sidebar_box.set_margin_end(6);

    let heading = Label::new(Some("MARKETS"));
    heading.add_css_class("settings-section");
    heading.set_xalign(0.0);
    let filter = Entry::new();
    filter.add_css_class("heatmap-filter");
    filter.set_placeholder_text(Some("Filter markets"));
    filter.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("system-search-symbolic"),
    );
    let list = gtk4::ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("heatmap-sources");
    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_min_content_width(0);
    scroll.set_min_content_height(0);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&list));
    let new_button = gtk4::Button::new();
    let new_content = gtk4::Box::new(Orientation::Horizontal, 6);
    new_content.append(&gtk4::Image::from_icon_name("list-add-symbolic"));
    new_content.append(&Label::new(Some("New custom heatmap")));
    new_button.set_child(Some(&new_content));
    new_button.add_css_class("flat");
    new_button.add_css_class("heatmap-new");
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
    let focus_back = Button::with_label("All sectors");
    focus_back.add_css_class("toolbar-button");
    focus_back.add_css_class("heatmap-focus-back");
    focus_back.set_tooltip_text(Some("Show every sector (Esc)"));
    focus_back.set_visible(false);
    let refresh_button = Button::from_icon_name("view-refresh-symbolic");
    refresh_button.add_css_class("toolbar-button");
    refresh_button.set_tooltip_text(Some("Refresh now"));
    let save = Button::with_label("Save as custom…");
    header.append(&title);
    header.append(&subtitle);
    header.append(&focus_back);
    header.append(&refresh_button);
    header.append(&save);

    let controls = gtk4::Box::new(Orientation::Horizontal, 12);
    let metric = crate::gui::widgets::custom_drop_down(&["Day"]);
    let size = crate::gui::widgets::custom_drop_down(&["Market cap"]);
    let scale_labels = std::iter::once("Auto".to_string())
        .chain(SCALES.iter().map(|value| format!("±{value:.0}%")))
        .collect::<Vec<_>>();
    let scale_refs = scale_labels.iter().map(String::as_str).collect::<Vec<_>>();
    let scale = crate::gui::widgets::custom_drop_down(&scale_refs);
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
    // Keep a small scalable minimum so the canvas can yield space to the
    // scaled header and controls on shorter displays; vexpand uses the rest.
    crate::gui::ui_scale::size_request(&drawing, -1, 120);
    drawing.add_css_class("heatmap-canvas");

    let footer = gtk4::Box::new(Orientation::Horizontal, 10);
    let detail = Label::new(None);
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_hexpand(true);
    detail.set_ellipsize(pango::EllipsizeMode::End);
    let legend = gtk4::DrawingArea::new();
    crate::gui::ui_scale::size_request(&legend, 320, 22);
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
        page,
        ctx: ctx.clone(),
        active: std::cell::Cell::new(true),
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
        focus_back,
        syncing: std::cell::Cell::new(false),
        layout: RefCell::new(view::LayoutCache::default()),
        paint: RefCell::new(view::PaintCache::default()),
        text: Rc::new(RefCell::new(view::TextCache::default())),
        logos: RefCell::new(view::LogoCache::default()),
        labels: RefCell::new(Vec::new()),
        zoom: std::cell::Cell::new(1.0),
        zoom_changed: std::cell::Cell::new(false),
        pan: std::cell::Cell::new((0.0, 0.0)),
        pointer: std::cell::Cell::new((0.0, 0.0)),
    });
    wire::wire(&window);
    sidebar::fill_sidebar(&window);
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

pub(super) fn sync_controls(window: &HeatmapWindow) {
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

        let selected = match state.scale_mode {
            ColorScaleMode::Auto => 0,
            ColorScaleMode::Fixed(limit) => SCALES
                .iter()
                .position(|value| (*value - limit).abs() < 0.01)
                .map_or(0, |index| index + 1),
        };
        window.scale.set_selected(selected as u32);
        window.sectors.set_sensitive(scan);
        window.sectors.set_active(scan && state.group_sector);
        window.focus_back.set_visible(state.focus.is_some());
        if let Some(sector) = &state.focus {
            window.focus_back.set_label(&format!("← {sector}"));
        }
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
            .map_or_else(|| "—".to_string(), |value| state.metric.format_value(value))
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
    if let Some(sector) = &state.focus {
        let count = data
            .tiles
            .iter()
            .filter(|tile| view::short_sector(tile.sector.as_str()) == sector)
            .count();
        parts.push(format!("{sector} sector"));
        parts.push(format!(
            "{count} of {}",
            count_label(data.tiles.len(), "tile", "tiles")
        ));
    } else if matches!(state.source, HeatmapSource::Portfolio) {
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
