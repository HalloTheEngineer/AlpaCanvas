//! Market heatmap window: index, custom, and portfolio sources.

use crate::gui::state as ui_state;
use crate::gui::{AppState, QuoteState};
use gtk4::ApplicationWindow;
use std::cell::RefCell;
use std::rc::Rc;

mod dev;
mod editor;
mod store;
mod ui;
mod view;

use super::search_tv::chart_symbol;
use super::watchlist::{activate_symbol, WatchCtx};
use alpa_client::{NetworkSource, NetworkTap};
use alpa_domain::{
    Asset, HeatmapData, HeatmapMetric, HeatmapScale, HeatmapTile, Position, TreemapRect,
};
use alpa_tradingview::heatmap::{self as tv, HEATMAP_URL};
use chrono::{DateTime, Utc};
use rust_decimal::prelude::ToPrimitive;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use store::HeatmapStore;
use tracing::warn;

/// How often an index or custom map refreshes while the window is open.
const SCAN_REFRESH: Duration = Duration::from_secs(60);

/// Outer percentages offered by the manual colour scale.
pub(crate) const SCALES: [f64; 5] = [1.0, 2.0, 3.0, 5.0, 10.0];

/// Which map is showing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HeatmapSource {
    Portfolio,
    Index(&'static str),
    Custom(String),
}

impl HeatmapSource {
    pub(crate) fn id(&self) -> String {
        match self {
            Self::Portfolio => "portfolio".to_string(),
            Self::Index(id) => format!("index:{id}"),
            Self::Custom(name) => format!("custom:{name}"),
        }
    }

    pub(crate) fn parse(value: &str, store: &HeatmapStore) -> Option<Self> {
        if value == "portfolio" {
            return Some(Self::Portfolio);
        }
        let (kind, rest) = value.split_once(':')?;
        match kind {
            "index" => tv::index_by_id(rest).map(|index| Self::Index(index.id)),
            "custom" => store.saved(rest).map(|_| Self::Custom(rest.to_string())),
            _ => None,
        }
    }

    pub(crate) fn label(&self, store: &HeatmapStore) -> String {
        match self {
            Self::Portfolio => "Portfolio".to_string(),
            Self::Index(id) => tv::index_by_id(id)
                .map(|index| index.label.to_string())
                .unwrap_or_else(|| id.to_string()),
            Self::Custom(name) => store
                .saved(name)
                .map(|saved| saved.name.clone())
                .unwrap_or_else(|| name.clone()),
        }
    }

    pub(crate) fn is_scan(&self) -> bool {
        !matches!(self, Self::Portfolio)
    }
}

/// Area weighting for scan sources.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum HeatmapSize {
    #[default]
    MarketCap,
    Equal,
}

impl HeatmapSize {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::MarketCap => "market_cap",
            Self::Equal => "equal",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "market_cap" | "cap" => Some(Self::MarketCap),
            "equal" => Some(Self::Equal),
            _ => None,
        }
    }
}

/// How tile colours pick their percentage buckets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ColorScaleMode {
    /// Derive the buckets from the map's own values, like TradingView.
    Auto,
    /// Use a fixed outer percentage from `SCALES`.
    Fixed(f64),
}

impl ColorScaleMode {
    pub(crate) fn as_str(self) -> String {
        match self {
            Self::Auto => "auto".to_string(),
            Self::Fixed(limit) => format!("{limit:.0}"),
        }
    }

    pub(crate) fn parse(value: Option<&str>) -> Self {
        let Some(value) = value else {
            return Self::Auto;
        };
        let Ok(limit) = value.trim().parse::<f64>() else {
            return Self::Auto;
        };
        SCALES
            .iter()
            .copied()
            .find(|scale| (scale - limit).abs() < 0.01)
            .map(Self::Fixed)
            .unwrap_or(Self::Auto)
    }
}

