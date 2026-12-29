//! Persistent chart drawings and their pure hit-testing geometry.

use super::storage;

use super::theme;
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::Timeframe;
use alpa_theme::Token;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

pub const MAX_DRAWINGS_PER_CHART: usize = 500;
pub const MAX_CHARTS: usize = 128;
pub const MAX_UNDO: usize = 50;
pub const FIB_LEVELS: [f64; 7] = [0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0];
pub const PALETTE_LEN: usize = 6;

const PALETTE_TOKENS: [Token; PALETTE_LEN] = [
    Token::DrawingPalette1,
    Token::DrawingPalette2,
    Token::DrawingPalette3,
    Token::DrawingPalette4,
    Token::DrawingPalette5,
    Token::DrawingPalette6,
];

/// Hex color for a saved drawing color index, following the active theme.
pub fn palette_hex(index: usize) -> String {
    theme::hex(PALETTE_TOKENS[index % PALETTE_LEN])
}

pub fn palette_rgb(index: usize) -> (f64, f64, f64) {
    theme::rgb(PALETTE_TOKENS[index % PALETTE_LEN])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawingKind {
    Horizontal,
    Trend,
    Rectangle,
    Fibonacci,
}

impl DrawingKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal line",
            Self::Trend => "Trendline",
            Self::Rectangle => "Rectangle",
            Self::Fibonacci => "Fibonacci retracement",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingPoint {
    pub time: DateTime<Utc>,
    pub price: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingStyle {
    #[serde(default)]
    pub color: Option<u8>,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default = "default_width")]
    pub width: u8,
}

impl Default for DrawingStyle {
    fn default() -> Self {
        Self {
            color: None,
            dashed: false,
            width: 2,
        }
    }
}

const fn default_width() -> u8 {
    2
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub kind: DrawingKind,
    pub start: DrawingPoint,
    pub end: DrawingPoint,
    #[serde(default)]
    pub style: DrawingStyle,
}

