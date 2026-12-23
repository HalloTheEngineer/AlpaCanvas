//! Bundled trading-panel fonts and the active font preset.
//!
//! GTK CSS has no @font-face, so the fonts are embedded in the binary,
//! extracted to the cache directory, and registered as application fonts with
//! fontconfig before GTK creates its first Pango context.

use super::ui_state::{FontPreset, NumericFont};
use std::{
    cell::Cell,
    ffi::CString,
    fs,
    os::raw::{c_char, c_int, c_void},
    path::{Path, PathBuf},
};

const INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMonoVariable.ttf");
const IBM_PLEX_SANS: &[u8] = include_bytes!("../../assets/fonts/IBMPlexSansVariable.ttf");
const SOURCE_SANS_3: &[u8] = include_bytes!("../../assets/fonts/SourceSans3Variable.ttf");
const GEIST: &[u8] = include_bytes!("../../assets/fonts/GeistVariable.ttf");
const IBM_PLEX_MONO: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf");
const IBM_PLEX_MONO_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-SemiBold.ttf");
const FIRA_CODE: &[u8] = include_bytes!("../../assets/fonts/FiraCodeVariable.ttf");
const SOURCE_CODE_PRO: &[u8] = include_bytes!("../../assets/fonts/SourceCodeProVariable.ttf");
const GEIST_MONO: &[u8] = include_bytes!("../../assets/fonts/GeistMonoVariable.ttf");
const FONTS: &[(&str, &[u8])] = &[
    ("InterVariable.ttf", INTER),
    ("JetBrainsMonoVariable.ttf", JETBRAINS_MONO),
    ("IBMPlexSansVariable.ttf", IBM_PLEX_SANS),
    ("SourceSans3Variable.ttf", SOURCE_SANS_3),
    ("GeistVariable.ttf", GEIST),
    ("IBMPlexMono-Regular.ttf", IBM_PLEX_MONO),
    ("IBMPlexMono-SemiBold.ttf", IBM_PLEX_MONO_SEMIBOLD),
    ("FiraCodeVariable.ttf", FIRA_CODE),
    ("SourceCodeProVariable.ttf", SOURCE_CODE_PRO),
    ("GeistMonoVariable.ttf", GEIST_MONO),
];

thread_local! {
    static ACTIVE: Cell<FontPreset> = const { Cell::new(FontPreset::Inter) };
    static ACTIVE_NUMERIC: Cell<NumericFont> = const { Cell::new(NumericFont::JetBrainsMono) };
    static APPLY_ALL: Cell<bool> = const { Cell::new(false) };
}

#[link(name = "fontconfig")]
extern "C" {
    fn FcConfigGetCurrent() -> *mut c_void;
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
}

/// Extract the embedded fonts and register them with fontconfig.
///
/// Call before creating the GTK application so every Pango font map can see
/// the families. Repeated calls are cheap.
pub(crate) fn register() {
    let config = unsafe { FcConfigGetCurrent() };
    for (name, bytes) in FONTS {
        let Some(path) = cache_path(name) else {
            continue;
        };
        if !write_if_changed(&path, bytes) {
            tracing::warn!(path = %path.display(), "could not extract bundled font");
            continue;
        }
        let Ok(path_c) = CString::new(path.to_string_lossy().as_bytes()) else {
            continue;
        };
        let added = unsafe { FcConfigAppFontAddFile(config, path_c.as_ptr()) };
        if added == 0 {
            tracing::warn!(font = name, "fontconfig rejected bundled font");
        }
    }
}

fn cache_path(name: &str) -> Option<PathBuf> {
    let version = env!("CARGO_PKG_VERSION");
    Some(
        dirs::cache_dir()?
            .join("alpacanvas")
            .join("fonts")
            .join(format!("{version}-{name}")),
    )
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> bool {
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() == bytes.len() as u64 {
            return true;
        }
    }
    let Some(parent) = path.parent() else {
        return false;
    };
    fs::create_dir_all(parent).is_ok() && fs::write(path, bytes).is_ok()
}

