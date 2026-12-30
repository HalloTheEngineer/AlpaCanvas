//! Developer network-analysis window.

use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::tables::clear_list;
use crate::gui::{chrome, AppState};
use gtk4::prelude::*;
use gtk4::{glib, pango, ApplicationWindow, Button, Label, ListBox, ListBoxRow, Orientation};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::gui::theme;
use alpa_client::{NetworkDirection, NetworkEvent, NetworkSnapshot, NetworkSource};
use std::cell::Cell as StdCell2;

pub(crate) fn maybe_open_on_startup(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>) {
    if std::env::var("ALPA_DEVTOOLS").as_deref() != Ok("1") {
        return;
    }
    let st = state.clone();
    let parent = parent.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
        open(&parent, &st);
    });
}

pub(crate) fn open(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>) {
    let monitor = state.borrow().core.network.clone();
    let frame = chrome::dialog(parent, "Developer", 1100, 720, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.set_margin_top(10);
    body.set_margin_bottom(10);
    body.set_margin_start(12);
    body.set_margin_end(12);

    let header = gtk4::Box::new(Orientation::Horizontal, 8);
    let title = Label::new(None);
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    header.append(&title);

    let pause = Button::with_label("Pause");
    let clear = Button::with_label("Clear");
    let export = Button::with_label("Export JSONL");
    header.append(&pause);
    header.append(&clear);
    header.append(&export);
    body.append(&header);

    let notebook = gtk4::Notebook::new();
    notebook.set_vexpand(true);
    notebook.add_css_class("developer-notebook");
    let alive = Rc::new(StdCell2::new(true));
    {
        let alive = alive.clone();
        dialog.connect_destroy(move |_| alive.set(false));
    }

    // Overview
    let overview = gtk4::Grid::new();
    overview.set_column_spacing(18);
    overview.set_row_spacing(8);
    overview.set_margin_top(16);
    overview.set_margin_bottom(16);
    overview.set_margin_start(16);
    overview.set_margin_end(16);
    let mut overview_values = Vec::new();
    for (row, label) in [
        "HTTP requests",
        "HTTP errors",
        "HTTP retries",
        "Avg latency",
        "P95 latency",
        "WebSocket in",
        "WebSocket out",
        "WebSocket errors",
        "Bytes in",
        "Bytes out",
        "Dropped events",
        "Buffer",
    ]
    .iter()
    .enumerate()
    {
        let name = Label::new(Some(label));
        name.add_css_class("settings-row-detail");
        name.set_xalign(0.0);
        let value = Label::new(None);
        value.add_css_class("monospace");
        value.set_xalign(0.0);
        value.set_selectable(true);
        overview.attach(&name, 0, row as i32, 1, 1);
        overview.attach(&value, 1, row as i32, 1, 1);
        overview_values.push(value);
    }
    notebook.append_page(&overview, Some(&Label::new(Some("Overview"))));

    // Requests
    let requests_page = gtk4::Box::new(Orientation::Vertical, 6);
    let request_filter = gtk4::Entry::new();
    request_filter.set_placeholder_text(Some("Filter requests…"));
    let request_errors = gtk4::CheckButton::with_label("Errors only");
    let request_controls = gtk4::Box::new(Orientation::Horizontal, 8);
    request_controls.append(&request_filter);
    request_controls.append(&request_errors);
    requests_page.append(&request_controls);
    let requests_list = ListBox::new();
    requests_list.set_selection_mode(gtk4::SelectionMode::Single);
    let requests_scroll = scroll_window();
    requests_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    requests_scroll.set_child(Some(&requests_list));
    requests_scroll.set_vexpand(true);
    requests_page.append(&requests_scroll);
    let requests_detail = detail_view();
    requests_page.append(&requests_detail);
    notebook.append_page(&requests_page, Some(&Label::new(Some("Requests"))));

    // WebSocket
    let ws_page = gtk4::Box::new(Orientation::Vertical, 6);
    let ws_filter = gtk4::Entry::new();
    ws_filter.set_placeholder_text(Some("Filter frames by type or symbol…"));
    let ws_errors = gtk4::CheckButton::with_label("Errors only");
    let ws_controls = gtk4::Box::new(Orientation::Horizontal, 8);
    ws_controls.append(&ws_filter);
    ws_controls.append(&ws_errors);
    ws_page.append(&ws_controls);
    let ws_list = ListBox::new();
    ws_list.set_selection_mode(gtk4::SelectionMode::Single);
    let ws_scroll = scroll_window();
    ws_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    ws_scroll.set_child(Some(&ws_list));
    ws_scroll.set_vexpand(true);
    ws_page.append(&ws_scroll);
    let ws_detail = detail_view();
    ws_page.append(&ws_detail);
    notebook.append_page(&ws_page, Some(&Label::new(Some("WebSocket"))));

    body.append(&notebook);
    frame.content.append(&body);

    let request_map = Rc::new(RefCell::new(HashMap::<u64, NetworkEvent>::new()));
    let ws_map = Rc::new(RefCell::new(HashMap::<u64, NetworkEvent>::new()));
    let selected_request = Rc::new(StdCell2::new(0u64));
    let selected_ws = Rc::new(StdCell2::new(0u64));

    {
        let map = request_map.clone();
        let detail = requests_detail.clone();
        let selected = selected_request.clone();
        requests_list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let id = row.widget_name().parse::<u64>().unwrap_or(0);
            selected.set(id);
            if let Some(event) = map.borrow().get(&id) {
                detail.buffer().set_text(&event.detail());
            }
        });
    }
    {
        let map = ws_map.clone();
        let detail = ws_detail.clone();
        let selected = selected_ws.clone();
        ws_list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let id = row.widget_name().parse::<u64>().unwrap_or(0);
            selected.set(id);
            if let Some(event) = map.borrow().get(&id) {
                detail.buffer().set_text(&event.detail());
            }
        });
    }

    {
        let monitor = monitor.clone();
        let pause = pause.clone();
        pause.connect_clicked(move |button| {
            let next = !monitor.recording();
            monitor.set_recording(next);
            button.set_label(if next { "Pause" } else { "Resume" });
        });
    }
    {
        let monitor = monitor.clone();
        clear.connect_clicked(move |_| monitor.clear());
    }
    {
        let monitor = monitor.clone();
        let parent = dialog.clone();
        export.connect_clicked(move |_| export_dialog(&parent, &monitor));
    }

    {
        let monitor = monitor.clone();
        let title = title.clone();
        let pause = pause.clone();
        let overview_values = overview_values.clone();
        let request_filter = request_filter.clone();
        let request_errors = request_errors.clone();
        let ws_filter = ws_filter.clone();
        let ws_errors = ws_errors.clone();
        let requests_list = requests_list.clone();
        let ws_list = ws_list.clone();
        let request_map = request_map.clone();
        let ws_map = ws_map.clone();
        let requests_detail = requests_detail.clone();
        let ws_detail = ws_detail.clone();
        let selected_request = selected_request.clone();
        let selected_ws = selected_ws.clone();
        let alive = alive.clone();

        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            if !alive.get() {
                return glib::ControlFlow::Break;
            }
            let snapshot = monitor.snapshot();
            title.set_text(&format!(
                "Developer · {} events · {}",
                snapshot.events.len(),
                if snapshot.recording {
                    "recording"
                } else {
                    "paused"
                }
            ));
            pause.set_label(if snapshot.recording {
                "Pause"
            } else {
                "Resume"
            });
            populate_overview(&overview_values, &snapshot);

            render_requests(
                &snapshot,
                &requests_list,
                &request_map,
                &requests_detail,
                &request_filter.text(),
                request_errors.is_active(),
                selected_request.get(),
            );
            render_ws(
                &snapshot,
                &ws_list,
                &ws_map,
                &ws_detail,
                &ws_filter.text(),
                ws_errors.is_active(),
                selected_ws.get(),
            );
            glib::ControlFlow::Continue
        });
    }

    dialog.present();
}