pub(crate) struct HeatmapState {
    pub source: HeatmapSource,
    pub metric: HeatmapMetric,
    pub size_mode: HeatmapSize,
    pub scale_mode: ColorScaleMode,
    pub scale: HeatmapScale,
    pub group_sector: bool,
    pub data: Option<HeatmapData>,
    pub loading: bool,
    pub error: Option<String>,
    pub updated: Option<DateTime<Utc>>,
    pub last_fetch: Option<Instant>,
    pub generation: u64,
    pub revision: u64,
    pub hover: Option<usize>,
    /// Sector label the map is focused on, if any.
    pub focus: Option<String>,
}

impl Default for HeatmapState {
    fn default() -> Self {
        Self {
            source: HeatmapSource::Index("us-spx"),
            metric: HeatmapMetric::Day,
            size_mode: HeatmapSize::MarketCap,
            scale_mode: ColorScaleMode::Auto,
            scale: HeatmapScale::fixed(3.0),
            group_sector: true,
            data: None,
            loading: false,
            error: None,
            updated: None,
            last_fetch: None,
            generation: 0,
            revision: 0,
            hover: None,
            focus: None,
        }
    }
}

/// A sidebar row and the text the filter searches.
pub(crate) struct SidebarRow {
    pub row: gtk4::ListBoxRow,
    pub text: String,
    pub header: bool,
}

pub(crate) struct HeatmapWindow {
    pub page: gtk4::Box,
    pub ctx: WatchCtx,
    pub active: std::cell::Cell<bool>,
    pub state: Rc<RefCell<HeatmapState>>,
    pub store: Rc<RefCell<HeatmapStore>>,
    pub drawing: gtk4::DrawingArea,
    pub legend: gtk4::DrawingArea,
    pub sidebar: gtk4::ListBox,
    pub sidebar_filter: gtk4::Entry,
    pub new_button: gtk4::Button,
    pub sidebar_rows: RefCell<Vec<SidebarRow>>,
    pub title: gtk4::Label,
    pub subtitle: gtk4::Label,
    pub status: gtk4::Label,
    pub detail: gtk4::Label,
    pub metric: gtk4::DropDown,
    pub size: gtk4::DropDown,
    pub scale: gtk4::DropDown,
    pub sectors: gtk4::ToggleButton,
    pub save: gtk4::Button,
    pub refresh_button: gtk4::Button,
    pub focus_back: gtk4::Button,
    pub syncing: std::cell::Cell<bool>,
    pub layout: RefCell<view::LayoutCache>,
    pub paint: RefCell<view::PaintCache>,
    pub text: Rc<RefCell<view::TextCache>>,
    pub logos: RefCell<view::LogoCache>,
    pub labels: RefCell<Vec<(TreemapRect, usize)>>,
    pub zoom: std::cell::Cell<f64>,
    pub zoom_changed: std::cell::Cell<bool>,
    pub pan: std::cell::Cell<(f64, f64)>,
    pub pointer: std::cell::Cell<(f64, f64)>,
}

impl HeatmapWindow {
    /// Pause background refreshes when the tab is hidden.
    pub(crate) fn set_active(&self, active: bool) {
        self.active.set(active);
        if active {
            ui::sync(self);
        }
    }

    pub(crate) fn tab_title(&self) -> String {
        let title = self.title.text().to_string();
        if title.trim().is_empty() {
            "Heatmap".to_string()
        } else {
            title
        }
    }

    pub(crate) fn source_id(&self) -> Option<String> {
        Some(self.state.borrow().source.id())
    }
}