pub(crate) fn set(preset: FontPreset) {
    ACTIVE.with(|active| active.set(preset));
}

pub(crate) fn preset() -> FontPreset {
    ACTIVE.with(Cell::get)
}

pub(crate) fn set_numeric(font: NumericFont) {
    ACTIVE_NUMERIC.with(|active| active.set(font));
}

pub(crate) fn numeric() -> NumericFont {
    ACTIVE_NUMERIC.with(Cell::get)
}

pub(crate) fn set_apply_all(enabled: bool) {
    APPLY_ALL.with(|active| active.set(enabled));
}

pub(crate) fn apply_all() -> bool {
    APPLY_ALL.with(Cell::get)
}

/// Family for prices, tables, and chart labels.
pub(crate) fn numeric_family() -> &'static str {
    match numeric() {
        NumericFont::MatchInterface => preset().ui_family().unwrap_or("sans-serif"),
        NumericFont::JetBrainsMono => "JetBrains Mono",
        NumericFont::SystemMono => "DejaVu Sans Mono",
        NumericFont::IbmPlexMono => "IBM Plex Mono",
        NumericFont::FiraCode => "Fira Code",
        NumericFont::SourceCodePro => "Source Code Pro",
        NumericFont::GeistMono => "Geist Mono",
    }
}

/// CSS appended after the theme and look stylesheets.
pub(crate) fn css(preset: FontPreset, numeric: NumericFont, apply_all: bool) -> String {
    let mut css = String::new();
    if apply_all {
        let family = preset.ui_family().unwrap_or("sans-serif");
        let fallbacks = if preset.ui_family().is_some() {
            ", \"Noto Sans\", sans-serif"
        } else {
            ""
        };
        css.push_str(&format!(
            "window, window *, popover, popover *, menu, menu * {{ \
             font-family: \"{family}\"{fallbacks}; }}\n\
             window.app-window, window.auth-window, window.settings-window {{ \
             font-family: \"{family}\"{fallbacks}; }}\n\
             .chart-symbol, .watch-symbol {{ font-family: \"{family}\"{fallbacks}; }}\n"
        ));
    } else if let Some(ui) = preset.ui_family() {
        css.push_str(&format!(
            "window {{ font-family: \"{ui}\", \"Noto Sans\", sans-serif; }}\n\
             .chart-symbol, .watch-symbol {{ font-family: \"{ui}\", \"Noto Sans\", sans-serif; }}\n"
        ));
    }
    let family = match numeric {
        NumericFont::MatchInterface => match preset.ui_family() {
            Some(ui) => format!("\"{ui}\", \"DejaVu Sans Mono\", monospace"),
            None => "sans-serif, \"DejaVu Sans Mono\", monospace".to_string(),
        },
        NumericFont::JetBrainsMono => {
            "\"JetBrains Mono\", \"DejaVu Sans Mono\", monospace".to_string()
        }
        NumericFont::SystemMono => "\"DejaVu Sans Mono\", monospace".to_string(),
        NumericFont::IbmPlexMono => {
            "\"IBM Plex Mono\", \"DejaVu Sans Mono\", monospace".to_string()
        }
        NumericFont::FiraCode => "\"Fira Code\", \"DejaVu Sans Mono\", monospace".to_string(),
        NumericFont::SourceCodePro => {
            "\"Source Code Pro\", \"DejaVu Sans Mono\", monospace".to_string()
        }
        NumericFont::GeistMono => "\"Geist Mono\", \"DejaVu Sans Mono\", monospace".to_string(),
    };
    css.push_str(&format!(
        ".monospace, .stat-value, .asset-search-symbol, .watch-price, .watch-change, .watch-ext,\n\
         .settings-path, .shortcut-key, .benchmark-line, .month-value, .overview-price, .overview-number {{\n\
             font-family: {family};\n\
             font-feature-settings: \"tnum\";\n\
         }}\n"
    ));
    css
}
