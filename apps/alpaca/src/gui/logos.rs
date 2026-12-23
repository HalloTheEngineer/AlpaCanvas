//! Ticker logos with provider-specific disk caches.
//!
//! Elbstream serves PNGs directly; TradingView resolves a symbol to its
//! logoid through the public symbol search and serves an SVG from its logo
//! CDN. Logos are drawn inside a circular clip so every provider has the same
//! silhouette.

use super::ui_state::LogoProvider;
use gtk4::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*, Label, Stack};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, OnceLock},
    time::Duration,
};

const ELBSTREAM_BASE: &str = "https://api.elbstream.com/logos/symbol";
const TRADINGVIEW_SEARCH: &str = "https://symbol-search.tradingview.com/symbol_search/v3/";
const TRADINGVIEW_LOGO: &str = "https://s3-symbol-logo.tradingview.com";
const TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const MISSING_TTL: Duration = Duration::from_secs(24 * 60 * 60);

struct LogoResult {
    provider: LogoProvider,
    symbol: String,
    bytes: Option<Vec<u8>>,
}

static INIT: OnceLock<()> = OnceLock::new();
static RESULTS: OnceLock<async_channel::Sender<LogoResult>> = OnceLock::new();
static JOBS: OnceLock<mpsc::Sender<LogoJob>> = OnceLock::new();

type LogoCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

thread_local! {
    static TEXTURES: RefCell<HashMap<String, gdk::Texture>> = RefCell::new(HashMap::new());
    static WAITING: RefCell<HashMap<String, Vec<LogoCallback>>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static MISSING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static PROVIDER: Cell<LogoProvider> = const { Cell::new(LogoProvider::Elbstream) };
    static REVISION: Cell<u64> = const { Cell::new(1) };
    static REGISTRY: RefCell<Vec<(String, glib::WeakRef<Stack>)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone)]
struct LogoJob {
    provider: LogoProvider,
    symbol: String,
}

fn key(provider: LogoProvider, symbol: &str) -> String {
    format!("{}:{symbol}", provider.as_str())
}

fn init() {
    INIT.get_or_init(|| {
        let (tx, rx) = async_channel::unbounded();
        let _ = RESULTS.set(tx);
        glib::spawn_future_local(async move {
            while let Ok(result) = rx.recv().await {
                if result.provider != provider() {
                    continue;
                }
                let texture = result.bytes.as_deref().and_then(decode);
                let cache_key = key(result.provider, &result.symbol);
                if let Some(texture) = &texture {
                    TEXTURES.with(|cache| {
                        cache
                            .borrow_mut()
                            .insert(cache_key.clone(), texture.clone());
                    });
                }
                PENDING.with(|pending| {
                    pending.borrow_mut().remove(&cache_key);
                });
                if texture.is_none() {
                    MISSING.with(|missing| {
                        missing.borrow_mut().insert(cache_key.clone());
                    });
                } else {
                    MISSING.with(|missing| {
                        missing.borrow_mut().remove(&cache_key);
                    });
                }
                let callbacks = WAITING
                    .with(|waiting| waiting.borrow_mut().remove(&cache_key).unwrap_or_default());
                let bytes = result.bytes.clone();
                for callback in callbacks {
                    callback(bytes.clone());
                }
            }
        });
        let _ = JOBS.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<LogoJob>();
            std::thread::Builder::new()
                .name("alpa-logos".into())
                .spawn(move || worker(rx))
                .ok();
            tx
        });
    });
}

/// Switch logo providers and refresh every live logo widget.
pub(crate) fn set_provider(next: LogoProvider) {
    if provider() == next {
        return;
    }
    PROVIDER.with(|active| active.set(next));
    REVISION.with(|revision| revision.set(revision.get().wrapping_add(1)));
    TEXTURES.with(|cache| cache.borrow_mut().clear());
    MISSING.with(|missing| missing.borrow_mut().clear());
    PENDING.with(|pending| pending.borrow_mut().clear());
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.retain(|(symbol, weak)| {
            let Some(stack) = weak.upgrade() else {
                return false;
            };
            stack.set_visible_child_name("fallback");
            if let Some(view) = stack.child_by_name("logo").and_downcast::<LogoView>() {
                attach(symbol, next, &stack, &view, true);
            }
            true
        });
    });
}

fn provider() -> LogoProvider {
    PROVIDER.with(Cell::get)
}