fn detail_view() -> gtk4::TextView {
    let view = gtk4::TextView::new();
    view.set_editable(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk4::WrapMode::WordChar);
    view.set_vexpand(true);
    crate::gui::ui_scale::height_request(&view, 140);
    view.add_css_class("monospace");
    view
}

fn populate_overview(labels: &[Label], snapshot: &NetworkSnapshot) {
    let stats = &snapshot.stats;
    let values = [
        stats.http_requests.to_string(),
        stats.http_errors.to_string(),
        stats.http_retries.to_string(),
        format!("{:.0} ms", stats.avg_latency_ms),
        format!("{:.0} ms", stats.p95_latency_ms),
        stats.ws_messages_in.to_string(),
        stats.ws_messages_out.to_string(),
        stats.ws_errors.to_string(),
        format_bytes(stats.bytes_in),
        format_bytes(stats.bytes_out),
        stats.dropped.to_string(),
        format!("{} / {}", snapshot.events.len(), snapshot.max_events),
    ];
    for (label, value) in labels.iter().zip(values) {
        label.set_text(&value);
    }
}

fn render_requests(
    snapshot: &NetworkSnapshot,
    list: &ListBox,
    map: &Rc<RefCell<HashMap<u64, NetworkEvent>>>,
    _detail: &gtk4::TextView,
    filter: &str,
    errors_only: bool,
    selected: u64,
) {
    let needle = filter.trim().to_ascii_lowercase();
    let events = snapshot
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.source,
                NetworkSource::HttpTrading
                    | NetworkSource::HttpMarketData
                    | NetworkSource::TradingViewHttp
                    | NetworkSource::FinnhubHttp
                    | NetworkSource::FeedHttp
            ) && (!errors_only || event.status.unwrap_or(0) >= 400 || event.error.is_some())
                && (needle.is_empty()
                    || event.summary().to_ascii_lowercase().contains(&needle)
                    || event
                        .url
                        .as_deref()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&needle))
        })
        .rev()
        .take(300)
        .cloned()
        .collect::<Vec<_>>();
    map.borrow_mut().clear();
    clear_list(list);
    for event in events.into_iter().rev() {
        let row = event_row(
            &event,
            format!(
                "{}  {:<6} {:>3}  {:>5} ms  {}",
                event.at.format("%H:%M:%S%.3f"),
                event.method.as_deref().unwrap_or("-"),
                event
                    .status
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                event.duration_ms.unwrap_or(0),
                event.url.as_deref().unwrap_or("-")
            ),
            event.error.is_some() || event.status.unwrap_or(0) >= 400,
        );
        map.borrow_mut().insert(event.seq, event);
        list.append(&row);
    }
    restore_selection(list, selected);
}

