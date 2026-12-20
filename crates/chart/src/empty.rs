use super::{scale, ChartLayout, PriceScale, Rect};

/// Layout for a viewport that contains only explicit blank padding.
pub(crate) fn padded_layout(
    plot: Rect,
    volume: Rect,
    range: Option<(f64, f64)>,
    price_scale: PriceScale,
    pad_start: f64,
    pad_end: f64,
) -> ChartLayout {
    let (lo, hi) = range
        .filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && hi > lo)
        .unwrap_or((0.0, 1.0));
    let scale = price_scale.effective(lo, hi);
    let visible = (pad_start + pad_end).max(1.0);
    let slot = plot.w.max(1.0) / visible;
    ChartLayout {
        plot,
        volume,
        candles: Vec::new(),
        volume_bars: Vec::new(),
        price_ticks: scale::price_ticks(lo, hi, &plot, scale),
        time_ticks: Vec::new(),
        sessions: Vec::new(),
        session_bands: Vec::new(),
        session_markers: Vec::new(),
        lo,
        hi,
        scale,
        slot,
        candle_width: (slot * 0.62).clamp(1.0, 26.0),
        bar_count: visible.round().max(1.0) as usize,
        pad_start,
        pad_end,
        first_slot: -pad_start,
    }
}
