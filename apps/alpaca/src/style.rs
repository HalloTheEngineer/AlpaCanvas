//! Design tokens for the styled UI.
//!
//! `design.toml` is the single source for spacing, radii, type sizes and
//! control heights. The CSS files reference those values with `{{group.key}}`
//! placeholders, resolved before the CSS is handed to GTK, and Rust builders
//! read the same table through `space`, `radius`, `control` and `type_size`.
//!
//! A placeholder that names no token is an error, so a typo is caught by the
//! tests and by `alpa style --check` instead of silently rendering nothing.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The CSS the desktop shell installs.
pub(crate) const THEME_CSS: &str = include_str!("gui/theme.css");
/// The optional TradingView-like override.
pub(crate) const LOOK_TRADINGVIEW_CSS: &str = include_str!("gui/look_tradingview.css");
/// The token table.
pub(crate) const DESIGN_TOML: &str = include_str!("style/design.toml");

/// A group of tokens, keyed by name.
pub(crate) type Group = BTreeMap<String, f64>;

/// The whole token table.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Style {
    #[serde(default)]
    pub(crate) space: Group,
    #[serde(default)]
    pub(crate) radius: Group,
    #[serde(default)]
    pub(crate) kind: Group,
    #[serde(default)]
    pub(crate) control: Group,
}

impl Style {
    /// The shipped table. Parsing is cheap and the file is included at build
    /// time, so this cannot fail in a release.
    pub(crate) fn shipped() -> &'static Style {
        static SHIPPED: OnceLock<Style> = OnceLock::new();
        SHIPPED.get_or_init(|| match Style::parse(DESIGN_TOML) {
            Ok(style) => style,
            Err(error) => {
                tracing::error!(%error, "design.toml is invalid; using the defaults");
                Style::default()
            }
        })
    }

    /// The table in force. In development the file is re-read on every call,
    /// so saving it and reloading the CSS shows the change without a rebuild.
    pub(crate) fn current() -> Style {
        if let Some((_, _, design)) = dev_paths() {
            if let Ok(raw) = std::fs::read_to_string(design) {
                match Style::parse(&raw) {
                    Ok(style) => return style,
                    Err(error) => tracing::warn!(%error, "ignoring invalid design.toml"),
                }
            }
        }
        Style::shipped().clone()
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        // `type` is a Rust keyword, so the TOML table is renamed on the way in.
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            space: Group,
            #[serde(default)]
            radius: Group,
            #[serde(default, rename = "type")]
            kind: Group,
            #[serde(default)]
            control: Group,
        }
        let file: File = toml::from_str(raw).map_err(|error| error.to_string())?;
        Ok(Self {
            space: file.space,
            radius: file.radius,
            kind: file.kind,
            control: file.control,
        })
    }

    /// One token's value, if the group and name exist.
    pub(crate) fn get(&self, group: &str, key: &str) -> Option<f64> {
        let group = match group {
            "space" => &self.space,
            "radius" => &self.radius,
            "type" => &self.kind,
            "control" => &self.control,
            _ => return None,
        };
        group.get(key).copied()
    }

    /// Every token as `group.key`, for the checker.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (group, name) in [
            ("space", &self.space),
            ("radius", &self.radius),
            ("type", &self.kind),
            ("control", &self.control),
        ] {
            for key in name.keys() {
                out.push(format!("{group}.{key}"));
            }
        }
        out
    }
}

/// Resolve every `{{group.key}}` in `css`.
pub(crate) fn render(css: &str, style: &Style) -> Result<String, String> {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    let mut line = 1;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        line += rest[..start].matches('\n').count();
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(format!("line {line}: unclosed placeholder"));
        };
        let name = after[..end].trim();
        let value = name
            .split_once('.')
            .and_then(|(group, key)| style.get(group, key))
            .ok_or_else(|| format!("line {line}: unknown token {name:?}"))?;
        out.push_str(&format_number(value));
        line += name.matches('\n').count();
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn format_number(value: f64) -> String {
    if (value.fract()).abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Token names the templates reference, for the unused check.
pub(crate) fn referenced(css: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut rest = css;
    let mut line = 1;
    while let Some(start) = rest.find("{{") {
        line += rest[..start].matches('\n').count();
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err(format!("line {line}: unclosed placeholder"));
        };
        out.push(after[..end].trim().to_string());
        rest = &after[end + 2..];
    }
    Ok(out)
}

/// One spacing step from the shipped table.
#[allow(dead_code)]
pub(crate) fn space(step: Space) -> i32 {
    token("space", step.name())
}

/// One radius step from the shipped table.
#[allow(dead_code)]
pub(crate) fn radius(step: Radius) -> i32 {
    token("radius", step.name())
}

/// One control height from the shipped table.
#[allow(dead_code)]
pub(crate) fn control(step: Control) -> i32 {
    token("control", step.name())
}

