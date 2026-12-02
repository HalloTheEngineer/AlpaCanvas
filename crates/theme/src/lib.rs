//! Pure theme tokens, presets, validation, and CSS generation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod presets;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Token {
    Bg,
    Panel,
    Panel2,
    PanelPressed,
    SurfaceHover,
    RowSelected,
    Border,
    BorderStrong,
    BorderHover,
    Text,
    Muted,
    Accent,
    AccentBright,
    OnAccent,
    Up,
    Down,
    Warning,
    Danger,
    DangerBg,
    DangerStrong,
    DangerText,
    ChartGrid,
    Crosshair,
    Benchmark,
    SessionPre,
    SessionPost,
    DrawingHorizontal,
    DrawingTrend,
    DrawingRectangle,
    DrawingFibonacci,
    DrawingSelected,
    OrderFilled,
    OrderCanceled,
    Series1,
    Series2,
    Series3,
    Series4,
    Series5,
    Series6,
    Series7,
    Series8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenGroup {
    Surfaces,
    Text,
    Market,
    Chart,
    Drawings,
    Series,
}

impl TokenGroup {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Surfaces => "Surfaces & borders",
            Self::Text => "Text & accents",
            Self::Market => "Market & UI",
            Self::Chart => "Chart",
            Self::Drawings => "Drawings",
            Self::Series => "Series",
        }
    }
}