/// Increments whenever the provider changes, so caches outside the logo
/// widgets can drop textures drawn for the previous provider.
pub(crate) fn revision() -> u64 {
    REVISION.with(Cell::get)
}

/// High-resolution logo for Cairo drawing. SVG assets are rasterized at
/// several times their intrinsic size so they stay sharp on large tiles and
/// scaled text.
pub(crate) fn texture_hd(symbol: &str, callback: impl FnOnce(Option<gdk::Texture>) + 'static) {
    request_bytes(symbol, move |bytes| {
        callback(bytes.as_deref().and_then(decode_hd));
    });
}

fn request_bytes(symbol: &str, callback: impl FnOnce(Option<Vec<u8>>) + 'static) {
    init();
    let logo_symbol = symbol.split('/').next().unwrap_or(symbol).to_string();
    let active = provider();
    let cache_key = key(active, &logo_symbol);
    if MISSING.with(|missing| missing.borrow().contains(&cache_key)) {
        callback(None);
        return;
    }
    for path in cache_candidates(active, &logo_symbol) {
        if let Ok(bytes) = fs::read(&path) {
            if !fresh(&path, TTL) {
                enqueue_job(active, &logo_symbol);
            }
            callback(Some(bytes));
            return;
        }
    }
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .entry(cache_key)
            .or_default()
            .push(Box::new(callback));
    });
    enqueue_job(active, &logo_symbol);
}

fn enqueue_job(provider: LogoProvider, symbol: &str) {
    let cache_key = key(provider, symbol);
    let should_send = PENDING.with(|pending| pending.borrow_mut().insert(cache_key));
    if should_send {
        if let Some(jobs) = JOBS.get() {
            let _ = jobs.send(LogoJob {
                provider,
                symbol: symbol.to_string(),
            });
        }
    }
}

pub fn widget(symbol: &str, size: i32) -> Stack {
    widget_inner(symbol, size, true)
}

/// Build a logo from loaded textures and disk cache only. Search results use
/// this to avoid launching a fetch for every row; uncached symbols keep their
/// monogram fallback until a later result rebuild.
pub fn cached_widget(symbol: &str, size: i32) -> Stack {
    widget_inner(symbol, size, false)
}

fn widget_inner(symbol: &str, size: i32, fetch: bool) -> Stack {
    init();
    let stack = Stack::new();
    crate::gui::ui_scale::size_request(&stack, size, size);
    // A box stretches its children to the row height; keep the logo's own
    // square slot instead of letting it grow into a tall, squashed oval.
    stack.set_valign(gtk4::Align::Center);
    stack.set_halign(gtk4::Align::Center);
    stack.add_css_class("ticker-logo");
    // Crypto pairs such as BTC/USD use the base asset for the logo lookup so
    // the slash never reaches the image endpoint.
    let logo_symbol = symbol.split('/').next().unwrap_or(symbol).to_string();
    let fallback = Label::new(Some(&logo_symbol.chars().next().unwrap_or('?').to_string()));
    fallback.add_css_class("ticker-logo-fallback");
    crate::gui::ui_scale::size_request(&fallback, size, size);
    fallback.set_xalign(0.5);
    fallback.set_valign(gtk4::Align::Center);
    let image = LogoView::new(size);
    stack.add_named(&fallback, Some("fallback"));
    stack.add_named(&image, Some("logo"));
    stack.set_visible_child_name("fallback");
    if fetch {
        REGISTRY.with(|registry| {
            registry
                .borrow_mut()
                .push((logo_symbol.clone(), stack.downgrade()));
        });
    }
    attach(&logo_symbol, provider(), &stack, &image, fetch);
    stack
}

fn attach(symbol: &str, provider: LogoProvider, stack: &Stack, view: &LogoView, fetch: bool) {
    let cache_key = key(provider, symbol);
    if let Some(texture) = TEXTURES.with(|cache| cache.borrow().get(&cache_key).cloned()) {
        apply(stack, view, &texture);
        return;
    }
    if MISSING.with(|missing| missing.borrow().contains(&cache_key)) {
        return;
    }
    for path in cache_candidates(provider, symbol) {
        if let Ok(texture) = gdk::Texture::from_filename(&path) {
            TEXTURES.with(|cache| {
                cache
                    .borrow_mut()
                    .insert(cache_key.clone(), texture.clone());
            });
            apply(stack, view, &texture);
            if fetch && !fresh(&path, TTL) {
                enqueue(provider, symbol, stack, view);
            }
            return;
        }
    }
    if fetch {
        enqueue(provider, symbol, stack, view);
    }
}

