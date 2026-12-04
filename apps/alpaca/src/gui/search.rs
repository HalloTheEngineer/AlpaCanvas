//! search.

use super::watchlist::{activate_symbol, watchlist_union};
use super::*;
use crate::gui::theme;

pub(crate) const SYMBOL_CATALOG: &[&str] = &[
    "AAPL", "MSFT", "NVDA", "AMZN", "GOOGL", "GOOG", "META", "TSLA", "AMD", "NFLX", "AVGO", "ORCL",
    "CRM", "ADBE", "COST", "JPM", "BAC", "GS", "V", "MA", "XOM", "CVX", "UNH", "LLY", "JNJ", "PFE",
    "KO", "PEP", "WMT", "DIS", "BA", "CAT", "GE", "F", "GM", "PLTR", "COIN", "MSTR", "SOFI",
    "HOOD", "RIVN", "LCID", "UBER", "LYFT", "SHOP", "PYPL", "INTC", "MU", "QCOM", "TSM", "ASML",
    "ARM", "SMCI", "SPY", "QQQ", "DIA", "IWM", "VTI", "VOO", "ARKK", "GLD", "SLV", "TLT", "USO",
    "XLE", "XLF", "XLK", "BTC/USD", "ETH/USD",
];

pub(crate) fn completion_display(symbol: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        symbol.to_string()
    } else {
        format!("{symbol}  ·  {name}")
    }
}

#[derive(Clone)]

pub(crate) struct SearchHit {
    pub(crate) symbol: String,
    pub(crate) name: String,
}

pub(crate) fn short_name(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= 48 {
        return name.to_string();
    }
    let mut short = name.chars().take(47).collect::<String>();
    short.push('…');
    short
}

impl SearchHit {
    fn display(&self) -> String {
        completion_display(&self.symbol, &short_name(&self.name))
    }

    fn markup(&self) -> String {
        let symbol = glib::markup_escape_text(&self.symbol);
        let name = short_name(&self.name);
        if name.is_empty() {
            format!("<b>{symbol}</b>")
        } else {
            format!(
                "<b>{symbol}</b>  <span foreground=\"{}\">·  {}</span>",
                theme::muted_hex(),
                glib::markup_escape_text(&name)
            )
        }
    }
}

#[derive(Clone)]
pub(crate) struct SearchActivation {
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) symbol_label: Label,
    pub(crate) chart: DrawingArea,
    pub(crate) ensure_chart: Rc<dyn Fn()>,
    pub(crate) watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    pub(crate) rows: WatchRows,
    pub(crate) options: ResolveOptions,
}

impl SearchActivation {
    pub(crate) fn activate(&self, symbol: &str) {
        activate_symbol(
            symbol,
            &self.state,
            &self.symbol_label,
            &self.chart,
            &self.ensure_chart,
            &self.watches,
            &self.rows,
            &self.options,
        );
    }
}

