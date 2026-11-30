//! CSS installation and theme scaling.

use super::*;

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
}

pub(crate) fn install_css(scale: u16) {
    let css = scaled_theme(include_str!("theme.css"), scale);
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
