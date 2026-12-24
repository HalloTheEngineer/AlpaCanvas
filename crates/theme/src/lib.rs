//! Pure theme tokens, presets, validation, and CSS generation.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod color;
pub mod presets;
mod token;

pub use color::Color;
pub use token::{Token, TokenGroup, DRAWING_PALETTE};

use token::DRAWING_PALETTE_TOKENS;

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
        let mut explicit = BTreeSet::new();
        for (token, raw) in overrides {
            if let Ok(color) = Color::parse(raw) {
                theme.colors.insert(*token, color);
                explicit.insert(*token);
            }
        }
        theme.derive_chart(&explicit);
        theme
    }

    /// Fills chart tokens the palette did not set, so every existing theme and
    /// preset gains candle, volume, and drawing colors without being rewritten.
    fn derive_chart(&mut self, explicit: &BTreeSet<Token>) {
        let bg = self.get(Token::Bg);
        let panel = self.get(Token::Panel);
        let up = self.get(Token::Up);
        let down = self.get(Token::Down);
        let derived = [
            (Token::ChartBg, bg),
            (Token::ChartPane, panel),
            (Token::CandleUpBody, up),
            (Token::CandleUpBorder, up.shade(0.15)),
            (Token::CandleUpWick, up),
            (Token::CandleDownBody, down),
            (Token::CandleDownBorder, down.shade(0.15)),
            (Token::CandleDownWick, down),
            (Token::VolumeUp, up.with_alpha(140)),
            (Token::VolumeDown, down.with_alpha(140)),
        ];
        for (token, color) in derived {
            if !explicit.contains(&token) {
                self.colors.insert(token, color);
            }
        }
        for (token, raw) in DRAWING_PALETTE_TOKENS.iter().zip(DRAWING_PALETTE) {
            if !explicit.contains(token) {
                if let Ok(color) = Color::parse(raw) {
                    self.colors.insert(*token, color);
                }
            }
        }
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
        let mut explicit = BTreeSet::new();
        for (key, value) in file.colors {
            let token =
                Token::from_id(&key).ok_or_else(|| format!("unknown theme token {key:?}"))?;
            let color = Color::parse(&value)?;
            theme.colors.insert(token, color);
            explicit.insert(token);
        }
        theme.derive_chart(&explicit);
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
            .unwrap_or(Color::rgb_color(0, 0, 0))
    }

    fn readable_rating_color(color: Color, panel: Color) -> Color {
        const MIN_CONTRAST: f64 = 3.0;
        if color.contrast(panel) >= MIN_CONTRAST {
            return color;
        }
        let white = Color::rgb_color(255, 255, 255);
        let black = Color::rgb_color(0, 0, 0);
        let target = if white.contrast(panel) >= black.contrast(panel) {
            white
        } else {
            black
        };
        for step in 1..=32 {
            let candidate = color.mix(target, f64::from(step) / 32.0);
            if candidate.contrast(panel) >= MIN_CONTRAST {
                return candidate;
            }
        }
        target
    }

    /// Colors for Strong buy, Buy, Hold, Sell, and Strong sell, in that order.
    /// Derived from semantic market colors rather than arbitrary series colors
    /// so a theme cannot accidentally make a positive recommendation negative.
    /// Low-contrast preset colors move toward the readable endpoint while
    /// retaining their semantic hue.
    pub fn rating_colors(&self) -> [Color; 5] {
        let panel = self.get(Token::Panel);
        let white = Color::rgb_color(255, 255, 255);
        let black = Color::rgb_color(0, 0, 0);
        let lighten = white.contrast(panel) >= black.contrast(panel);
        let up = Self::readable_rating_color(self.get(Token::Up), panel);
        let down = Self::readable_rating_color(self.get(Token::Down), panel);
        let warning = Self::readable_rating_color(self.get(Token::Warning), panel);
        let (strong_buy, buy) = if lighten {
            let buy = Self::readable_rating_color(up.mix(white, 0.45), panel);
            (up, buy)
        } else {
            let strong_buy = Self::readable_rating_color(up.shade(0.22), panel);
            (strong_buy, up)
        };
        let sell = if lighten {
            warning
        } else {
            Self::readable_rating_color(warning.shade(0.12), panel)
        };
        [
            strong_buy,
            buy,
            Self::readable_rating_color(self.get(Token::Muted), panel),
            sell,
            down,
        ]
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
                self.get(token).css()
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
        assert_eq!(Color::parse("#0b0e1480").unwrap().hex(), "#0b0e1480");
        assert_eq!(Color::parse("#0b0e1480").unwrap().a, 0x80);
        assert!(Color::parse("0b0e14").is_err());
        assert!(Color::parse("#gggggg").is_err());
        assert!(Color::parse("#ffff").is_err());
        assert!(Color::parse("#gggggggg").is_err());
    }

    #[test]
    fn translucent_colors_keep_their_alpha_in_toml_and_css() {
        let theme = Theme::from_toml(
            "name = \"Alpha\"\n[colors]\nchart_grid = \"#ffffff40\"\ncandle_up_body = \"#00ff00\"",
        )
        .expect("theme");
        assert_eq!(theme.get(Token::ChartGrid).hex(), "#ffffff40");
        let css = theme.css_defines();
        assert!(css.contains("rgba(255, 255, 255, 0.251)"), "{css}");
        let raw = Theme::from_toml("name = \"Alpha\"\n[colors]\nchart_grid = \"#ffffff40\"")
            .expect("theme")
            .to_toml()
            .expect("toml");
        assert!(raw.contains("chart_grid = \"#ffffff40\""), "{raw}");
    }

    #[test]
    fn chart_tokens_derive_from_the_existing_palette() {
        let theme =
            Theme::from_toml("[colors]\nup = \"#00ff00\"\ndown = \"#ff0000\"\npanel = \"#101010\"")
                .expect("theme");
        assert_eq!(
            theme.get(Token::CandleUpBody),
            Color::parse("#00ff00").unwrap()
        );
        assert_eq!(
            theme.get(Token::CandleDownBody),
            Color::parse("#ff0000").unwrap()
        );
        assert_eq!(
            theme.get(Token::CandleUpWick),
            Color::parse("#00ff00").unwrap()
        );
        assert_eq!(
            theme.get(Token::ChartPane),
            Color::parse("#101010").unwrap()
        );
        assert_eq!(theme.get(Token::ChartBg), theme.get(Token::Bg));
        let border = theme.get(Token::CandleUpBorder).rgb();
        assert!(border.1 < 1.0, "a border is darker than the body");
        assert_eq!(theme.get(Token::VolumeUp).a, 140);
        // Explicit tokens are never overwritten by the derivation.
        let explicit =
            Theme::from_toml("[colors]\nup = \"#00ff00\"\ncandle_up_border = \"#123456\"")
                .expect("theme");
        assert_eq!(
            explicit.get(Token::CandleUpBorder),
            Color::parse("#123456").unwrap()
        );
        assert_eq!(
            theme.get(Token::DrawingPalette1),
            Color::parse("#f5b544").unwrap()
        );
    }

    #[test]
    fn presets_inherit_candle_colors() {
        for preset in presets::PRESETS {
            let theme = presets::preset(preset.id).expect("preset");
            assert_eq!(
                theme.get(Token::CandleUpBody),
                theme.get(Token::Up),
                "{}",
                preset.id
            );
            assert_eq!(
                theme.get(Token::CandleDownBody),
                theme.get(Token::Down),
                "{}",
                preset.id
            );
        }
    }

    #[test]
    fn rating_palette_uses_semantic_colors() {
        let theme = builtin("tradingview").expect("theme");
        let colors = theme.rating_colors();
        assert_eq!(colors[0], theme.get(Token::Up));
        assert_eq!(
            colors[1],
            theme
                .get(Token::Up)
                .mix(Color::rgb_color(255, 255, 255), 0.45)
        );
        assert_eq!(colors[2], theme.get(Token::Muted));
        assert_eq!(colors[3], theme.get(Token::Warning));
        assert_eq!(colors[4], theme.get(Token::Down));
        assert_ne!(colors[1], theme.get(Token::Series2));
    }

    #[test]
    fn rating_palette_adapts_to_light_panels() {
        let theme = Theme::light();
        let colors = theme.rating_colors();
        assert_eq!(colors[0], theme.get(Token::Up).shade(0.22));
        assert_eq!(colors[1], theme.get(Token::Up));
        assert_eq!(colors[3], theme.get(Token::Warning).shade(0.12));
    }

    #[test]
    fn rating_palette_is_readable_in_every_builtin_theme() {
        let themes = [Theme::dark(), Theme::light(), Theme::high_contrast()]
            .into_iter()
            .chain(
                presets::PRESETS
                    .iter()
                    .map(|preset| presets::preset(preset.id).expect("preset")),
            );
        for theme in themes {
            let panel = theme.get(Token::Panel);
            let colors = theme.rating_colors();
            for color in colors {
                assert!(
                    color.contrast(panel) >= 3.0,
                    "{}: {}",
                    theme.name,
                    color.hex()
                );
                assert_eq!(color.a, Color::OPAQUE, "{}", theme.name);
            }
            for (index, color) in colors.iter().enumerate() {
                assert!(
                    !colors[..index].contains(color),
                    "{} has duplicate rating colors",
                    theme.name
                );
            }
        }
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