impl Token {
    pub const ALL: [Self; 41] = [
        Self::Bg,
        Self::Panel,
        Self::Panel2,
        Self::PanelPressed,
        Self::SurfaceHover,
        Self::RowSelected,
        Self::Border,
        Self::BorderStrong,
        Self::BorderHover,
        Self::Text,
        Self::Muted,
        Self::Accent,
        Self::AccentBright,
        Self::OnAccent,
        Self::Up,
        Self::Down,
        Self::Warning,
        Self::Danger,
        Self::DangerBg,
        Self::DangerStrong,
        Self::DangerText,
        Self::ChartGrid,
        Self::Crosshair,
        Self::Benchmark,
        Self::SessionPre,
        Self::SessionPost,
        Self::DrawingHorizontal,
        Self::DrawingTrend,
        Self::DrawingRectangle,
        Self::DrawingFibonacci,
        Self::DrawingSelected,
        Self::OrderFilled,
        Self::OrderCanceled,
        Self::Series1,
        Self::Series2,
        Self::Series3,
        Self::Series4,
        Self::Series5,
        Self::Series6,
        Self::Series7,
        Self::Series8,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Bg => "bg",
            Self::Panel => "panel",
            Self::Panel2 => "panel2",
            Self::PanelPressed => "panel_pressed",
            Self::SurfaceHover => "surface_hover",
            Self::RowSelected => "row_selected",
            Self::Border => "border",
            Self::BorderStrong => "border_strong",
            Self::BorderHover => "border_hover",
            Self::Text => "text",
            Self::Muted => "muted",
            Self::Accent => "accent",
            Self::AccentBright => "accent_bright",
            Self::OnAccent => "on_accent",
            Self::Up => "up",
            Self::Down => "down",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::DangerBg => "danger_bg",
            Self::DangerStrong => "danger_strong",
            Self::DangerText => "danger_text",
            Self::ChartGrid => "chart_grid",
            Self::Crosshair => "crosshair",
            Self::Benchmark => "benchmark",
            Self::SessionPre => "session_pre",
            Self::SessionPost => "session_post",
            Self::DrawingHorizontal => "drawing_horizontal",
            Self::DrawingTrend => "drawing_trend",
            Self::DrawingRectangle => "drawing_rectangle",
            Self::DrawingFibonacci => "drawing_fibonacci",
            Self::DrawingSelected => "drawing_selected",
            Self::OrderFilled => "order_filled",
            Self::OrderCanceled => "order_canceled",
            Self::Series1 => "series_1",
            Self::Series2 => "series_2",
            Self::Series3 => "series_3",
            Self::Series4 => "series_4",
            Self::Series5 => "series_5",
            Self::Series6 => "series_6",
            Self::Series7 => "series_7",
            Self::Series8 => "series_8",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|token| token.id() == id)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Bg => "Background",
            Self::Panel => "Panel",
            Self::Panel2 => "Panel alternate",
            Self::PanelPressed => "Pressed panel",
            Self::SurfaceHover => "Hover surface",
            Self::RowSelected => "Selected row",
            Self::Border => "Border",
            Self::BorderStrong => "Strong border",
            Self::BorderHover => "Hover border",
            Self::Text => "Text",
            Self::Muted => "Muted text",
            Self::Accent => "Accent",
            Self::AccentBright => "Bright accent",
            Self::OnAccent => "Text on accent",
            Self::Up => "Up / positive",
            Self::Down => "Down / negative",
            Self::Warning => "Warning",
            Self::Danger => "Danger",
            Self::DangerBg => "Danger background",
            Self::DangerStrong => "Danger strong",
            Self::DangerText => "Danger text",
            Self::ChartGrid => "Chart grid",
            Self::Crosshair => "Crosshair",
            Self::Benchmark => "Benchmark line",
            Self::SessionPre => "Pre-market session",
            Self::SessionPost => "After-hours session",
            Self::DrawingHorizontal => "Horizontal drawing",
            Self::DrawingTrend => "Trend drawing",
            Self::DrawingRectangle => "Rectangle drawing",
            Self::DrawingFibonacci => "Fibonacci drawing",
            Self::DrawingSelected => "Selected drawing",
            Self::OrderFilled => "Filled order",
            Self::OrderCanceled => "Canceled order",
            Self::Series1 => "Series 1",
            Self::Series2 => "Series 2",
            Self::Series3 => "Series 3",
            Self::Series4 => "Series 4",
            Self::Series5 => "Series 5",
            Self::Series6 => "Series 6",
            Self::Series7 => "Series 7",
            Self::Series8 => "Series 8",
        }
    }

    pub const fn group(self) -> TokenGroup {
        match self {
            Self::Bg
            | Self::Panel
            | Self::Panel2
            | Self::PanelPressed
            | Self::SurfaceHover
            | Self::RowSelected
            | Self::Border
            | Self::BorderStrong
            | Self::BorderHover => TokenGroup::Surfaces,
            Self::Text | Self::Muted | Self::Accent | Self::AccentBright | Self::OnAccent => {
                TokenGroup::Text
            }
            Self::Up
            | Self::Down
            | Self::Warning
            | Self::Danger
            | Self::DangerBg
            | Self::DangerStrong
            | Self::DangerText
            | Self::OrderFilled
            | Self::OrderCanceled => TokenGroup::Market,
            Self::ChartGrid
            | Self::Crosshair
            | Self::Benchmark
            | Self::SessionPre
            | Self::SessionPost => TokenGroup::Chart,
            Self::DrawingHorizontal
            | Self::DrawingTrend
            | Self::DrawingRectangle
            | Self::DrawingFibonacci
            | Self::DrawingSelected => TokenGroup::Drawings,
            Self::Series1
            | Self::Series2
            | Self::Series3
            | Self::Series4
            | Self::Series5
            | Self::Series6
            | Self::Series7
            | Self::Series8 => TokenGroup::Series,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let raw = raw.trim();
        let hex = raw
            .strip_prefix('#')
            .ok_or_else(|| format!("color {raw:?} must start with #"))?;
        let (r, g, b) = match hex.len() {
            3 => {
                let mut chars = hex.chars();
                let parse = |c: Option<char>| {
                    let c = c?;
                    u8::from_str_radix(&format!("{c}{c}"), 16).ok()
                };
                (
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                    parse(chars.next()).ok_or_else(|| format!("invalid color {raw:?}"))?,
                )
            }
            6 => (
                u8::from_str_radix(&hex[0..2], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[2..4], 16).map_err(|_| format!("invalid color {raw:?}"))?,
                u8::from_str_radix(&hex[4..6], 16).map_err(|_| format!("invalid color {raw:?}"))?,
            ),
            _ => return Err(format!("color {raw:?} must be #rgb or #rrggbb")),
        };
        Ok(Self { r, g, b })
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn rgb(self) -> (f64, f64, f64) {
        (
            f64::from(self.r) / 255.0,
            f64::from(self.g) / 255.0,
            f64::from(self.b) / 255.0,
        )
    }

    pub fn luminance(self) -> f64 {
        let channel = |value: u8| {
            let value = f64::from(value) / 255.0;
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub name: String,
    pub author: Option<String>,
    colors: BTreeMap<Token, Color>,
}

#[derive(Debug, Deserialize)]
struct ThemeFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct ThemeFileOut<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<&'a str>,
    colors: BTreeMap<String, String>,
}

impl Theme {
    pub fn dark() -> Self {
        Self::from_overrides("Dark", None, &[])
    }

    pub fn light() -> Self {
        Self::from_overrides(
            "Light",
            None,
            &[
                (Token::Bg, "#f7f9fc"),
                (Token::Panel, "#ffffff"),
                (Token::Panel2, "#eef2f7"),
                (Token::PanelPressed, "#e3e9f1"),
                (Token::SurfaceHover, "#e8eef6"),
                (Token::RowSelected, "#d7ecf8"),
                (Token::Border, "#d5dde7"),
                (Token::BorderStrong, "#b8c4d4"),
                (Token::BorderHover, "#9fb0c4"),
                (Token::Text, "#18202b"),
                (Token::Muted, "#5c6b7e"),
                (Token::Accent, "#0f8f84"),
                (Token::AccentBright, "#14b8a6"),
                (Token::OnAccent, "#ffffff"),
                (Token::Up, "#138a5b"),
                (Token::Down, "#c62f3f"),
                (Token::Warning, "#a15c00"),
                (Token::Danger, "#c62f3f"),
                (Token::DangerBg, "#fde8e8"),
                (Token::DangerStrong, "#c62f3f"),
                (Token::DangerText, "#6b0000"),
                (Token::ChartGrid, "#dfe6ee"),
                (Token::Crosshair, "#374151"),
                (Token::Benchmark, "#4763a8"),
                (Token::SessionPre, "#3b82f6"),
                (Token::SessionPost, "#d97706"),
                (Token::DrawingHorizontal, "#b45309"),
                (Token::DrawingTrend, "#2563eb"),
                (Token::DrawingRectangle, "#7c3aed"),
                (Token::DrawingFibonacci, "#0f766e"),
                (Token::DrawingSelected, "#111827"),
                (Token::OrderFilled, "#138a5b"),
                (Token::OrderCanceled, "#c62f3f"),
                (Token::Series1, "#0f8f84"),
                (Token::Series2, "#2563eb"),
                (Token::Series3, "#b45309"),
                (Token::Series4, "#be185d"),
                (Token::Series5, "#7c3aed"),
                (Token::Series6, "#138a5b"),
                (Token::Series7, "#dc2626"),
                (Token::Series8, "#0284c7"),
            ],
        )
    }

    pub fn high_contrast() -> Self {
        Self::from_overrides(
            "High contrast",
            None,
            &[
                (Token::Bg, "#000000"),
                (Token::Panel, "#0b0b0b"),
                (Token::Panel2, "#151515"),
                (Token::PanelPressed, "#222222"),
                (Token::SurfaceHover, "#1a1a1a"),
                (Token::RowSelected, "#003a3a"),
                (Token::Border, "#666666"),
                (Token::BorderStrong, "#999999"),
                (Token::BorderHover, "#bbbbbb"),
                (Token::Text, "#ffffff"),
                (Token::Muted, "#d0d0d0"),
                (Token::Accent, "#00e5ff"),
                (Token::AccentBright, "#66f6ff"),
                (Token::OnAccent, "#000000"),
                (Token::Up, "#00ff88"),
                (Token::Down, "#ff4d4d"),
                (Token::Warning, "#ffd400"),
                (Token::Danger, "#ff4d4d"),
                (Token::DangerBg, "#330000"),
                (Token::DangerStrong, "#ff8080"),
                (Token::DangerText, "#ffffff"),
                (Token::ChartGrid, "#333333"),
                (Token::Crosshair, "#ffff00"),
                (Token::Benchmark, "#7fb2ff"),
                (Token::SessionPre, "#4da6ff"),
                (Token::SessionPost, "#ffb000"),
                (Token::DrawingHorizontal, "#ffd400"),
                (Token::DrawingTrend, "#4da6ff"),
                (Token::DrawingRectangle, "#d18aff"),
                (Token::DrawingFibonacci, "#00ffcc"),
                (Token::DrawingSelected, "#ffffff"),
                (Token::OrderFilled, "#00ff88"),
                (Token::OrderCanceled, "#ff4d4d"),
                (Token::Series1, "#00e5ff"),
                (Token::Series2, "#00ff88"),
                (Token::Series3, "#ffd400"),
                (Token::Series4, "#ff70e0"),
                (Token::Series5, "#b38cff"),
                (Token::Series6, "#ff4d4d"),
                (Token::Series7, "#ff9f40"),
                (Token::Series8, "#7fb2ff"),
            ],
        )
    }

    pub fn from_overrides(
        name: impl Into<String>,
        author: Option<String>,
        overrides: &[(Token, &str)],
    ) -> Self {
        let mut theme = Self::base_dark(name.into(), author);
        for (token, raw) in overrides {
            if let Ok(color) = Color::parse(raw) {
                theme.colors.insert(*token, color);
            }
        }
        theme
    }

    fn base_dark(name: String, author: Option<String>) -> Self {
        let mut colors = BTreeMap::new();
        for (token, raw) in DARK_TOKENS {
            if let Ok(color) = Color::parse(raw) {
                colors.insert(*token, color);
            }
        }
        Self {
            name,
            author,
            colors,
        }
    }

    pub fn from_toml(raw: &str) -> Result<Self, String> {
        let file: ThemeFile = toml::from_str(raw).map_err(|error| error.to_string())?;
        let mut theme = Self::base_dark(
            file.name.unwrap_or_else(|| "Custom theme".to_string()),
            file.author,
        );
        for (key, value) in file.colors {
            let token =
                Token::from_id(&key).ok_or_else(|| format!("unknown theme token {key:?}"))?;
            let color = Color::parse(&value)?;
            theme.colors.insert(token, color);
        }
        Ok(theme)
    }

    pub fn to_toml(&self) -> Result<String, String> {
        let colors = Token::ALL
            .iter()
            .map(|token| (token.id().to_string(), self.get(*token).hex()))
            .collect();
        toml::to_string_pretty(&ThemeFileOut {
            name: &self.name,
            author: self.author.as_deref(),
            colors,
        })
        .map_err(|error| error.to_string())
    }

    pub fn get(&self, token: Token) -> Color {
        self.colors
            .get(&token)
            .copied()
            .unwrap_or(Color { r: 0, g: 0, b: 0 })
    }

    pub fn set(&mut self, token: Token, color: Color) {
        self.colors.insert(token, color);
    }

    pub fn css_defines(&self) -> String {
        let mut output = String::new();
        for token in Token::ALL {
            output.push_str(&format!(
                "@define-color {} {};\n",
                token.id(),
                self.get(token).hex()
            ));
        }
        output
    }

    pub fn contrast_text(&self) -> f64 {
        self.get(Token::Text).contrast(self.get(Token::Bg))
    }

    /// Whether the canvas background is dark enough to keep dark window
    /// chrome. Light palettes flip GTK's preferred appearance so dialogs,
    /// menus, and scrollbars match the chart.
    pub fn is_dark(&self) -> bool {
        self.get(Token::Bg).luminance() < 0.5
    }

    pub fn duplicate(&self, name: impl Into<String>) -> Self {
        let mut theme = self.clone();
        theme.name = name.into();
        theme.author = None;
        theme
    }
}

pub fn builtin(id: &str) -> Option<Theme> {
    match id {
        "dark" => Some(Theme::dark()),
        "light" => Some(Theme::light()),
        "high-contrast" => Some(Theme::high_contrast()),
        _ => presets::preset(id),
    }
}

pub fn builtin_ids() -> &'static [&'static str] {
    &["dark", "light", "high-contrast"]
}

const DARK_TOKENS: &[(Token, &str)] = &[
    (Token::Bg, "#0b0e14"),
    (Token::Panel, "#11151c"),
    (Token::Panel2, "#151a24"),
    (Token::PanelPressed, "#17202c"),
    (Token::SurfaceHover, "#1a2130"),
    (Token::RowSelected, "#123a35"),
    (Token::Border, "#1e2430"),
    (Token::BorderStrong, "#303a4c"),
    (Token::BorderHover, "#3a4354"),
    (Token::Text, "#e6eaf0"),
    (Token::Muted, "#8a94a6"),
    (Token::Accent, "#2dd4bf"),
    (Token::AccentBright, "#5eead4"),
    (Token::OnAccent, "#06110f"),
    (Token::Up, "#34d399"),
    (Token::Down, "#f87171"),
    (Token::Warning, "#f5b544"),
    (Token::Danger, "#d94a4a"),
    (Token::DangerBg, "#7f1d1d"),
    (Token::DangerStrong, "#991b1b"),
    (Token::DangerText, "#fee2e2"),
    (Token::ChartGrid, "#1e2430"),
    (Token::Crosshair, "#c7d2fe"),
    (Token::Benchmark, "#8fa6d9"),
    (Token::SessionPre, "#4d8ce6"),
    (Token::SessionPost, "#f2a633"),
    (Token::DrawingHorizontal, "#fabf4d"),
    (Token::DrawingTrend, "#8cbfff"),
    (Token::DrawingRectangle, "#bf99ff"),
    (Token::DrawingFibonacci, "#66d9bf"),
    (Token::DrawingSelected, "#ffffff"),
    (Token::OrderFilled, "#26a69a"),
    (Token::OrderCanceled, "#ef5350"),
    (Token::Series1, "#2dd4bf"),
    (Token::Series2, "#60a5fa"),
    (Token::Series3, "#f59e0b"),
    (Token::Series4, "#f472b6"),
    (Token::Series5, "#a78bfa"),
    (Token::Series6, "#34d399"),
    (Token::Series7, "#fb7185"),
    (Token::Series8, "#38bdf8"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colors() {
        assert_eq!(Color::parse("#fff").unwrap().hex(), "#ffffff");
        assert_eq!(Color::parse("#0b0e14").unwrap().hex(), "#0b0e14");
        assert!(Color::parse("0b0e14").is_err());
        assert!(Color::parse("#gggggg").is_err());
        assert!(Color::parse("#ffff").is_err());
    }

    #[test]
    fn every_builtin_resolves_and_has_contrast() {
        for id in builtin_ids() {
            let theme = builtin(id).expect("builtin");
            assert!(theme.contrast_text() >= 4.5, "{id} contrast");
            for token in Token::ALL {
                assert!(theme.get(token).hex().starts_with('#'));
            }
        }
        for preset in presets::PRESETS {
            let theme = presets::preset(preset.id).expect("preset");
            assert!(theme.contrast_text() >= 3.5, "{} contrast", preset.id);
        }
    }

    #[test]
    fn toml_round_trip_and_unknown_token_rejection() {
        let theme = Theme::dark().duplicate("Test");
        let raw = theme.to_toml().unwrap();
        let parsed = Theme::from_toml(&raw).unwrap();
        assert_eq!(parsed.name, "Test");
        assert_eq!(parsed.get(Token::Accent), theme.get(Token::Accent));
        let bad = Theme::from_toml("[colors]\nunknown = \"#ffffff\"");
        assert!(bad.is_err());
    }

    #[test]
    fn css_defines_every_token() {
        let css = Theme::dark().css_defines();
        for token in Token::ALL {
            assert!(css.contains(&format!("@define-color {} ", token.id())));
        }
    }
}