fn render_ws(
    snapshot: &NetworkSnapshot,
    list: &ListBox,
    map: &Rc<RefCell<HashMap<u64, NetworkEvent>>>,
    _detail: &gtk4::TextView,
    filter: &str,
    errors_only: bool,
    selected: u64,
) {
    let needle = filter.trim().to_ascii_lowercase();
    let events = snapshot
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.source,
                NetworkSource::WebSocket | NetworkSource::TradingViewSocket
            ) && (!errors_only || event.error.is_some())
                && (needle.is_empty()
                    || event.summary().to_ascii_lowercase().contains(&needle)
                    || event
                        .channel
                        .as_deref()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&needle)
                    || event
                        .symbol
                        .as_deref()
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                        .contains(&needle))
        })
        .rev()
        .take(300)
        .cloned()
        .collect::<Vec<_>>();
    map.borrow_mut().clear();
    clear_list(list);
    for event in events.into_iter().rev() {
        let direction = match event.direction {
            NetworkDirection::Incoming => "IN ",
            NetworkDirection::Outgoing => "OUT",
            NetworkDirection::Internal => "---",
        };
        let row = event_row(
            &event,
            format!(
                "{}  {}  {:<12} {:<10} {:>6} B  {}",
                event.at.format("%H:%M:%S%.3f"),
                direction,
                event.channel.as_deref().unwrap_or("-"),
                event.symbol.as_deref().unwrap_or("-"),
                event.bytes.unwrap_or(0),
                event.summary()
            ),
            event.error.is_some(),
        );
        map.borrow_mut().insert(event.seq, event);
        list.append(&row);
    }
    restore_selection(list, selected);
}

fn event_row(event: &NetworkEvent, text: String, error: bool) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_widget_name(&event.seq.to_string());
    let label = Label::new(Some(&text));
    label.set_xalign(0.0);
    label.set_ellipsize(pango::EllipsizeMode::End);
    label.add_css_class("monospace");
    label.set_margin_top(3);
    label.set_margin_bottom(3);
    label.set_margin_start(8);
    label.set_margin_end(8);
    if error {
        label.set_markup(&format!(
            "<span foreground=\"{}\">{}</span>",
            theme::down_hex(),
            glib::markup_escape_text(&text)
        ));
    }
    row.set_child(Some(&label));
    row
}

fn restore_selection(list: &ListBox, selected: u64) {
    if selected == 0 {
        return;
    }
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.widget_name() == selected.to_string() {
            list.select_row(Some(&row));
            return;
        }
        index += 1;
    }
}

fn export_dialog(parent: &gtk4::Window, monitor: &std::sync::Arc<alpa_client::NetworkMonitor>) {
    let chooser = gtk4::FileChooserNative::builder()
        .title("Export network log")
        .action(gtk4::FileChooserAction::Save)
        .transient_for(parent)
        .accept_label("Save")
        .cancel_label("Cancel")
        .build();
    let monitor = monitor.clone();
    let chooser_for_response = chooser.clone();
    chooser.connect_response(move |chooser, response| {
        if response == gtk4::ResponseType::Accept {
            if let Some(path) = chooser.file().and_then(|file| file.path()) {
                match monitor.export_jsonl(&path) {
                    Ok(count) => {
                        tracing::info!(path = %path.display(), count, "network log exported")
                    }
                    Err(error) => tracing::warn!(%error, "network log export failed"),
                }
            }
        }
        chooser_for_response.destroy();
    });
    chooser.show();
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
