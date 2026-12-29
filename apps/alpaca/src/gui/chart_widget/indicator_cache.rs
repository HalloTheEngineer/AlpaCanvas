//! Cached indicator outputs for the chart.
//!
//! The cache compares cheap bar fingerprints so live trades only replace the
//! last point, appends only add one point, and real history changes trigger a
//! rebuild. Script indicators are compiled once per configuration and
//! re-evaluated against the displayed bars when the last bar changes.

use crate::gui::AppState;
use alpa_domain::{Bar, Timeframe};
use std::cell::RefCell;

use alpa_indicators::{Incremental, IndicatorConfig, IndicatorParams, Output};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone, PartialEq, Eq)]
struct Key {
    symbol: String,
    timeframe: Timeframe,
    extended: bool,
    replay: Option<u64>,
}

#[derive(Clone, Copy, Default)]
struct Fingerprint {
    len: usize,
    full: u64,
    prefix: u64,
    last: u64,
}

enum Runtime {
    Native(Box<Incremental>),
    Script(alpa_pine::Program),
    Failed,
}

#[derive(Default)]
struct Cache {
    key: Option<Key>,
    configs: Vec<IndicatorConfig>,
    runtimes: Vec<Runtime>,
    outputs: Vec<Output>,
    fingerprint: Fingerprint,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// Range covered by the visible overlay indicators.
///
/// The price axis grows to include these values, so a cloud, band or level that
/// reaches past the candles stays inside the pane instead of being cut at its
/// bottom edge.
pub(crate) fn overlay_bounds(
    state: &AppState,
    bars: &[Bar],
    start: usize,
    visible: usize,
) -> Option<(f64, f64)> {
    if visible == 0
        || !state
            .settings
            .indicators
            .iter()
            .any(|config| config.visible)
    {
        return None;
    }
    with_outputs(state, bars, |outputs| {
        state
            .settings
            .indicators
            .iter()
            .zip(outputs)
            .filter(|(config, _)| config.visible && config.pane() == alpa_indicators::Pane::Overlay)
            .filter_map(|(config, output)| {
                super::indicator_render::visible_bounds(output, config, start, visible)
            })
            .reduce(|left, right| (left.0.min(right.0), left.1.max(right.1)))
    })
}

pub(crate) fn with_outputs<R>(
    state: &AppState,
    bars: &[Bar],
    callback: impl FnOnce(&[Output]) -> R,
) -> R {
    CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        cache.ensure(state, bars);
        callback(&cache.outputs)
    })
}

impl Cache {
    fn ensure(&mut self, state: &AppState, bars: &[Bar]) {
        // A Webull fallback series is display-only: never compute indicators
        // across providers, and drop any output left from the previous series.
        if state
            .series
            .fallback
            .contains(&(state.selection.symbol.clone(), state.selection.timeframe))
        {
            *self = Self::default();
            return;
        }
        let key = Key {
            symbol: state.selection.symbol.clone(),
            timeframe: state.selection.timeframe,
            extended: state.chart_prefs.extended_hours,
            replay: state
                .replay
                .session
                .as_ref()
                .map(|session| session.generation),
        };
        let fingerprint = fingerprint(bars);
        let same_key = self.key.as_ref() == Some(&key);
        if !same_key || self.configs != state.settings.indicators {
            self.rebuild(state, bars, key, fingerprint);
            return;
        }

        let appended = fingerprint.len == self.fingerprint.len + 1
            && fingerprint.prefix == self.fingerprint.full;
        let replaced = fingerprint.len == self.fingerprint.len
            && fingerprint.prefix == self.fingerprint.prefix
            && fingerprint.last != self.fingerprint.last;
        if appended {
            if bars.last().is_some() {
                for runtime in &mut self.runtimes {
                    if let Runtime::Native(indicator) = runtime {
                        if let Some(bar) = bars.last() {
                            indicator.append(bar);
                        }
                    }
                }
                self.refresh_outputs(bars);
            }
        } else if replaced {
            if bars.last().is_some() {
                for runtime in &mut self.runtimes {
                    if let Runtime::Native(indicator) = runtime {
                        if let Some(bar) = bars.last() {
                            indicator.replace_last(bar);
                        }
                    }
                }
                self.refresh_outputs(bars);
            }
        } else if fingerprint.full != self.fingerprint.full
            || fingerprint.len != self.fingerprint.len
        {
            self.rebuild(state, bars, key, fingerprint);
            return;
        }
        self.fingerprint = fingerprint;
    }

    fn rebuild(&mut self, state: &AppState, bars: &[Bar], key: Key, fingerprint: Fingerprint) {
        self.key = Some(key);
        self.configs = state.settings.indicators.clone();
        self.runtimes = self
            .configs
            .iter()
            .map(|config| match &config.params {
                IndicatorParams::Script { source, .. } => match alpa_pine::compile(source) {
                    Ok(program) => Runtime::Script(program),
                    Err(error) => {
                        tracing::warn!(%error, label = %config.label(), "script indicator failed to compile");
                        Runtime::Failed
                    }
                },
                params => Runtime::Native(Box::new(Incremental::new(params, bars))),
            })
            .collect();
        self.refresh_outputs(bars);
        self.fingerprint = fingerprint;
    }

    fn refresh_outputs(&mut self, bars: &[Bar]) {
        let outputs = self
            .runtimes
            .iter()
            .enumerate()
            .map(|(index, runtime)| match runtime {
                Runtime::Native(indicator) => indicator.output(),
                Runtime::Script(program) => {
                    let inputs = match &self.configs[index].params {
                        IndicatorParams::Script { inputs, .. } => inputs,
                        _ => unreachable!("script runtime without a script config"),
                    };
                    match alpa_pine::evaluate_with_inputs(program, bars, inputs) {
                        Ok(output) => output,
                        Err(error) => {
                            tracing::warn!(%error, "script indicator failed to evaluate");
                            empty_output(&self.configs[index])
                        }
                    }
                }
                Runtime::Failed => empty_output(&self.configs[index]),
            })
            .collect::<Vec<_>>();
        self.outputs = outputs;
    }
}

fn empty_output(config: &IndicatorConfig) -> Output {
    Output {
        pane: config.pane(),
        range: None,
        lines: Vec::new(),
        fills: Vec::new(),
        objects: alpa_indicators::ScriptObjects::default(),
    }
}

fn fingerprint(bars: &[Bar]) -> Fingerprint {
    let mut full = DefaultHasher::new();
    for bar in bars {
        hash_bar(bar, &mut full);
    }
    let mut prefix = DefaultHasher::new();
    for bar in bars.iter().take(bars.len().saturating_sub(1)) {
        hash_bar(bar, &mut prefix);
    }
    let mut last = DefaultHasher::new();
    if let Some(bar) = bars.last() {
        hash_bar(bar, &mut last);
    }
    Fingerprint {
        len: bars.len(),
        full: full.finish(),
        prefix: prefix.finish(),
        last: last.finish(),
    }
}

fn hash_bar(bar: &Bar, hasher: &mut DefaultHasher) {
    bar.time.timestamp().hash(hasher);
    bar.volume.hash(hasher);
    for value in [bar.open, bar.high, bar.low, bar.close] {
        alpa_chart::to_f64(value).to_bits().hash(hasher);
    }
}
