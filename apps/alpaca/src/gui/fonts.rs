//! Bundled trading-panel fonts and the active font preset.
//!
//! GTK CSS has no @font-face, so the fonts are embedded in the binary,
//! extracted to the cache directory, and registered as application fonts with
//! fontconfig before GTK creates its first Pango context.

use super::ui_state::FontPreset;
use std::{
    cell::Cell,
    ffi::CString,
    fs,
    os::raw::{c_char, c_int, c_void},
    path::{Path, PathBuf},
};

const INTER: &[u8] = include_bytes!("../../assets/fonts/InterVariable.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMonoVariable.ttf");
const FONTS: &[(&str, &[u8])] = &[
    ("InterVariable.ttf", INTER),
    ("JetBrainsMonoVariable.ttf", JETBRAINS_MONO),
];

thread_local! {
    static ACTIVE: Cell<FontPreset> = const { Cell::new(FontPreset::Inter) };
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

/// Family for prices, tables, and chart labels.
pub(crate) fn numeric_family() -> &'static str {
    preset().numeric_family()
}

/// CSS appended after the theme and look stylesheets.
pub(crate) fn css(preset: FontPreset) -> String {
    let Some(ui) = preset.ui_family() else {
        return String::new();
    };
    let numeric = preset.numeric_family();
    format!(
        "window {{ font-family: \"{ui}\", \"Noto Sans\", sans-serif; }}\n\
         .chart-symbol, .watch-symbol {{ font-family: \"{ui}\", \"Noto Sans\", sans-serif; }}\n\
         .monospace, .stat-value, .search-result, .watch-price, .watch-change, .watch-ext,\n\
         .settings-path, .shortcut-key, .benchmark-line, .month-value, .overview-price {{\n\
             font-family: \"{numeric}\", \"DejaVu Sans Mono\", monospace;\n\
         }}\n"
    )
}