pub(crate) fn build_tab(ctx: &WatchCtx) -> Rc<HeatmapWindow> {
    let options = ctx.options.clone();
    let store = Rc::new(RefCell::new(HeatmapStore::load(&options)));
    let mut initial = HeatmapState::default();
    {
        let saved = store.borrow();
        initial.source = saved
            .source
            .as_deref()
            .and_then(|id| HeatmapSource::parse(id, &saved))
            .unwrap_or(HeatmapSource::Index("us-spx"));
        initial.metric = saved
            .metric
            .as_deref()
            .and_then(HeatmapMetric::parse)
            .unwrap_or(HeatmapMetric::Day);
        initial.size_mode = saved
            .size
            .as_deref()
            .and_then(HeatmapSize::parse)
            .unwrap_or(HeatmapSize::MarketCap);
        initial.scale_mode = ColorScaleMode::parse(saved.scale.as_deref());
        initial.group_sector = saved.group_sector.unwrap_or(true);
    }
    initial.metric = fit_metric(&initial.source, initial.metric);
    let state = Rc::new(RefCell::new(initial));
    let view = ui::build(ctx, &state, &store);
    view.active.set(true);
    let weak = Rc::downgrade(&view);
    gtk4::glib::timeout_add_seconds_local(1, move || {
        let Some(view) = weak.upgrade() else {
            return gtk4::glib::ControlFlow::Break;
        };
        if view.active.get() {
            tick(&view);
        }
        gtk4::glib::ControlFlow::Continue
    });
    ui::sync(&view);
    refresh(&view, true);
    view
}

/// Open the heatmap as a workspace tab.
pub(crate) fn open(_parent: &ApplicationWindow, _ctx: &WatchCtx) {
    super::tabs::open_heatmap();
}

fn tick(window: &Rc<HeatmapWindow>) {
    let (source, loading, last_fetch) = {
        let state = window.state.borrow();
        (state.source.clone(), state.loading, state.last_fetch)
    };
    if matches!(source, HeatmapSource::Portfolio) {
        let data = portfolio_data(&window.ctx.state.borrow());
        let changed = window
            .state
            .borrow()
            .data
            .as_ref()
            .is_none_or(|current| current != &data);
        if changed {
            let mut state = window.state.borrow_mut();
            state.data = Some(data);
            refresh_scale(&mut state);
            state.revision = state.revision.wrapping_add(1);
            state.updated = Some(Utc::now());
            state.last_fetch = Some(Instant::now());
            drop(state);
            ui::sync_data(window);
        }
    } else if !loading && last_fetch.is_none_or(|at| at.elapsed() >= SCAN_REFRESH) {
        refresh(window, false);
    }
    ui::sync_age(window);
}

