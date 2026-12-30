//! The watchlist summary button and its preview.
//!
//! The button reads the list on screen and produces the text block from
//! `crate::summary`. The block is shown before it is copied, so a reader can see
//! which fields came back `N/A` instead of pasting a promise.

use crate::gui::AppState;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Button, Label, Orientation};
use std::cell::Cell as StdCell;
use std::collections::HashMap;

use crate::gui::state::MarketDataSource;
use crate::summary;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct View {
    open: bool,
    loading: bool,
    symbols: usize,
    missing: usize,
    error: Option<String>,
    text: String,
    coverage: crate::summary::collect::Coverage,
}

thread_local! {
    static VIEW: RefCell<View> = const { RefCell::new(View {
        open: false,
        loading: false,
        symbols: 0,
        missing: 0,
        error: None,
        text: String::new(),
        coverage: crate::summary::collect::Coverage {
            news_items: 0,
            news_error: None,
            targets_error: None,
            targets_fallback: false,
            sec_errors: 0,
            bars_stale: false,
        },
    }) };
}

/// The summary button, wired to the list the panel is showing.
pub(crate) fn button(state: &Rc<RefCell<AppState>>, watch_id: &Rc<StdCell<u64>>) -> Button {
    let button = Button::from_icon_name("edit-copy-symbolic");
    button.add_css_class("flat");
    button.add_css_class("watch-header-button");
    button.set_tooltip_text(Some("Copy a text summary of this watchlist"));
    button.connect_clicked({
        let state = state.clone();
        let watch_id = watch_id.clone();
        move |button| {
            let symbols = symbols_of(&state, watch_id.get());
            if symbols.is_empty() {
                return;
            }
            let options = state.borrow().core.options.clone();
            start(button, state.clone(), symbols, options);
        }
    });
    button
}

/// The symbols of one saved list, in its saved order.
fn symbols_of(state: &Rc<RefCell<AppState>>, list_id: u64) -> Vec<String> {
    let state = state.borrow();
    state
        .watchlist
        .lists
        .iter()
        .find(|list| list.id == list_id)
        .map(|list| list.symbols.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect()
}

/// The quotes the watchlist is showing, so the block matches its rows.
///
/// Price, regular change and extended change are the values the row renders;
/// a symbol the app has not quoted yet is left out and the snapshot fills it.
fn watch_quotes(state: &Rc<RefCell<AppState>>) -> HashMap<String, summary::collect::QuoteInput> {
    let state = state.borrow();
    let now = chrono::Utc::now();
    state
        .series
        .quotes
        .iter()
        .map(|(symbol, quote)| {
            let (daily, extended, _) = quote.percentages(symbol, now, state.core.clock);
            (
                symbol.clone(),
                summary::collect::QuoteInput {
                    price: f64::try_from(quote.price).ok(),
                    daily: daily.and_then(|value| f64::try_from(value).ok()),
                    extended: extended.and_then(|value| f64::try_from(value).ok()),
                },
            )
        })
        .collect()
}

/// The bars source the chart is drawing, so the block's technicals match it.
fn bars_source(source: MarketDataSource) -> summary::BarsSource {
    match source {
        MarketDataSource::TradingView => summary::BarsSource::TradingView,
        MarketDataSource::Alpaca => summary::BarsSource::Alpaca,
    }
}

/// Read the block in the background, then show it.
fn start(
    button: &Button,
    state: Rc<RefCell<AppState>>,
    symbols: Vec<String>,
    options: alpa_client::ResolveOptions,
) {
    let parent = button.root().and_downcast::<gtk4::Window>();
    let count = symbols.len();
    VIEW.with(|view| {
        let mut view = view.borrow_mut();
        view.loading = true;
        view.error = None;
    });
    let monitor = state.borrow().core.network.clone();
    let feed = state.borrow().settings.feed;
    let bars_source = bars_source(state.borrow().settings.market_data);
    let quotes = watch_quotes(&state);
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let outcome =
            summary::collect::Services::discover(&options, &monitor).and_then(|services| {
                let request = summary::collect::Request {
                    symbols: &symbols,
                    options: &options,
                    feed,
                    compress_news: true,
                    watch_quotes: &quotes,
                    bars_source,
                    services: &services,
                };
                alpa_webull::runtime().block_on(summary::collect::build(&request))
            });
        let _ = tx.send_blocking(outcome);
    });
    let state_for_view = state.clone();
    // The window opens at once with a progress line, so a slow provider does not
    // look like a dead button.
    let pending = open_pending(parent.as_ref(), count);
    glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("summary worker stopped before returning data".to_string()));
        VIEW.with(|view| view.borrow_mut().loading = false);
        match outcome {
            Ok((block, coverage)) => {
                let text = summary::format::render(&block);
                let missing = text.matches(summary::format::MISSING).count();
                VIEW.with(|view| {
                    let mut view = view.borrow_mut();
                    view.symbols = count;
                    view.missing = missing;
                    view.text = text.clone();
                    view.coverage = coverage.clone();
                });
                pending.fill(&text, count, missing, &coverage);
            }
            Err(error) => {
                VIEW.with(|view| view.borrow_mut().error = Some(error.clone()));
                if let Some(parent) = parent.as_ref() {
                    let dialog = gtk4::MessageDialog::builder()
                        .transient_for(parent)
                        .message_type(gtk4::MessageType::Error)
                        .text("The watchlist summary could not be built")
                        .secondary_text(&error)
                        .build();
                    dialog.add_button("Close", gtk4::ResponseType::Close);
                    dialog.connect_response(|dialog, _| dialog.close());
                    dialog.present();
                }
                let _ = state_for_view;
            }
        }
    });
}

