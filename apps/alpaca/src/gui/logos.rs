//! Elbstream ticker logos with a local disk cache.

use gtk4::prelude::*;
use gtk4::{gdk, glib, Image, Label, Stack};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, OnceLock},
    time::Duration,
};

const BASE: &str = "https://api.elbstream.com/logos/symbol";
const TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);

struct LogoResult {
    symbol: String,
    bytes: Option<Vec<u8>>,
}

static INIT: OnceLock<()> = OnceLock::new();
static RESULTS: OnceLock<async_channel::Sender<LogoResult>> = OnceLock::new();
static JOBS: OnceLock<mpsc::Sender<String>> = OnceLock::new();

type LogoCallback = Box<dyn FnOnce(Option<gdk::Texture>)>;

thread_local! {
    static TEXTURES: RefCell<HashMap<String, gdk::Texture>> = RefCell::new(HashMap::new());
    static WAITING: RefCell<HashMap<String, Vec<LogoCallback>>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    static MISSING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

fn init() {
    INIT.get_or_init(|| {
        let (tx, rx) = async_channel::unbounded();
        let _ = RESULTS.set(tx);
        glib::spawn_future_local(async move {
            while let Ok(result) = rx.recv().await {
                let texture = result.bytes.as_deref().and_then(decode);
                if let Some(texture) = &texture {
                    TEXTURES.with(|cache| {
                        cache
                            .borrow_mut()
                            .insert(result.symbol.clone(), texture.clone());
                    });
                }
                PENDING.with(|pending| {
                    pending.borrow_mut().remove(&result.symbol);
                });
                if texture.is_none() {
                    MISSING.with(|missing| {
                        missing.borrow_mut().insert(result.symbol.clone());
                    });
                } else {
                    MISSING.with(|missing| {
                        missing.borrow_mut().remove(&result.symbol);
                    });
                }
                let callbacks = WAITING.with(|waiting| {
                    waiting
                        .borrow_mut()
                        .remove(&result.symbol)
                        .unwrap_or_default()
                });
                for callback in callbacks {
                    callback(texture.clone());
                }
            }
        });
        let _ = JOBS.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<String>();
            std::thread::Builder::new()
                .name("alpa-logos".into())
                .spawn(move || worker(rx))
                .ok();
            tx
        });
    });
}

pub fn widget(symbol: &str, size: i32) -> Stack {
    init();
    let stack = Stack::new();
    stack.set_size_request(size, size);
    stack.add_css_class("ticker-logo");
    // Crypto pairs such as BTC/USD use the base asset for the logo lookup so
    // the slash never reaches the image endpoint.
    let logo_symbol = symbol.split('/').next().unwrap_or(symbol);
    let fallback = Label::new(Some(&logo_symbol.chars().next().unwrap_or('?').to_string()));
    fallback.add_css_class("ticker-logo-fallback");
    fallback.set_size_request(size, size);
    fallback.set_xalign(0.5);
    let image = Image::new();
    image.set_pixel_size(size);
    stack.add_named(&fallback, Some("fallback"));
    stack.add_named(&image, Some("logo"));
    stack.set_visible_child_name("fallback");
    attach(logo_symbol, &stack, &image);
    stack
}

fn attach(symbol: &str, stack: &Stack, image: &Image) {
    if let Some(texture) = TEXTURES.with(|cache| cache.borrow().get(symbol).cloned()) {
        apply(stack, image, &texture);
        return;
    }
    if MISSING.with(|missing| missing.borrow().contains(symbol)) {
        return;
    }
    if let Some(path) = cache_path(symbol) {
        if let Ok(texture) = gdk::Texture::from_filename(&path) {
            TEXTURES.with(|cache| {
                cache
                    .borrow_mut()
                    .insert(symbol.to_string(), texture.clone());
            });
            apply(stack, image, &texture);
            if !fresh(&path) {
                enqueue(symbol, stack, image);
            }
            return;
        }
    }
    enqueue(symbol, stack, image);
}

fn enqueue(symbol: &str, stack: &Stack, image: &Image) {
    let symbol = symbol.to_string();
    let stack = stack.clone();
    let image = image.clone();
    WAITING.with(|waiting| {
        waiting
            .borrow_mut()
            .entry(symbol.clone())
            .or_default()
            .push(Box::new(move |texture| {
                if let Some(texture) = texture {
                    apply(&stack, &image, &texture);
                }
            }));
    });
    let should_send = PENDING.with(|pending| pending.borrow_mut().insert(symbol.clone()));
    if should_send {
        if let Some(jobs) = JOBS.get() {
            let _ = jobs.send(symbol);
        }
    }
}

fn apply(stack: &Stack, image: &Image, texture: &gdk::Texture) {
    image.set_paintable(Some(texture));
    stack.set_visible_child_name("logo");
}

fn decode(bytes: &[u8]) -> Option<gdk::Texture> {
    let bytes = glib::Bytes::from(bytes);
    gdk::Texture::from_bytes(&bytes).ok()
}

fn worker(rx: mpsc::Receiver<String>) {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("AlpaCanvas/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok();
    for symbol in rx {
        let bytes = load_or_fetch(client.as_ref(), &symbol);
        if let Some(results) = RESULTS.get() {
            let _ = results.send_blocking(LogoResult { symbol, bytes });
        }
    }
}

fn load_or_fetch(client: Option<&reqwest::blocking::Client>, symbol: &str) -> Option<Vec<u8>> {
    let cached = cache_path(symbol);
    if let Some(path) = &cached {
        if fresh(path) {
            if let Ok(bytes) = fs::read(path) {
                return Some(bytes);
            }
        }
    }
    let missing = missing_path(symbol);
    if let Some(path) = &missing {
        if fresh_for(path, Duration::from_secs(24 * 60 * 60)) {
            return None;
        }
    }
    let client = client?;
    let url = format!("{BASE}/{symbol}?format=png&size=64");
    let Some(response) = client.get(url).send().ok() else {
        return cached.and_then(|path| fs::read(path).ok());
    };
    if !response.status().is_success() {
        if let Some(path) = &missing {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(path, b"missing");
        }
        return cached.and_then(|path| fs::read(path).ok());
    }
    let bytes = response.bytes().ok()?.to_vec();
    if let Some(path) = &cached {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, &bytes);
    }
    if let Some(path) = &missing {
        let _ = fs::remove_file(path);
    }
    Some(bytes)
}

fn missing_path(symbol: &str) -> Option<PathBuf> {
    Some(cache_path(symbol)?.with_extension("missing"))
}

fn cache_path(symbol: &str) -> Option<PathBuf> {
    if symbol.is_empty()
        || !symbol
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'))
    {
        return None;
    }
    let root = dirs::cache_dir()?.join("alpacanvas").join("logos");
    Some(root.join(format!("{symbol}.png")))
}

fn fresh(path: &Path) -> bool {
    fresh_for(path, TTL)
}

fn fresh_for(path: &Path, ttl: Duration) -> bool {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age < ttl)
}