/// Reload the selected source. A forced refresh supersedes an in-flight one.
pub(crate) fn refresh(window: &Rc<HeatmapWindow>, force: bool) {
    let (source, generation, custom_symbols) = {
        let mut state = window.state.borrow_mut();
        if state.loading && !force {
            return;
        }
        state.generation = state.generation.wrapping_add(1);
        state.loading = true;
        state.error = None;
        state.hover = None;
        let source = state.source.clone();
        let symbols = match &source {
            HeatmapSource::Custom(name) => match window.store.borrow().symbols_for(name) {
                Some(symbols) if !symbols.is_empty() => Some(symbols.clone()),
                _ => None,
            },
            _ => None,
        };
        (source, state.generation, symbols)
    };

    if matches!(source, HeatmapSource::Custom(_)) && custom_symbols.is_none() {
        let mut state = window.state.borrow_mut();
        state.loading = false;
        state.error = Some("This custom heatmap no longer exists".to_string());
        drop(state);
        ui::sync(window);
        return;
    }

    if matches!(source, HeatmapSource::Portfolio) {
        let data = portfolio_data(&window.ctx.state.borrow());
        let mut state = window.state.borrow_mut();
        state.data = Some(data);
        refresh_scale(&mut state);
        state.loading = false;
        state.updated = Some(Utc::now());
        state.last_fetch = Some(Instant::now());
        state.revision = state.revision.wrapping_add(1);
        drop(state);
        ui::sync(window);
        return;
    }

    ui::sync(window);
    let tap = NetworkTap::new(&window.ctx.state.borrow().core.network);
    let (tx, rx) = async_channel::bounded(1);
    let worker_source = source.clone();
    std::thread::spawn(move || {
        let started = Instant::now();
        let outcome = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| {
                runtime.block_on(async {
                    match &worker_source {
                        HeatmapSource::Index(id) => {
                            let index =
                                tv::index_by_id(id).ok_or_else(|| format!("Unknown index {id}"))?;
                            tap.http_request(
                                NetworkSource::TradingViewHttp,
                                "POST",
                                HEATMAP_URL,
                                1,
                            );
                            match tv::index_heatmap(index).await {
                                Ok(response) => {
                                    tap.http_response_meta(
                                        NetworkSource::TradingViewHttp,
                                        "POST",
                                        &response.url,
                                        response.status,
                                        response
                                            .elapsed_ms
                                            .max(started.elapsed().as_millis() as u64),
                                        response.bytes,
                                        1,
                                        Some(format!(
                                            "{} tiles of {}",
                                            response.data.tiles.len(),
                                            response.data.total
                                        )),
                                        false,
                                    );
                                    Ok(response.data)
                                }
                                Err(error) => {
                                    tap.http_error(
                                        NetworkSource::TradingViewHttp,
                                        "POST",
                                        HEATMAP_URL,
                                        1,
                                        started.elapsed().as_millis() as u64,
                                        &error.to_string(),
                                    );
                                    Err(error.to_string())
                                }
                            }
                        }
                        HeatmapSource::Custom(_) => {
                            let symbols = custom_symbols.unwrap_or_default();
                            tap.http_request(
                                NetworkSource::TradingViewHttp,
                                "POST",
                                HEATMAP_URL,
                                1,
                            );
                            match tv::symbols_heatmap(&symbols).await {
                                Ok(response) => {
                                    tap.http_response_meta(
                                        NetworkSource::TradingViewHttp,
                                        "POST",
                                        &response.url,
                                        response.status,
                                        response
                                            .elapsed_ms
                                            .max(started.elapsed().as_millis() as u64),
                                        response.bytes,
                                        1,
                                        Some(format!(
                                            "{} tiles, {} missing",
                                            response.data.tiles.len(),
                                            response.data.missing.len()
                                        )),
                                        false,
                                    );
                                    Ok(response.data)
                                }
                                Err(error) => {
                                    tap.http_error(
                                        NetworkSource::TradingViewHttp,
                                        "POST",
                                        HEATMAP_URL,
                                        1,
                                        started.elapsed().as_millis() as u64,
                                        &error.to_string(),
                                    );
                                    Err(error.to_string())
                                }
                            }
                        }
                        HeatmapSource::Portfolio => unreachable!(),
                    }
                })
            });
        let _ = tx.send_blocking(outcome);
    });

    let window = window.clone();
    gtk4::glib::spawn_future_local(async move {
        let Ok(outcome) = rx.recv().await else {
            return;
        };
        let mut state = window.state.borrow_mut();
        if state.generation != generation || state.source != source {
            return;
        }
        state.loading = false;
        state.last_fetch = Some(Instant::now());
        match outcome {
            Ok(data) => {
                state.data = Some(data);
                refresh_scale(&mut state);
                state.error = None;
                state.updated = Some(Utc::now());
                state.revision = state.revision.wrapping_add(1);
            }
            Err(error) => state.error = Some(error),
        }
        drop(state);
        ui::sync(&window);
    });
}

/// Switch the selected source, clearing the old map first.
pub(crate) fn select_source(window: &Rc<HeatmapWindow>, source: HeatmapSource) {
    {
        let mut state = window.state.borrow_mut();
        if state.source == source {
            return;
        }
        state.source = source;
        state.metric = fit_metric(&state.source, state.metric);
        state.data = None;
        state.error = None;
        state.updated = None;
        state.last_fetch = None;
        state.hover = None;
        state.focus = None;
        state.loading = false;
    }
    view::reset(window);
    persist_prefs(window);
    ui::sync(window);
    refresh(window, true);
}

/// Focus one sector, or clear the focus when `sector` is `None`.
pub(crate) fn set_focus(window: &Rc<HeatmapWindow>, sector: Option<String>) {
    {
        let mut state = window.state.borrow_mut();
        if state.focus == sector {
            return;
        }
        state.focus = sector;
        state.hover = None;
    }
    view::reset(window);
    ui::sync_controls(window);
    view::redraw(window);
    ui::update_detail(window);
}

