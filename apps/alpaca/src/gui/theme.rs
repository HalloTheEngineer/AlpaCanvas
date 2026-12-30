//! CSS installation, active theme, and custom theme files.

use crate::gui::state as ui_state;
use crate::gui::{fonts, AppState};
use alpa_client::ResolveOptions;
use gtk4::glib;
use std::cell::{Cell as StdCell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use super::storage;

use alpa_client::Paths;
use alpa_theme::{Color, Theme, Token};
use gtk4::prelude::*;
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

type ThemeListener = Rc<dyn Fn()>;

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
    static ACTIVE_THEME: RefCell<Theme> = RefCell::new(Theme::dark());
    static THEME_LISTENERS: RefCell<Vec<(gtk4::glib::WeakRef<gtk4::Widget>, ThemeListener)>> =
        const { RefCell::new(Vec::new()) };
    static TEXT_SCALE: StdCell<u16> = const { StdCell::new(100) };
    static UI_SCALE: StdCell<u16> = const { StdCell::new(100) };
    static LOOK: StdCell<ui_state::Look> = const { StdCell::new(ui_state::Look::Classic) };
    static WATCHING: StdCell<bool> = const { StdCell::new(false) };
}

/// Install a theme using every appearance preference in the shared app state.
/// Keeping this as the only high-level entry point prevents a theme preview or
/// font change from accidentally resetting UI scale or the font override.
pub(crate) fn install_for(theme: &Theme, state: &AppState) {
    fonts::set(state.settings.font);
    fonts::set_numeric(state.settings.numeric_font);
    fonts::set_apply_all(state.settings.font_apply_all);
    install(
        theme,
        state.settings.text_scale,
        state.settings.ui_scale,
        state.settings.look,
    );
}

pub(crate) fn install(theme: &Theme, text_scale: u16, ui_scale: u16, look: ui_state::Look) {
    ACTIVE_THEME.with(|slot| *slot.borrow_mut() = theme.clone());
    TEXT_SCALE.with(|slot| slot.set(text_scale));
    UI_SCALE.with(|slot| slot.set(ui_scale));
    LOOK.with(|slot| slot.set(look));
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(theme.is_dark());
    }
    // Tokens are resolved first, then every px is scaled, so design.toml
    // stays in unscaled logical pixels.
    let base = match crate::style::css(matches!(look, ui_state::Look::TradingView)) {
        Ok(css) => css,
        Err(error) => {
            tracing::error!(%error, "style tokens failed to resolve");
            String::new()
        }
    };
    let css = format!(
        "{}{}{}",
        theme.css_defines(),
        scaled_theme_with_ui(&base, text_scale, ui_scale),
        fonts::css(fonts::preset(), fonts::numeric(), fonts::apply_all())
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
    crate::gui::ui_scale::apply(ui_scale);
    refresh_listeners();
    watch_sources();
}

/// Reinstall the active style, used when an asset changes on disk.
pub(crate) fn reload() {
    let look = LOOK.with(|slot| slot.get());
    let text = TEXT_SCALE.with(|slot| slot.get());
    let ui = UI_SCALE.with(|slot| slot.get());
    install(&active(), text, ui, look);
}

/// Reload the CSS and tokens when they are saved, during development.
///
/// Started from the first `install`, so every entry point gets it without the
/// shell having to remember.
pub(crate) fn watch_sources() {
    let Some((theme, look, design)) = crate::style::dev_paths() else {
        return;
    };
    let already = WATCHING.with(|slot| slot.replace(true));
    if already {
        return;
    }
    let stamp = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let mut stamps = [stamp(&theme), stamp(&look), stamp(&design)];
    glib::timeout_add_seconds_local(1, move || {
        let now = [stamp(&theme), stamp(&look), stamp(&design)];
        if now != stamps {
            stamps = now;
            reload();
            tracing::info!("style assets reloaded");
        }
        glib::ControlFlow::Continue
    });
}

/// Refresh a widget-owned value after a theme change without keeping a cached
/// page alive. Listeners are pruned when their widget has been destroyed.
pub(crate) fn on_theme_change(widget: &impl IsA<gtk4::Widget>, listener: impl Fn() + 'static) {
    let weak = widget.as_ref().downgrade();
    THEME_LISTENERS.with(|listeners| {
        listeners.borrow_mut().push((weak, Rc::new(listener)));
    });
}

fn refresh_listeners() {
    THEME_LISTENERS.with(|listeners| {
        listeners.borrow_mut().retain(|(widget, listener)| {
            if widget.upgrade().is_some() {
                listener();
                true
            } else {
                false
            }
        });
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

pub(crate) fn rating_colors() -> [Color; 5] {
    active().rating_colors()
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
        window.queue_resize();
        window.queue_draw();
    }
}

pub(crate) fn text_factor() -> f64 {
    TEXT_SCALE.with(|slot| crate::gui::ui_scale::factor(slot.get()))
}

pub(crate) fn ui_factor() -> f64 {
    UI_SCALE.with(|slot| crate::gui::ui_scale::factor(slot.get()))
}

pub(crate) fn scaled_px(value: i32) -> i32 {
    if value < 0 {
        -1
    } else {
        (f64::from(value) * ui_factor()).round() as i32
    }
}

#[cfg(test)]
pub(crate) fn scaled_theme(css: &str, scale: u16) -> String {
    scaled_theme_with_ui(css, scale, 100)
}

/// Scale CSS dimensions once for UI scale and scale only font declarations a
/// second time for the independent Text size preference. Unitless numbers,
/// colours, and percentages other than the root font size are left untouched.
pub(crate) fn scaled_theme_with_ui(css: &str, text_scale: u16, ui_scale: u16) -> String {
    let text = f64::from(text_scale.clamp(50, 250)) / 100.0;
    let ui = f64::from(ui_scale.clamp(50, 250)) / 100.0;
    let inherited = text * ui * 100.0;
    let mut output = if inherited.fract() == 0.0 {
        format!("window {{ font-size: {inherited:.0}%; }}\n")
    } else {
        format!("window {{ font-size: {inherited:.2}%; }}\n")
    };
    for part in css.split_inclusive(';') {
        let factor = if part.contains("font-size:") {
            text * ui
        } else {
            ui
        };
        output.push_str(&scale_px_values(part, factor));
    }
    output
}

fn scale_px_values(input: &str, factor: f64) -> String {
    let bytes = input.as_bytes();
    let mut output = String::with_capacity(input.len() + 16);
    let mut copied_through = 0;
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if matches!(bytes[index], b'-' | b'+') {
            index += 1;
        }
        let digits_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'.' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
        let valid_number = index > digits_start
            && input[digits_start..index]
                .bytes()
                .any(|byte| byte.is_ascii_digit());
        if valid_number && input[index..].starts_with("px") {
            let previous_is_identifier =
                start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
            if !previous_is_identifier {
                if let Ok(value) = input[start..index].parse::<f64>() {
                    output.push_str(&input[copied_through..start]);
                    output.push_str(&format!("{:.2}px", value * factor));
                    index += 2;
                    copied_through = index;
                    continue;
                }
            }
        }
        index = start.saturating_add(1);
    }
    output.push_str(&input[copied_through..]);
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
) -> storage::Result<()> {
    let theme = load(options, id);
    let body = theme
        .to_toml()
        .map_err(|error| storage::Error::encode("theme", error))?;
    fs::write(path, body).map_err(|error| storage::Error::write(path, error))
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