pub(crate) fn search_hits(
    query: &str,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
) -> Vec<SearchHit> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let needle = query.to_ascii_lowercase();
    let watch_symbols = watchlist_union(watchlists);
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |symbol: String, name: String, candidates: &mut Vec<(String, String)>| {
        if seen.insert(symbol.to_ascii_uppercase()) {
            candidates.push((symbol, name));
        }
    };
    for symbol in &watch_symbols {
        let name = assets
            .iter()
            .find(|asset| asset.symbol.eq_ignore_ascii_case(symbol))
            .map(|asset| asset.name.clone())
            .unwrap_or_default();
        push(symbol.clone(), name, &mut candidates);
    }
    if assets.is_empty() {
        for symbol in SYMBOL_CATALOG {
            push((*symbol).to_string(), String::new(), &mut candidates);
        }
    } else {
        for asset in assets.iter().filter(|asset| {
            asset.tradable && matches!(asset.asset_class.as_str(), "us_equity" | "crypto")
        }) {
            push(asset.symbol.clone(), asset.name.clone(), &mut candidates);
        }
    }

    let mut buckets: [Vec<SearchHit>; 5] = std::array::from_fn(|_| Vec::new());
    for (symbol, name) in candidates {
        let symbol_lower = symbol.to_ascii_lowercase();
        let name_lower = name.to_ascii_lowercase();
        let in_watchlist = watch_symbols
            .iter()
            .any(|value| value.eq_ignore_ascii_case(&symbol));
        let bucket =
            if in_watchlist && (symbol_lower.contains(&needle) || name_lower.contains(&needle)) {
                0
            } else if symbol_lower.starts_with(&needle) {
                1
            } else if name_lower.starts_with(&needle) {
                2
            } else if symbol_lower.contains(&needle) {
                3
            } else if name_lower.contains(&needle) {
                4
            } else {
                continue;
            };
        buckets[bucket].push(SearchHit { symbol, name });
    }
    let mut output = Vec::new();
    for mut bucket in buckets {
        bucket.sort_by(|left, right| left.symbol.cmp(&right.symbol));
        output.extend(bucket);
        if output.len() >= 8 {
            break;
        }
    }
    output.truncate(8);
    output
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn refresh_search_results(
    entry: &gtk4::Entry,
    menu: &gtk4::Box,
    overlay: &gtk4::Overlay,
    list: &ListBox,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
) {
    let query = entry.text();
    if query.trim().is_empty() {
        clear_search_results(menu, hits, index);
        return;
    }
    let matches = search_hits(&query, assets, watchlists);
    show_search_results(entry, menu, overlay, list, hits, index, matches);
}

pub(crate) fn clear_search_results(
    menu: &gtk4::Box,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
) {
    menu.set_visible(false);
    hits.borrow_mut().clear();
    index.set(0);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_search_results(
    entry: &gtk4::Entry,
    menu: &gtk4::Box,
    overlay: &gtk4::Overlay,
    list: &ListBox,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
    matches: Vec<SearchHit>,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    if matches.is_empty() {
        clear_search_results(menu, hits, index);
        return;
    }
    let mut widest = 0;
    for hit in &matches {
        let label = Label::new(None);
        label.set_markup(&hit.markup());
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(64);
        label.add_css_class("search-result");
        label.set_margin_top(7);
        label.set_margin_bottom(7);
        label.set_margin_start(12);
        label.set_margin_end(12);
        let row = ListBoxRow::new();
        row.set_widget_name(&hit.symbol);
        row.set_can_focus(false);
        row.set_focus_on_click(false);
        row.add_css_class("search-row");
        row.set_child(Some(&label));
        list.append(&row);
        let layout = entry.create_pango_layout(Some(&hit.display()));
        widest = widest.max(layout.pixel_size().0);
    }
    let width = (widest + 40).clamp(280, 560);
    menu.set_size_request(width, -1);
    list.set_size_request(width, -1);
    if let Some(bounds) = entry.compute_bounds(overlay) {
        let max_x = overlay.width().saturating_sub(width + 8).max(8);
        let x = (bounds.x() as i32).min(max_x);
        let y = ((bounds.y() + bounds.height()) as i32 + 4).max(0);
        menu.set_margin_start(x);
        menu.set_margin_top(y);
    } else {
        menu.set_margin_start(640);
        menu.set_margin_top(4);
    }
    index.set(0);
    if let Some(row) = list.row_at_index(0) {
        list.select_row(Some(&row));
    }
    *hits.borrow_mut() = matches;
    menu.set_visible(true);
}

pub(crate) fn widget_has_ancestor(widget: &gtk4::Widget, ancestor: &gtk4::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(current_widget) = current {
        if &current_widget == ancestor {
            return true;
        }
        current = current_widget.parent();
    }
    false
}

pub(crate) fn step_search_selection(
    list: &ListBox,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
    delta: isize,
) {
    let count = hits.borrow().len();
    if count == 0 {
        return;
    }
    let current = index.get().min(count - 1);
    let next = if delta > 0 {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    };
    index.set(next);
    if let Some(row) = list.row_at_index(next as i32) {
        list.select_row(Some(&row));
    }
}