/// A preview window waiting for the block.
struct Pending {
    buffer: gtk4::TextBuffer,
    status: Label,
    spinner: gtk4::Spinner,
    copy: Button,
}

impl Pending {
    /// Put the finished block in the window.
    fn fill(
        &self,
        text: &str,
        symbols: usize,
        missing: usize,
        coverage: &crate::summary::collect::Coverage,
    ) {
        self.spinner.stop();
        self.spinner.set_visible(false);
        self.status
            .set_text(&status_line(symbols, missing, coverage));
        self.buffer.set_text(text);
        self.copy.set_sensitive(true);
    }
}

/// What the preview says about the block: how much was read, and what was not.
fn status_line(
    symbols: usize,
    missing: usize,
    coverage: &crate::summary::collect::Coverage,
) -> String {
    let mut parts = vec![format!("{symbols} symbols · {missing} fields N/A")];
    match coverage.news_items {
        0 => match coverage.news_error.as_deref() {
            Some(error) => parts.push(format!("news failed: {error}")),
            None => parts.push("no news in 14 days".to_string()),
        },
        count => parts.push(format!("news {count}")),
    }
    if coverage.targets_fallback {
        parts.push("price targets from TradingView".to_string());
    } else if coverage.targets_error.is_some() {
        parts.push("price targets unavailable".to_string());
    }
    if coverage.sec_errors > 0 {
        parts.push(format!("{} SEC reads failed", coverage.sec_errors));
    }
    if coverage.bars_stale {
        parts.push("some bars are older than the last session".to_string());
    }
    parts.join(" · ")
}