impl Drawing {
    pub fn apply_style(&mut self, color: Option<u8>, dashed: Option<bool>, width: Option<u8>) {
        if let Some(color) = color {
            self.style.color = Some(color);
        }
        if let Some(dashed) = dashed {
            self.style.dashed = dashed;
        }
        if let Some(width) = width {
            self.style.width = width.clamp(1, 4);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DrawingTool {
    #[default]
    Cursor,
    Horizontal,
    Trend,
    Rectangle,
    Fibonacci,
}

impl DrawingTool {
    pub const ALL: [Self; 5] = [
        Self::Cursor,
        Self::Horizontal,
        Self::Trend,
        Self::Rectangle,
        Self::Fibonacci,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cursor => "Select",
            Self::Horizontal => "Horizontal line",
            Self::Trend => "Trendline",
            Self::Rectangle => "Rectangle",
            Self::Fibonacci => "Fibonacci retracement",
        }
    }

    pub const fn kind(self) -> Option<DrawingKind> {
        match self {
            Self::Cursor => None,
            Self::Horizontal => Some(DrawingKind::Horizontal),
            Self::Trend => Some(DrawingKind::Trend),
            Self::Rectangle => Some(DrawingKind::Rectangle),
            Self::Fibonacci => Some(DrawingKind::Fibonacci),
        }
    }

    pub const fn cursor_name(self) -> &'static str {
        match self {
            Self::Cursor => "default",
            _ => "crosshair",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DrawingGeometry {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
}

impl DrawingGeometry {
    pub fn left(self) -> f64 {
        self.start_x.min(self.end_x)
    }

    pub fn right(self) -> f64 {
        self.start_x.max(self.end_x)
    }

    pub fn top(self) -> f64 {
        self.start_y.min(self.end_y)
    }

    pub fn bottom(self) -> f64 {
        self.start_y.max(self.end_y)
    }
}

pub fn fibonacci_y(start_y: f64, end_y: f64) -> impl Iterator<Item = (f64, f64)> {
    let span = end_y - start_y;
    FIB_LEVELS
        .into_iter()
        .map(move |fraction| (fraction, start_y + span * fraction))
}

pub fn level_price(start_price: f64, end_price: f64, fraction: f64) -> f64 {
    start_price + (end_price - start_price) * fraction
}

pub fn hit_test(
    kind: DrawingKind,
    geometry: DrawingGeometry,
    x: f64,
    y: f64,
    tolerance: f64,
) -> bool {
    match kind {
        DrawingKind::Horizontal => (y - geometry.start_y).abs() <= tolerance,
        DrawingKind::Trend => {
            distance_to_segment(
                x,
                y,
                geometry.start_x,
                geometry.start_y,
                geometry.end_x,
                geometry.end_y,
            ) <= tolerance
        }
        DrawingKind::Rectangle => {
            x >= geometry.left() - tolerance
                && x <= geometry.right() + tolerance
                && y >= geometry.top() - tolerance
                && y <= geometry.bottom() + tolerance
        }
        DrawingKind::Fibonacci => {
            x >= geometry.left() - tolerance
                && x <= geometry.right() + tolerance
                && y >= geometry.top() - tolerance
                && y <= geometry.bottom() + tolerance
        }
    }
}

fn distance_to_segment(px: f64, py: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / length_squared).clamp(0.0, 1.0);
    let nearest_x = x1 + t * dx;
    let nearest_y = y1 + t * dy;
    ((px - nearest_x).powi(2) + (py - nearest_y).powi(2)).sqrt()
}

#[derive(Clone, Debug)]
pub struct DrawingDraft {
    pub kind: DrawingKind,
    pub start: DrawingPoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragHandle {
    Body,
    Start,
    End,
    Corner(u8),
}

#[derive(Clone, Debug)]
pub struct DrawingDrag {
    pub start_x: f64,
    pub start_y: f64,
    pub before: Vec<Drawing>,
    pub index: usize,
    pub handle: DragHandle,
}

pub fn drawing_handles(
    kind: DrawingKind,
    geometry: DrawingGeometry,
) -> Vec<(DragHandle, f64, f64)> {
    match kind {
        DrawingKind::Trend | DrawingKind::Fibonacci => vec![
            (DragHandle::Start, geometry.start_x, geometry.start_y),
            (DragHandle::End, geometry.end_x, geometry.end_y),
        ],
        DrawingKind::Rectangle => vec![
            (DragHandle::Corner(0), geometry.left(), geometry.top()),
            (DragHandle::Corner(1), geometry.right(), geometry.top()),
            (DragHandle::Corner(2), geometry.left(), geometry.bottom()),
            (DragHandle::Corner(3), geometry.right(), geometry.bottom()),
        ],
        DrawingKind::Horizontal => Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct DrawingStore {
    charts: BTreeMap<String, Vec<Drawing>>,
}

impl DrawingStore {
    pub fn get(&self, symbol: &str, timeframe: Timeframe) -> &[Drawing] {
        self.charts
            .get(&chart_key(symbol, timeframe))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn get_mut(&mut self, symbol: &str, timeframe: Timeframe) -> &mut Vec<Drawing> {
        self.charts.entry(chart_key(symbol, timeframe)).or_default()
    }

    pub fn set(&mut self, symbol: &str, timeframe: Timeframe, drawings: Vec<Drawing>) {
        if drawings.is_empty() {
            self.charts.remove(&chart_key(symbol, timeframe));
        } else {
            self.charts.insert(chart_key(symbol, timeframe), drawings);
        }
    }
}

pub fn chart_key(symbol: &str, timeframe: Timeframe) -> String {
    format!("{}|{}", symbol, timeframe.as_api())
}

pub fn remember(undo: &mut Vec<Vec<Drawing>>, redo: &mut Vec<Vec<Drawing>>, before: Vec<Drawing>) {
    undo.push(before);
    if undo.len() > MAX_UNDO {
        undo.remove(0);
    }
    redo.clear();
}

pub fn undo(
    store: &mut DrawingStore,
    symbol: &str,
    timeframe: Timeframe,
    undo: &mut Vec<Vec<Drawing>>,
    redo: &mut Vec<Vec<Drawing>>,
) -> bool {
    let Some(previous) = undo.pop() else {
        return false;
    };
    let current = store.get(symbol, timeframe).to_vec();
    redo.push(current);
    store.set(symbol, timeframe, previous);
    true
}

pub fn redo(
    store: &mut DrawingStore,
    symbol: &str,
    timeframe: Timeframe,
    undo: &mut Vec<Vec<Drawing>>,
    redo: &mut Vec<Vec<Drawing>>,
) -> bool {
    let Some(next) = redo.pop() else {
        return false;
    };
    let current = store.get(symbol, timeframe).to_vec();
    undo.push(current);
    store.set(symbol, timeframe, next);
    true
}

#[derive(Serialize, Deserialize)]
struct DrawingFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    charts: BTreeMap<String, Vec<Drawing>>,
}

const fn default_version() -> u32 {
    1
}

pub fn load(options: &ResolveOptions) -> DrawingStore {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let path = paths.root().join("drawings.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return DrawingStore::default(),
        Err(error) => {
            warn!(%error, path = %path.display(), "could not read drawings");
            return DrawingStore::default();
        }
    };
    let file = match toml::from_str::<DrawingFile>(&raw) {
        Ok(file) => file,
        Err(error) => {
            warn!(%error, path = %path.display(), "ignoring malformed drawings");
            return DrawingStore::default();
        }
    };
    if file.version > 1 {
        warn!(version = file.version, "drawings use a newer schema");
    }

    let mut charts = BTreeMap::new();
    for (key, drawings) in file.charts.into_iter().take(MAX_CHARTS) {
        let drawings = drawings
            .into_iter()
            .filter(|drawing| drawing.start.price.is_finite() && drawing.end.price.is_finite())
            .map(|mut drawing| {
                drawing.style.width = drawing.style.width.clamp(1, 4);
                if drawing
                    .style
                    .color
                    .is_some_and(|color| usize::from(color) >= PALETTE_LEN)
                {
                    drawing.style.color = None;
                }
                drawing
            })
            .take(MAX_DRAWINGS_PER_CHART)
            .collect::<Vec<_>>();
        if !drawings.is_empty() {
            charts.insert(key, drawings);
        }
    }
    let count = charts.values().map(Vec::len).sum::<usize>();
    tracing::debug!(charts = charts.len(), drawings = count, "drawings loaded");
    DrawingStore { charts }
}

pub fn save(options: &ResolveOptions, store: &DrawingStore) -> storage::Result<()> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(storage::Error::directory)?;
    let file = DrawingFile {
        version: 1,
        charts: store.charts.clone(),
    };
    let body = toml::to_string(&file).map_err(|error| storage::Error::encode("drawings", error))?;
    let path = paths.root().join("drawings.toml");
    write_atomic(&path, body.as_bytes()).map_err(|error| storage::Error::write(&path, error))
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("drawings.toml.tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_client::{Backend, EnvSnapshot};

    fn options(dir: &std::path::Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(dir.to_path_buf()),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    fn point(seconds: i64, price: f64) -> DrawingPoint {
        DrawingPoint {
            time: DateTime::from_timestamp(seconds, 0).unwrap(),
            price,
        }
    }

    fn drawing(kind: DrawingKind, start: DrawingPoint, end: DrawingPoint) -> Drawing {
        Drawing {
            kind,
            start,
            end,
            style: DrawingStyle::default(),
        }
    }

    #[test]
    fn round_trips_drawings() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let mut drawing = drawing(
            DrawingKind::Trend,
            point(1_763_704_800, 100.0),
            point(1_763_708_400, 105.0),
        );
        drawing.style = DrawingStyle {
            color: Some(2),
            dashed: true,
            width: 3,
        };
        let mut store = DrawingStore::default();
        store.set("SPY", Timeframe::Day1, vec![drawing.clone()]);
        save(&options, &store).unwrap();

        let loaded = load(&options);
        assert_eq!(
            loaded.get("SPY", Timeframe::Day1),
            std::slice::from_ref(&drawing)
        );
        assert!(loaded.get("QQQ", Timeframe::Day1).is_empty());
    }

    #[test]
    fn malformed_drawings_fall_back_to_empty() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        std::fs::write(dir.path().join("drawings.toml"), "not = [valid").unwrap();
        assert!(load(&options).get("SPY", Timeframe::Day1).is_empty());
    }

    #[test]
    fn hit_tests_follow_each_drawing_shape() {
        let horizontal = DrawingGeometry {
            start_x: 10.0,
            start_y: 50.0,
            end_x: 200.0,
            end_y: 50.0,
        };
        assert!(hit_test(
            DrawingKind::Horizontal,
            horizontal,
            100.0,
            53.0,
            4.0
        ));
        assert!(!hit_test(
            DrawingKind::Horizontal,
            horizontal,
            100.0,
            60.0,
            4.0
        ));

        let trend = DrawingGeometry {
            start_x: 0.0,
            start_y: 0.0,
            end_x: 100.0,
            end_y: 100.0,
        };
        assert!(hit_test(DrawingKind::Trend, trend, 50.0, 50.0, 4.0));
        assert!(!hit_test(DrawingKind::Trend, trend, 50.0, 70.0, 4.0));

        let rectangle = DrawingGeometry {
            start_x: 20.0,
            start_y: 20.0,
            end_x: 80.0,
            end_y: 80.0,
        };
        assert!(hit_test(DrawingKind::Rectangle, rectangle, 50.0, 50.0, 5.0));
        assert!(!hit_test(
            DrawingKind::Rectangle,
            rectangle,
            100.0,
            50.0,
            5.0
        ));

        let fibonacci = DrawingGeometry {
            start_x: 0.0,
            start_y: 0.0,
            end_x: 100.0,
            end_y: 100.0,
        };
        assert!(hit_test(DrawingKind::Fibonacci, fibonacci, 50.0, 61.8, 1.0));
        assert!(!hit_test(
            DrawingKind::Fibonacci,
            fibonacci,
            150.0,
            50.0,
            1.0
        ));
    }

    #[test]
    fn fibonacci_levels_span_the_selection() {
        let levels = fibonacci_y(10.0, 110.0).collect::<Vec<_>>();
        assert_eq!(levels.len(), FIB_LEVELS.len());
        assert!((levels[0].1 - 10.0).abs() < 1e-9);
        assert!((levels[levels.len() - 1].1 - 110.0).abs() < 1e-9);
        assert!((level_price(100.0, 200.0, 0.618) - 161.8).abs() < 1e-9);
    }

    #[test]
    fn drawing_style_changes_are_bounded() {
        let mut drawing = drawing(DrawingKind::Trend, point(1, 100.0), point(2, 110.0));
        drawing.apply_style(Some(3), Some(true), Some(9));
        assert_eq!(drawing.style.color, Some(3));
        assert!(drawing.style.dashed);
        assert_eq!(drawing.style.width, 4);
        drawing.apply_style(None, None, Some(0));
        assert_eq!(drawing.style.width, 1);
    }

    #[test]
    fn undo_and_redo_restore_snapshots() {
        let mut store = DrawingStore::default();
        let first = drawing(DrawingKind::Horizontal, point(1, 100.0), point(1, 100.0));
        store.set("SPY", Timeframe::Day1, vec![first.clone()]);
        let mut undo_stack = Vec::new();
        let mut redo_stack = Vec::new();
        remember(&mut undo_stack, &mut redo_stack, vec![first.clone()]);

        store.set("SPY", Timeframe::Day1, Vec::new());
        assert!(undo(
            &mut store,
            "SPY",
            Timeframe::Day1,
            &mut undo_stack,
            &mut redo_stack
        ));
        assert_eq!(
            store.get("SPY", Timeframe::Day1),
            std::slice::from_ref(&first)
        );
        assert!(redo(
            &mut store,
            "SPY",
            Timeframe::Day1,
            &mut undo_stack,
            &mut redo_stack
        ));
        assert!(store.get("SPY", Timeframe::Day1).is_empty());
    }
}