fn enqueue(provider: LogoProvider, symbol: &str, stack: &Stack, view: &LogoView) {
    let symbol = symbol.to_string();
    let stack = stack.clone();
    let view = view.clone();
    let cache_key = key(provider, &symbol);
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .entry(cache_key)
            .or_default()
            .push(Box::new(move |bytes| {
                if let Some(texture) = bytes.as_deref().and_then(decode) {
                    apply(&stack, &view, &texture);
                }
            }));
    });
    enqueue_job(provider, &symbol);
}

fn apply(stack: &Stack, view: &LogoView, texture: &gdk::Texture) {
    view.set_texture(texture);
    stack.set_visible_child_name("logo");
}

fn decode(bytes: &[u8]) -> Option<gdk::Texture> {
    let bytes = glib::Bytes::from(bytes);
    gdk::Texture::from_bytes(&bytes).ok()
}

/// Vector logos from TradingView are only 18 or 56 pixels wide. Rewriting the
/// root width, height, and viewBox lets the SVG loader rasterize them at a
/// usable size instead of upscaling the tiny intrinsic bitmap.
fn decode_hd(bytes: &[u8]) -> Option<gdk::Texture> {
    match upscale_svg(bytes, 224) {
        Some(scaled) => decode(&scaled),
        None => decode(bytes),
    }
}

fn upscale_svg(bytes: &[u8], target: u32) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<svg")?;
    let end = start + text[start..].find('>')?;
    let tag = &text[start..=end];
    let width = svg_length(tag, "width")?;
    let height = svg_length(tag, "height")?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let scale = f64::from(target) / width.max(height);
    let mut next = String::with_capacity(text.len() + 48);
    next.push_str(&text[..start]);
    let mut new_tag = tag.to_string();
    if !tag.contains("viewBox") {
        new_tag.insert_str(4, &format!(" viewBox=\"0 0 {width} {height}\""));
    }
    new_tag = replace_svg_length(&new_tag, "width", width * scale);
    new_tag = replace_svg_length(&new_tag, "height", height * scale);
    next.push_str(&new_tag);
    next.push_str(&text[end + 1..]);
    Some(next.into_bytes())
}

fn svg_length(tag: &str, name: &str) -> Option<f64> {
    let prefix = format!("{name}=\"");
    let start = tag.find(&prefix)? + prefix.len();
    let end = start + tag[start..].find('"')?;
    tag[start..end].trim().trim_end_matches("px").parse().ok()
}

fn replace_svg_length(tag: &str, name: &str, value: f64) -> String {
    let prefix = format!("{name}=\"");
    let Some(start) = tag.find(&prefix) else {
        return tag.to_string();
    };
    let Some(end) = tag[start + prefix.len()..].find('"') else {
        return tag.to_string();
    };
    let end = start + prefix.len() + end;
    let mut next = String::with_capacity(tag.len() + 8);
    next.push_str(&tag[..start + prefix.len()]);
    next.push_str(&format!("{value:.0}"));
    next.push_str(&tag[end..]);
    next
}

fn worker(rx: mpsc::Receiver<LogoJob>) {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("AlpaCanvas/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok();
    for job in rx {
        let bytes = load_or_fetch(client.as_ref(), job.provider, &job.symbol);
        if let Some(results) = RESULTS.get() {
            let _ = results.send_blocking(LogoResult {
                provider: job.provider,
                symbol: job.symbol,
                bytes,
            });
        }
    }
}

fn load_or_fetch(
    client: Option<&reqwest::blocking::Client>,
    provider: LogoProvider,
    symbol: &str,
) -> Option<Vec<u8>> {
    let cached = cache_path(provider, symbol);
    for path in cache_candidates(provider, symbol) {
        if fresh(&path, TTL) {
            if let Ok(bytes) = fs::read(&path) {
                return Some(bytes);
            }
        }
    }
    if let Some(path) = &cached {
        let missing = path.with_extension("missing");
        if fresh(&missing, MISSING_TTL) {
            return None;
        }
    }
    let client = client?;
    let bytes = match provider {
        LogoProvider::Elbstream => fetch_elbstream(client, symbol),
        LogoProvider::TradingView => fetch_tradingview(client, symbol),
    };
    let Some(bytes) = bytes else {
        if let Some(path) = &cached {
            mark_missing(path);
        }
        return cached.and_then(|path| fs::read(path).ok());
    };
    if let Some(path) = &cached {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, &bytes);
        let _ = fs::remove_file(path.with_extension("missing"));
    }
    Some(bytes)
}