/// Open the preview before the block is ready.
fn open_pending(parent: Option<&gtk4::Window>, symbols: usize) -> Pending {
    let window = gtk4::Window::builder()
        .title("Watchlist summary")
        .default_width(820)
        .default_height(640)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(12);
    body.set_margin_bottom(12);
    body.set_margin_start(12);
    body.set_margin_end(12);

    let header = gtk4::Box::new(Orientation::Horizontal, 8);
    let spinner = gtk4::Spinner::new();
    spinner.set_spinning(true);
    let status = Label::new(Some(&format!(
        "Building the summary for {symbols} symbols…"
    )));
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_hexpand(true);
    header.append(&spinner);
    header.append(&status);
    body.append(&header);

    let buffer = gtk4::TextBuffer::new(None);
    let view = gtk4::TextView::with_buffer(&buffer);
    view.set_editable(false);
    view.set_monospace(true);
    view.set_wrap_mode(gtk4::WrapMode::WordChar);
    view.set_top_margin(6);
    view.set_left_margin(6);
    let scroll = crate::gui::scroll_motion::scrolled_window();
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&view));
    body.append(&scroll);

    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    controls.set_halign(gtk4::Align::End);
    let copy = Button::with_label("Copy");
    copy.add_css_class("suggested-action");
    copy.set_sensitive(false);
    let close = Button::with_label("Close");
    controls.append(&close);
    controls.append(&copy);
    body.append(&controls);
    window.set_child(Some(&body));

    copy.connect_clicked({
        let window = window.clone();
        let buffer = buffer.clone();
        let status = status.clone();
        move |_| {
            let text = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string();
            if text.is_empty() {
                return;
            }
            window.clipboard().set_text(&text);
            status.set_text("Copied to the clipboard");
        }
    });
    close.connect_clicked({
        let window = window.clone();
        move |_| window.close()
    });
    window.connect_close_request({
        move |_| {
            VIEW.with(|view| view.borrow_mut().open = false);
            glib::Propagation::Proceed
        }
    });
    VIEW.with(|view| {
        let mut view = view.borrow_mut();
        view.open = true;
        view.text.clear();
    });
    window.present();
    Pending {
        buffer,
        status,
        spinner,
        copy,
    }
}

/// The developer-status view: shape and coverage, without the text.
pub(crate) fn status_json() -> serde_json::Value {
    VIEW.with(|view| {
        let view = view.borrow();
        serde_json::json!({
            "open": view.open,
            "loading": view.loading,
            "symbols": view.symbols,
            "missing": view.missing,
            "error": view.error,
            "lines": view.text.lines().count(),
            "first_line": view.text.lines().next().unwrap_or_default(),
            "news_items": view.coverage.news_items,
            "news_error": view.coverage.news_error,
            "targets_error": view.coverage.targets_error,
            "targets_fallback": view.coverage.targets_fallback,
            "sec_errors": view.coverage.sec_errors,
            "bars_stale": view.coverage.bars_stale,
            // The whole block, so an offline check compares what was produced
            // with what the formatter promises.
            "text": view.text,
        })
    })
}

/// Build the block for a saved list and copy it without opening a window.
/// Used by the offline smoke, which then compares the block it read.
pub(crate) fn dev_copy(state: &Rc<RefCell<AppState>>, list_name: &str) -> bool {
    let (symbols, options, feed, monitor, bars_source) = {
        let state = state.borrow();
        let Some(list) = state
            .watchlist
            .lists
            .iter()
            .find(|list| list.name.eq_ignore_ascii_case(list_name.trim()))
            .or_else(|| state.watchlist.lists.first())
        else {
            return false;
        };
        (
            list.symbols.clone(),
            state.core.options.clone(),
            state.settings.feed,
            state.core.network.clone(),
            bars_source(state.settings.market_data),
        )
    };
    if symbols.is_empty() {
        return false;
    }
    VIEW.with(|view| {
        let mut view = view.borrow_mut();
        view.loading = true;
        view.error = None;
    });
    let count = symbols.len();
    let quotes = watch_quotes(state);
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let outcome =
            summary::collect::Services::discover(&options, &monitor).and_then(|services| {
                let request = summary::collect::Request {
                    symbols: &symbols,
                    options: &options,
                    feed,
                    compress_news: true,
                    watch_quotes: &quotes,
                    bars_source,
                    services: &services,
                };
                alpa_webull::runtime().block_on(summary::collect::build(&request))
            });
        let _ = tx.send_blocking(outcome);
    });
    let state = state.clone();
    let pending = open_pending(None, count);
    glib::spawn_future_local(async move {
        let outcome = rx.recv().await;
        VIEW.with(|view| view.borrow_mut().loading = false);
        if let Ok(Ok((block, coverage))) = outcome {
            let text = summary::format::render(&block);
            let missing = text.matches(summary::format::MISSING).count();
            VIEW.with(|view| {
                let mut view = view.borrow_mut();
                view.symbols = count;
                view.missing = missing;
                view.text = text.clone();
                view.coverage = coverage.clone();
            });
            pending.fill(&text, count, missing, &coverage);
        } else {
            VIEW.with(|view| {
                view.borrow_mut().error = Some("summary unavailable".to_string());
            });
        }
        let _ = &state;
    });
    true
}
