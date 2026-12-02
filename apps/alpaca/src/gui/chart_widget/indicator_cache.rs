//! Cached indicator outputs for the chart.
//!
//! The cache compares cheap bar fingerprints so live trades only replace the
//! last point, appends only add one point, and real history changes trigger a
//! rebuild.

use super::*;
use alpa_indicators::{Incremental, IndicatorConfig, Output};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone, PartialEq, Eq)]
struct Key {
    symbol: String,
    timeframe: Timeframe,
    extended: bool,
}

#[derive(Clone, Copy, Default)]
struct Fingerprint {
    len: usize,
    full: u64,
    prefix: u64,
    last: u64,
}

#[derive(Default)]
struct Cache {
    key: Option<Key>,
    configs: Vec<IndicatorConfig>,
    indicators: Vec<Incremental>,
    outputs: Vec<Output>,
    fingerprint: Fingerprint,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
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
        let key = Key {
            symbol: state.selected.clone(),
            timeframe: state.timeframe,
            extended: state.chart_extended_hours,
        };
        let fingerprint = fingerprint(bars);
        let same_key = self.key.as_ref() == Some(&key);
        if !same_key || self.configs != state.indicators {
            self.rebuild(state, bars, key, fingerprint);
            return;
        }

        let appended = fingerprint.len == self.fingerprint.len + 1
            && fingerprint.prefix == self.fingerprint.full;
        let replaced = fingerprint.len == self.fingerprint.len
            && fingerprint.prefix == self.fingerprint.prefix
            && fingerprint.last != self.fingerprint.last;
        if appended {
            if let Some(bar) = bars.last() {
                for indicator in &mut self.indicators {
                    indicator.append(bar);
                }
                self.refresh_outputs();
            }
        } else if replaced {
            if let Some(bar) = bars.last() {
                for indicator in &mut self.indicators {
                    indicator.replace_last(bar);
                }
                self.refresh_outputs();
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
        self.configs = state.indicators.clone();
        self.indicators = self
            .configs
            .iter()
            .map(|config| Incremental::new(&config.params, bars))
            .collect();
        self.refresh_outputs();
        self.fingerprint = fingerprint;
    }

    fn refresh_outputs(&mut self) {
        self.outputs = self.indicators.iter().map(Incremental::output).collect();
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