/// Leave a focused sector and clear any zoom or pan.
pub(crate) fn reset_view(window: &Rc<HeatmapWindow>) {
    let focused = window.state.borrow().focus.is_some();
    if focused {
        set_focus(window, None);
    }
    view::reset(window);
    view::redraw(window);
    ui::sync_controls(window);
}

pub(crate) fn set_metric(window: &Rc<HeatmapWindow>, metric: HeatmapMetric) {
    {
        let mut state = window.state.borrow_mut();
        if state.metric == metric {
            return;
        }
        state.metric = metric;
        refresh_scale(&mut state);
    }
    persist_prefs(window);
    ui::sync_status(window);
    view::redraw(window);
    ui::update_detail(window);
}

pub(crate) fn set_size(window: &Rc<HeatmapWindow>, size: HeatmapSize) {
    {
        let mut state = window.state.borrow_mut();
        if state.size_mode == size {
            return;
        }
        state.size_mode = size;
    }
    persist_prefs(window);
    view::redraw(window);
}

pub(crate) fn set_scale_mode(window: &Rc<HeatmapWindow>, mode: ColorScaleMode) {
    {
        let mut state = window.state.borrow_mut();
        if state.scale_mode == mode {
            return;
        }
        state.scale_mode = mode;
        refresh_scale(&mut state);
    }
    persist_prefs(window);
    view::redraw(window);
}

pub(crate) fn set_sector_groups(window: &Rc<HeatmapWindow>, enabled: bool) {
    {
        let mut state = window.state.borrow_mut();
        if state.group_sector == enabled {
            return;
        }
        state.group_sector = enabled;
    }
    persist_prefs(window);
    view::redraw(window);
}

pub(crate) fn persist_prefs(window: &HeatmapWindow) {
    let (source, metric, size, scale, group) = {
        let state = window.state.borrow();
        (
            state.source.id(),
            state.metric.as_str().to_string(),
            state.size_mode.as_str().to_string(),
            state.scale_mode.as_str(),
            state.group_sector,
        )
    };
    {
        let mut store = window.store.borrow_mut();
        store.source = Some(source);
        store.metric = Some(metric);
        store.size = Some(size);
        store.scale = Some(scale);
        store.group_sector = Some(group);
    }
    if let Err(error) = window.store.borrow().save(&window.ctx.options) {
        warn!(%error, "could not save heatmap preferences");
    }
}