fn fetch_elbstream(client: &reqwest::blocking::Client, symbol: &str) -> Option<Vec<u8>> {
    let response = client
        .get(format!("{ELBSTREAM_BASE}/{symbol}?format=png&size=64"))
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.bytes().ok().map(|bytes| bytes.to_vec())
}

fn fetch_tradingview(client: &reqwest::blocking::Client, symbol: &str) -> Option<Vec<u8>> {
    let logoid = cached_logoid(symbol).or_else(|| resolve_logoid(client, symbol))?;
    // The big variant is 56x56 instead of 18x18; fall back for logos that
    // have no big file.
    for suffix in ["--big", ""] {
        let response = client
            .get(format!("{TRADINGVIEW_LOGO}/{logoid}{suffix}.svg"))
            .send()
            .ok()?;
        if !response.status().is_success() {
            continue;
        }
        if let Ok(bytes) = response.bytes() {
            return Some(bytes.to_vec());
        }
    }
    None
}

fn cached_logoid(symbol: &str) -> Option<String> {
    let path = logoid_path(symbol)?;
    if !fresh(&path, TTL) {
        return None;
    }
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_string())
}

fn resolve_logoid(client: &reqwest::blocking::Client, symbol: &str) -> Option<String> {
    let query = symbol.replace('/', "");
    let response = client
        .get(TRADINGVIEW_SEARCH)
        .query(&[
            ("text", query.as_str()),
            ("hl", "1"),
            ("exchange", ""),
            ("lang", "en"),
            ("search_type", "undefined"),
            ("domain", "production"),
            ("sort_by_country", "US"),
        ])
        .header("Origin", "https://www.tradingview.com")
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let json: Value = response.json().ok()?;
    let logoid = pick_logoid(&json, symbol)?;
    if let Some(path) = logoid_path(symbol) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, &logoid);
    }
    Some(logoid)
}

fn pick_logoid(json: &Value, symbol: &str) -> Option<String> {
    let wanted = symbol
        .split(['/', ':'])
        .next_back()
        .unwrap_or(symbol)
        .trim()
        .to_ascii_uppercase();
    let symbols = json.get("symbols")?.as_array()?;
    let mut fallback = None;
    for item in symbols {
        let hit = item.get("symbol").and_then(Value::as_str).unwrap_or("");
        let hit = hit
            .replace("<em>", "")
            .replace("</em>", "")
            .rsplit(':')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        if hit != wanted {
            continue;
        }
        let Some(logoid) = item.get("logoid").and_then(Value::as_str) else {
            continue;
        };
        if item
            .get("is_primary_listing")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            return Some(logoid.to_string());
        }
        fallback.get_or_insert_with(|| logoid.to_string());
    }
    fallback
}

fn mark_missing(path: &Path) {
    let missing = path.with_extension("missing");
    if let Some(parent) = missing.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(missing, b"missing");
}

fn logoid_path(symbol: &str) -> Option<PathBuf> {
    Some(cache_path(LogoProvider::TradingView, symbol)?.with_extension("logoid"))
}

/// Candidate cache files, newest layout first. The legacy Elbstream path is
/// read so upgrades keep their downloaded logos.
fn cache_candidates(provider: LogoProvider, symbol: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = cache_path(provider, symbol) {
        paths.push(path);
    }
    if provider == LogoProvider::Elbstream {
        if let Some(legacy) = legacy_cache_path(symbol) {
            paths.push(legacy);
        }
    }
    paths
}

fn cache_path(provider: LogoProvider, symbol: &str) -> Option<PathBuf> {
    if symbol.is_empty()
        || !symbol
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'))
    {
        return None;
    }
    let root = dirs::cache_dir()?
        .join("alpacanvas")
        .join("logos")
        .join(provider.as_str());
    let extension = match provider {
        LogoProvider::Elbstream => "png",
        // Versioned so the original 18px TradingView icons are refetched as
        // the 56px big variant.
        LogoProvider::TradingView => "v2.svg",
    };
    Some(root.join(format!("{symbol}.{extension}")))
}

fn legacy_cache_path(symbol: &str) -> Option<PathBuf> {
    if symbol.is_empty()
        || !symbol
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'))
    {
        return None;
    }
    Some(
        dirs::cache_dir()?
            .join("alpacanvas")
            .join("logos")
            .join(format!("{symbol}.png")),
    )
}