/// One type size from the shipped table.
#[allow(dead_code)]
pub(crate) fn type_size(step: Type) -> i32 {
    token("type", step.name())
}

fn token(group: &str, key: &str) -> i32 {
    Style::shipped()
        .get(group, key)
        .map(|value| value.round() as i32)
        .unwrap_or_else(|| {
            debug_assert!(false, "missing design token {group}.{key}");
            0
        })
}

/// The spacing scale.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space {
    Hair,
    Xxs,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Xxl,
    Xxxl,
    Huge,
    Giant,
    Max,
}

impl Space {
    const fn name(self) -> &'static str {
        match self {
            Self::Hair => "hair",
            Self::Xxs => "xxs",
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xxl => "xxl",
            Self::Xxxl => "xxxl",
            Self::Huge => "huge",
            Self::Giant => "giant",
            Self::Max => "max",
        }
    }
}

/// The radius scale.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Radius {
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
    Pill,
}

impl Radius {
    const fn name(self) -> &'static str {
        match self {
            Self::Xs => "xs",
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Pill => "pill",
        }
    }
}

/// The control-height scale.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    Tiny,
    Small,
    Base,
    Row,
    Tall,
}

impl Control {
    const fn name(self) -> &'static str {
        match self {
            Self::Tiny => "tiny",
            Self::Small => "small",
            Self::Base => "base",
            Self::Row => "row",
            Self::Tall => "tall",
        }
    }
}

/// The type scale.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Type {
    Micro,
    Tiny,
    Small,
    Base,
    Medium,
    Large,
    Title,
    Heading,
    Display,
    Hero,
}

impl Type {
    const fn name(self) -> &'static str {
        match self {
            Self::Micro => "micro",
            Self::Tiny => "tiny",
            Self::Small => "small",
            Self::Base => "base",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Title => "title",
            Self::Heading => "heading",
            Self::Display => "display",
            Self::Hero => "hero",
        }
    }
}

/// The fonts, CSS and token file as they can be edited on disk during
/// development. `cargo run` sets `CARGO_MANIFEST_DIR`; a plain binary does
/// not, so a release keeps its embedded assets and never reads the build tree.
pub(crate) fn dev_paths() -> Option<(PathBuf, PathBuf, PathBuf)> {
    std::env::var_os("ALPA_DEV_ACTIONS")?;
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let theme = root.join("src/gui/theme.css");
    if !theme.is_file() {
        return None;
    }
    Some((
        theme,
        root.join("src/gui/look_tradingview.css"),
        root.join("src/style/design.toml"),
    ))
}

fn source(embedded: &str, path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| embedded.to_string())
}

/// The markup the shell installs, with tokens resolved.
pub(crate) fn css(look_tradingview: bool) -> Result<String, String> {
    let style = Style::current();
    let (theme_css, look_css) = match dev_paths() {
        Some((theme, look, _)) => (
            source(THEME_CSS, &theme),
            source(LOOK_TRADINGVIEW_CSS, &look),
        ),
        None => (THEME_CSS.to_string(), LOOK_TRADINGVIEW_CSS.to_string()),
    };
    let mut out = render(&theme_css, &style)?;
    if look_tradingview {
        out.push_str(&render(&look_css, &style)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_table_parses_and_covers_every_step() {
        let style = Style::shipped();
        for name in [
            "space.hair",
            "space.max",
            "radius.pill",
            "type.base",
            "control.row",
        ] {
            let (group, key) = name.split_once('.').unwrap();
            assert!(style.get(group, key).is_some(), "{name} is missing");
        }
        assert_eq!(style.get("type", "base"), Some(12.0));
    }

    #[test]
    fn a_placeholder_becomes_its_token() {
        let css = "a { padding: {{space.md}}px; border-radius: {{radius.pill}}px; }";
        assert_eq!(
            render(css, Style::shipped()).unwrap(),
            "a { padding: 6px; border-radius: 999px; }"
        );
    }

    #[test]
    fn an_unknown_token_is_an_error_with_its_line() {
        let error = render("a {\n  padding: {{space.nope}}px;\n}", Style::shipped()).unwrap_err();
        assert!(error.contains("line 2"), "{error}");
        assert!(error.contains("space.nope"), "{error}");
    }

    #[test]
    fn the_shipped_templates_resolve_completely() {
        for css in [THEME_CSS, LOOK_TRADINGVIEW_CSS] {
            let rendered = render(css, Style::shipped()).expect("every placeholder has a token");
            assert!(
                !rendered.contains("{{"),
                "an unresolved placeholder is left"
            );
        }
    }

    #[test]
    fn the_rust_helpers_match_the_table() {
        assert_eq!(space(Space::Md), 6);
        assert_eq!(radius(Radius::Pill), 999);
        assert_eq!(control(Control::Row), 30);
        assert_eq!(type_size(Type::Base), 12);
    }
}
