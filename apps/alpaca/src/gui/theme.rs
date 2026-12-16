//! CSS installation, active theme, and custom theme files.

use super::*;
use alpa_client::Paths;
use alpa_theme::{Theme, Token};
use std::fs;

pub(crate) fn app_icon_name() -> &'static str {
    if let Some(display) = gtk4::gdk::Display::default() {
        let theme = gtk4::IconTheme::for_display(&display);
        if theme.has_icon("markets.alphacanvas.AlpaCanvas") {
            return "markets.alphacanvas.AlpaCanvas";
        }
    }
    "view-statistics-symbolic"
}

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
    static ACTIVE_THEME: RefCell<Theme> = RefCell::new(Theme::dark());
}

pub(crate) fn install(theme: &Theme, scale: u16, look: ui_state::Look) {
    ACTIVE_THEME.with(|slot| *slot.borrow_mut() = theme.clone());
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(theme.is_dark());
    }
    let look_css = match look {
        ui_state::Look::Classic => String::new(),
        ui_state::Look::TradingView => scaled_theme(include_str!("look_tradingview.css"), scale),
    };
    let css = format!(
        "{}{}{}{}",
        theme.css_defines(),
        scaled_theme(include_str!("theme.css"), scale),
        look_css,
        fonts::css(fonts::preset(), fonts::numeric())
    );
    THEME_PROVIDER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let provider = gtk4::CssProvider::new();
            if let Some(display) = gtk4::gdk::Display::default() {
                gtk4::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
            *slot = Some(provider);
        }
        if let Some(provider) = slot.as_ref() {
            provider.load_from_data(&css);
        }
    });
}

pub(crate) fn active() -> Theme {
    ACTIVE_THEME.with(|slot| slot.borrow().clone())
}

pub(crate) fn hex(token: Token) -> String {
    active().get(token).hex()
}

pub(crate) fn rgb(token: Token) -> (f64, f64, f64) {
    active().get(token).rgb()
}

/// Straight (non-premultiplied) RGBA components in 0.0..=1.0.
pub(crate) fn rgba(token: Token) -> (f64, f64, f64, f64) {
    active().get(token).rgba()
}

pub(crate) fn up_hex() -> String {
    hex(Token::Up)
}
pub(crate) fn down_hex() -> String {
    hex(Token::Down)
}
pub(crate) fn muted_hex() -> String {
    hex(Token::Muted)
}
pub(crate) fn warning_hex() -> String {
    hex(Token::Warning)
}
pub(crate) fn order_filled_hex() -> String {
    hex(Token::OrderFilled)
}

pub(crate) fn series_hex(index: usize) -> String {
    const SERIES: [Token; 8] = [
        Token::Series1,
        Token::Series2,
        Token::Series3,
        Token::Series4,
        Token::Series5,
        Token::Series6,
        Token::Series7,
        Token::Series8,
    ];
    hex(SERIES[index % SERIES.len()])
}

pub(crate) fn queue_redraw() {
    for window in gtk4::Window::list_toplevels() {
        window.queue_draw();
    }
}

pub(crate) fn scaled_theme(css: &str, scale: u16) -> String {
    let factor = f64::from(scale.clamp(50, 250)) / 100.0;
    let mut output = format!("window {{ font-size: {scale}%; }}\n");
    for part in css.split_inclusive(';') {
        if let Some(position) = part.find("font-size:") {
            let (prefix, suffix) = part.split_at(position + "font-size:".len());
            let whitespace = suffix.len() - suffix.trim_start().len();
            let value = suffix.trim_start();
            if let Some(px) = value.find("px") {
                if let Ok(size) = value[..px].trim().parse::<f64>() {
                    output.push_str(prefix);
                    output.push_str(&suffix[..whitespace]);
                    output.push_str(&format!("{:.2}px", size * factor));
                    output.push_str(&value[px + 2..]);
                    continue;
                }
            }
        }
        output.push_str(part);
    }
    output
}

pub(crate) fn themes_dir(options: &ResolveOptions) -> PathBuf {
    Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
        .root()
        .join("themes")
}

pub(crate) fn catalog(options: &ResolveOptions) -> Vec<(String, String)> {
    let mut output = vec![
        ("dark".to_string(), "Dark".to_string()),
        ("light".to_string(), "Light".to_string()),
        ("high-contrast".to_string(), "High contrast".to_string()),
    ];
    for preset in alpa_theme::presets::PRESETS {
        output.push((preset.id.to_string(), preset.name.to_string()));
    }
    output.extend(custom_themes(options));
    output
}

pub(crate) fn custom_themes(options: &ResolveOptions) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(themes_dir(options)) else {
        return Vec::new();
    };
    let mut output = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("toml") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(theme) = Theme::from_toml(&raw) else {
            tracing::warn!(path = %path.display(), "ignoring invalid theme file");
            continue;
        };
        output.push((format!("custom:{stem}"), theme.name));
    }
    output.sort_by_key(|entry| entry.1.to_lowercase());
    output
}

pub(crate) fn load(options: &ResolveOptions, id: &str) -> Theme {
    if let Some(theme) = alpa_theme::builtin(id) {
        return theme;
    }
    if let Some(slug) = id.strip_prefix("custom:") {
        let path = themes_dir(options).join(format!("{slug}.toml"));
        if let Ok(raw) = fs::read_to_string(&path) {
            match Theme::from_toml(&raw) {
                Ok(theme) => return theme,
                Err(error) => {
                    tracing::warn!(%error, path = %path.display(), "invalid selected theme")
                }
            }
        }
    }
    Theme::dark()
}

pub(crate) fn save_custom(
    options: &ResolveOptions,
    name: &str,
    theme: &Theme,
) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Theme name cannot be empty".to_string());
    }
    let slug = slugify(name);
    if slug.is_empty() {
        return Err("Theme name needs at least one letter or number".to_string());
    }
    let mut theme = theme.clone();
    theme.name = name.to_string();
    let body = theme.to_toml()?;
    let dir = themes_dir(options);
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    fs::write(dir.join(format!("{slug}.toml")), body).map_err(|error| error.to_string())?;
    Ok(format!("custom:{slug}"))
}

pub(crate) fn import_file(
    options: &ResolveOptions,
    path: &std::path::Path,
) -> Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let theme = Theme::from_toml(&raw)?;
    save_custom(options, &theme.name, &theme)
}

pub(crate) fn export_file(
    options: &ResolveOptions,
    id: &str,
    path: &std::path::Path,
) -> Result<(), String> {
    let theme = load(options, id);
    fs::write(path, theme.to_toml()?).map_err(|error| error.to_string())
}

fn slugify(name: &str) -> String {
    let mut output = String::new();
    let mut dash = false;
    for character in name.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            output.push(character);
            dash = false;
        } else if !dash && !output.is_empty() {
            output.push('-');
            dash = true;
        }
    }
    while output.ends_with('-') {
        output.pop();
    }
    output.truncate(60);
    output
}