fn fresh(path: &Path, ttl: Duration) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age < ttl)
}

/// The largest square that fits an allocation and stays centred in it.
///
/// Logos are drawn inside this square so a container that hands out a taller
/// or wider slot than the requested size still gets a circle, never an oval.
fn square_bounds(width: f32, height: f32) -> graphene::Rect {
    let side = width.min(height).max(0.0);
    graphene::Rect::new((width - side) / 2.0, (height - side) / 2.0, side, side)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct LogoView {
        pub texture: RefCell<Option<gdk::Texture>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LogoView {
        const NAME: &'static str = "AlpaLogoView";
        type Type = super::LogoView;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for LogoView {}

    impl WidgetImpl for LogoView {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let Some(texture) = self.texture.borrow().clone() else {
                return;
            };
            let bounds = square_bounds(self.obj().width() as f32, self.obj().height() as f32);
            if bounds.width() <= 0.0 {
                return;
            }
            let radius = bounds.width() / 2.0;
            let corner = graphene::Size::new(radius, radius);
            let rounded = gsk::RoundedRect::new(bounds, corner, corner, corner, corner);
            snapshot.push_rounded_clip(&rounded);
            snapshot.append_texture(&texture, &bounds);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct LogoView(ObjectSubclass<imp::LogoView>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl LogoView {
    fn new(size: i32) -> Self {
        let view: Self = glib::Object::builder().build();
        crate::gui::ui_scale::size_request(&view, size, size);
        view
    }

    fn set_texture(&self, texture: &gdk::Texture) {
        self.imp().texture.replace(Some(texture.clone()));
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tradingview_picks_primary_exact_listing() {
        let json = serde_json::json!({
            "symbols": [
                {"symbol": "NASDAQ:NVDA", "logoid": "nvidia", "is_primary_listing": false},
                {"symbol": "TSX:NVDA", "logoid": "other"},
                {"symbol": "<em>NVDA</em>", "logoid": "primary", "is_primary_listing": true}
            ]
        });
        assert_eq!(pick_logoid(&json, "NVDA").as_deref(), Some("primary"));
    }

    #[test]
    fn tradingview_falls_back_to_an_exact_listing() {
        let json = serde_json::json!({
            "symbols": [
                {"symbol": "NASDAQ:MSFT", "logoid": "microsoft"},
                {"symbol": "NYSE:MSFT", "logoid": "microsoft-nyse"}
            ]
        });
        assert_eq!(pick_logoid(&json, "MSFT").as_deref(), Some("microsoft"));
    }

    #[test]
    fn tradingview_ignores_other_tickers() {
        let json = serde_json::json!({
            "symbols": [
                {"symbol": "NASDAQ:AAPL", "logoid": "apple"}
            ]
        });
        assert!(pick_logoid(&json, "MSFT").is_none());
    }

    #[test]
    fn svg_upscale_adds_a_viewbox_and_larger_dimensions() {
        let svg = br#"<svg width="18" height="18" xmlns="http://www.w3.org/2000/svg"><path d="M0 0h18v18H0z"/></svg>"#;
        let scaled = upscale_svg(svg, 224).unwrap();
        let text = String::from_utf8(scaled).unwrap();
        assert!(text.contains("viewBox=\"0 0 18 18\""));
        assert!(text.contains("width=\"224\""));
        assert!(text.contains("height=\"224\""));
        assert!(text.contains("M0 0h18v18H0z"));
    }

    #[test]
    fn svg_upscale_keeps_non_svg_bytes() {
        assert!(upscale_svg(b"not an svg", 224).is_none());
    }

    #[test]
    fn logo_bounds_stay_square_in_a_tall_slot() {
        let rect = square_bounds(16.0, 22.0);
        assert_eq!(rect.width(), 16.0);
        assert_eq!(rect.height(), 16.0);
        assert!((rect.x() - 0.0).abs() < 1e-6);
        assert!((rect.y() - 3.0).abs() < 1e-6);
    }

    #[test]
    fn logo_bounds_stay_square_in_a_wide_slot() {
        let rect = square_bounds(30.0, 16.0);
        assert_eq!(rect.width(), 16.0);
        assert_eq!(rect.height(), 16.0);
        assert!((rect.x() - 7.0).abs() < 1e-6);
        assert!((rect.y() - 0.0).abs() < 1e-6);
    }
}
