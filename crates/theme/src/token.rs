//! Semantic theme tokens and their groups.

/// Palette used for new drawings, in cycle order.
pub const DRAWING_PALETTE: [&str; 6] = [
    "#f5b544", "#5ea0ff", "#a78bfa", "#2dd4bf", "#f87171", "#e6eaf0",
];

pub(crate) const DRAWING_PALETTE_TOKENS: [Token; 6] = [
    Token::DrawingPalette1,
    Token::DrawingPalette2,
    Token::DrawingPalette3,
    Token::DrawingPalette4,
    Token::DrawingPalette5,
    Token::DrawingPalette6,
];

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
    ChartBg,
    ChartPane,
    CandleUpBody,
    CandleUpBorder,
    CandleUpWick,
    CandleDownBody,
    CandleDownBorder,
    CandleDownWick,
    VolumeUp,
    VolumeDown,
    DrawingHorizontal,
    DrawingTrend,
    DrawingRectangle,
    DrawingFibonacci,
    DrawingSelected,
    DrawingPalette1,
    DrawingPalette2,
    DrawingPalette3,
    DrawingPalette4,
    DrawingPalette5,
    DrawingPalette6,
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
    Candles,
    Drawings,
    Series,
}

impl TokenGroup {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Surfaces => "Surfaces & borders",
            Self::Text => "Text & accents",
            Self::Market => "Market & UI",
            Self::Chart => "Chart surfaces",
            Self::Candles => "Candles & volume",
            Self::Drawings => "Drawings",
            Self::Series => "Series",
        }
    }
}

impl Token {
    pub const ALL: [Self; 57] = [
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
        Self::ChartBg,
        Self::ChartPane,
        Self::CandleUpBody,
        Self::CandleUpBorder,
        Self::CandleUpWick,
        Self::CandleDownBody,
        Self::CandleDownBorder,
        Self::CandleDownWick,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::DrawingHorizontal,
        Self::DrawingTrend,
        Self::DrawingRectangle,
        Self::DrawingFibonacci,
        Self::DrawingSelected,
        Self::DrawingPalette1,
        Self::DrawingPalette2,
        Self::DrawingPalette3,
        Self::DrawingPalette4,
        Self::DrawingPalette5,
        Self::DrawingPalette6,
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
            Self::ChartBg => "chart_bg",
            Self::ChartPane => "chart_pane",
            Self::CandleUpBody => "candle_up_body",
            Self::CandleUpBorder => "candle_up_border",
            Self::CandleUpWick => "candle_up_wick",
            Self::CandleDownBody => "candle_down_body",
            Self::CandleDownBorder => "candle_down_border",
            Self::CandleDownWick => "candle_down_wick",
            Self::VolumeUp => "volume_up",
            Self::VolumeDown => "volume_down",
            Self::DrawingHorizontal => "drawing_horizontal",
            Self::DrawingTrend => "drawing_trend",
            Self::DrawingRectangle => "drawing_rectangle",
            Self::DrawingFibonacci => "drawing_fibonacci",
            Self::DrawingSelected => "drawing_selected",
            Self::DrawingPalette1 => "drawing_palette_1",
            Self::DrawingPalette2 => "drawing_palette_2",
            Self::DrawingPalette3 => "drawing_palette_3",
            Self::DrawingPalette4 => "drawing_palette_4",
            Self::DrawingPalette5 => "drawing_palette_5",
            Self::DrawingPalette6 => "drawing_palette_6",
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
            Self::ChartBg => "Chart background",
            Self::ChartPane => "Chart pane",
            Self::CandleUpBody => "Up candle body",
            Self::CandleUpBorder => "Up candle border",
            Self::CandleUpWick => "Up candle wick",
            Self::CandleDownBody => "Down candle body",
            Self::CandleDownBorder => "Down candle border",
            Self::CandleDownWick => "Down candle wick",
            Self::VolumeUp => "Up volume",
            Self::VolumeDown => "Down volume",
            Self::DrawingHorizontal => "Horizontal drawing",
            Self::DrawingTrend => "Trend drawing",
            Self::DrawingRectangle => "Rectangle drawing",
            Self::DrawingFibonacci => "Fibonacci drawing",
            Self::DrawingSelected => "Selected drawing",
            Self::DrawingPalette1 => "Drawing palette 1",
            Self::DrawingPalette2 => "Drawing palette 2",
            Self::DrawingPalette3 => "Drawing palette 3",
            Self::DrawingPalette4 => "Drawing palette 4",
            Self::DrawingPalette5 => "Drawing palette 5",
            Self::DrawingPalette6 => "Drawing palette 6",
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
            | Self::SessionPost
            | Self::ChartBg
            | Self::ChartPane => TokenGroup::Chart,
            Self::CandleUpBody
            | Self::CandleUpBorder
            | Self::CandleUpWick
            | Self::CandleDownBody
            | Self::CandleDownBorder
            | Self::CandleDownWick
            | Self::VolumeUp
            | Self::VolumeDown => TokenGroup::Candles,
            Self::DrawingHorizontal
            | Self::DrawingTrend
            | Self::DrawingRectangle
            | Self::DrawingFibonacci
            | Self::DrawingSelected
            | Self::DrawingPalette1
            | Self::DrawingPalette2
            | Self::DrawingPalette3
            | Self::DrawingPalette4
            | Self::DrawingPalette5
            | Self::DrawingPalette6 => TokenGroup::Drawings,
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