/// Recompute the tile buckets from the current map and metric.
fn refresh_scale(state: &mut HeatmapState) {
    let scale = match state.scale_mode {
        ColorScaleMode::Auto => {
            let values = state
                .data
                .as_ref()
                .map(|data| {
                    data.tiles
                        .iter()
                        .filter_map(|tile| state.metric.value(tile))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            HeatmapScale::auto(values)
        }
        ColorScaleMode::Fixed(limit) => HeatmapScale::fixed(limit),
    };
    state.scale = scale;
}

fn fit_metric(source: &HeatmapSource, metric: HeatmapMetric) -> HeatmapMetric {
    if source.is_scan() {
        if metric.is_scan() {
            metric
        } else {
            HeatmapMetric::Day
        }
    } else if matches!(metric, HeatmapMetric::OpenPnl) {
        metric
    } else {
        HeatmapMetric::Day
    }
}

fn portfolio_data(state: &AppState) -> HeatmapData {
    portfolio_tiles(
        &state.account.positions,
        &state.series.quotes,
        &state.account.assets,
    )
}

fn portfolio_tiles(
    positions: &[Position],
    quotes: &HashMap<String, QuoteState>,
    assets: &[Asset],
) -> HeatmapData {
    let mut tiles = Vec::new();
    for position in positions {
        let symbol = position.symbol.as_str().to_string();
        let quote = quotes.get(&symbol);
        let price = quote
            .map(|quote| quote.price)
            .or(position.current_price)
            .and_then(|price| price.to_f64());
        let size = position
            .market_value
            .and_then(|value| value.to_f64())
            .map(f64::abs)
            .filter(|value| value.is_finite() && *value > 0.0)
            .or_else(|| {
                let qty = position.qty.to_f64()?.abs();
                let price = quote
                    .map(|quote| quote.price)
                    .or(position.current_price)
                    .and_then(|price| price.to_f64())?;
                let size = qty * price;
                (size.is_finite() && size > 0.0).then_some(size)
            });
        let Some(size) = size else {
            continue;
        };
        let change = quote
            .and_then(|quote| {
                let price = quote.price.to_f64()?;
                let close = quote.last_close?.to_f64()?;
                (close > 0.0).then_some((price / close - 1.0) * 100.0)
            })
            .or_else(|| {
                let price = position.current_price?.to_f64()?;
                let close = position.lastday_price?.to_f64()?;
                (close > 0.0).then_some((price / close - 1.0) * 100.0)
            })
            .or_else(|| {
                position
                    .change_today
                    .and_then(|value| value.to_f64())
                    .map(|value| value * 100.0)
            });
        let pnl_pct = position
            .unrealized_plpc
            .and_then(|value| value.to_f64())
            .map(|value| value * 100.0);
        let asset = assets.iter().find(|asset| {
            asset.symbol.eq_ignore_ascii_case(&symbol)
                || asset.symbol.eq_ignore_ascii_case(position.symbol.as_str())
        });
        let ticker = symbol.rsplit(':').next().unwrap_or(&symbol).to_string();
        tiles.push(HeatmapTile {
            symbol,
            ticker,
            name: asset.map(|asset| asset.name.clone()).unwrap_or_default(),
            exchange: asset
                .map(|asset| asset.exchange.clone())
                .unwrap_or_default(),
            price,
            change,
            size,
            pnl_pct,
            ..HeatmapTile::default()
        });
    }
    let total = tiles.len();
    HeatmapData {
        tiles,
        total,
        missing: Vec::new(),
    }
}

/// Resolve a tile to the symbol form the chart should load. Exchange-qualified
/// symbols are TradingView-only; the chart guards the source.
pub(crate) fn tile_chart_symbol(tile: &HeatmapTile) -> String {
    chart_symbol(&tile.exchange, &tile.ticker, &tile.symbol)
}

pub(crate) use dev::{dev_activate, dev_close, dev_open_editor, dev_select};

fn activation_symbol(window: &HeatmapWindow, index: usize) -> Option<String> {
    let (symbol, market_data) = {
        let state = window.state.borrow();
        let tile = state.data.as_ref().and_then(|data| data.tiles.get(index))?;
        (
            tile_chart_symbol(tile),
            window.ctx.state.borrow().settings.market_data,
        )
    };
    if symbol.contains(':') && market_data != ui_state::MarketDataSource::TradingView {
        window.status.set_text(&format!(
            "{symbol} needs the TradingView market-data source"
        ));
        return None;
    }
    Some(symbol)
}

/// Load a clicked tile on the main chart and keep the heatmap open.
pub(crate) fn activate_tile(window: &HeatmapWindow, index: usize) {
    let Some(symbol) = activation_symbol(window, index) else {
        return;
    };
    let ctx = &window.ctx;
    activate_symbol(
        &symbol,
        &ctx.state,
        &ctx.symbol_label,
        &ctx.chart,
        &ctx.ensure_chart,
        &ctx.watches,
        &ctx.rows,
        &ctx.options,
    );
}

/// Open a clicked tile in a new Chart tab and keep the heatmap open.
pub(crate) fn activate_tile_in_new_tab(window: &HeatmapWindow, index: usize) {
    let Some(symbol) = activation_symbol(window, index) else {
        return;
    };
    let ctx = &window.ctx;
    super::watchlist_rows::activate_symbol_in_new_tab(&symbol, &ctx.watches, &ctx.rows);
}

#[cfg(test)]
mod tests;
