# Chart indicators

AlpaCanvas computes indicators in Rust from the bars the chart is currently
showing. Overlays are painted on the price pane; oscillators get their own
stacked panes below it. Thirteen built-in families cover common studies, and a
sandboxed Pine-like script type adds custom plots, markers, horizontal
levels, band fills, and typed input controls. There is no Python sidecar.

![Indicators on the AAPL 5-minute chart](indicators.png)

## Adding and managing

Open the manager with the indicator button in the chart toolbar (the bar-chart
icon, left of the timeframe buttons).

![Indicator manager with the built-in families](indicators-manager.png)

Each row has a visibility checkbox, the indicator name, its `overlay` or
`pane` placement, **Edit**, move up/down, and delete. **Add indicator…** opens
the editor; **Done** closes the manager.

The editor exposes:

- **Type** — one of the thirteen built-in families or **Script**. Changing a
  built-in type resets the parameter fields to that family's defaults; choosing
  **Script** shows the code editor.
- **Period** — 2–500 bars.
- **MACD periods** — fast, slow, and signal; fast must be shorter than slow.
- **Deviations** — Bollinger width, 0.1–10.
- **Multiplier** — Supertrend band distance, 0.1–50 ATRs.
- **Strict entries** — for Ultimate, also require the trend-bias EMA, the
  quality legs, and the higher-timeframe gate.
- **Inputs** — for scripts, one generated control per `input.*` declaration,
  rebuilt when the script's declarations change.
- **Color** — stored per instance as `#rrggbb`.
- **Width** — 0.5–4 px.
- **Visible** — draw or hide this instance.

## Per-plot styling

Every built-in family exposes its lines as named plots, and the editor gives
each one its own color, width, and visibility:

| Indicator | Plots |
|---|---|
| SMA, EMA, WMA, VWAP, RSI, ATR, Volume MA | Line |
| MACD | MACD, Signal, Histogram |
| Bollinger Bands | Upper, Middle, Lower |
| WVF | WVF |
| Supertrend | Upper band, Lower band |
| Ichimoku | Tenkan, Kijun, Span A, Span B, Chikou |
| Ultimate | both Supertrend bands, the five Ichimoku lines, Bias |

- Each swatch starts on the color the line really uses: Ichimoku's and
  Ultimate's named blue, red, teal, and purple lines, the warning color for
  MACD's signal, and green for a sign-colored histogram.
- A plot color overrides the line's built-in color, so Ichimoku's blue and red
  lines and MACD's warning-colored signal line can be recolored individually.
- A plot width overrides the instance width for that line only.
- Unticking **shown** hides one line while the rest of the indicator stays.
- The ↺ button clears a plot's overrides and restores that line's real default.
  A MACD histogram with no color keeps its sign-based green/red bars, and an
  uncolored signal line keeps the warning color.
- Markers and shapes are drawn by the chart but are not editable plots, so
  they never shift the rows: Ultimate's Tenkan row edits Tenkan, not a marker.
- **Style** is the legend color and the fallback for theme-colored lines.
  Families where every plot has its own color and width (Ultimate, Ichimoku,
  Supertrend, WVF) disable the inert color or width control and point to
  **PLOTS** instead.
- Changing **Type** rebuilds the PLOTS rows for the new family and clears
  overrides that belonged to the old one.
- Scripts choose their own plot colors in code, so they show no per-plot rows;
  their single instance color still applies to `color=color.theme` plots.

Plot overrides are stored per indicator in output order:

```toml
[[indicators]]
id = "macd-12-26-9"
kind = "macd"
fast = 12
slow = 26
signal = 9
color = "#d1d4dc"
width = 1.5
visible = true

[[indicators.plots]]
color = "#2962ff"

[[indicators.plots]]
color = "#ff9800"

[[indicators.plots]]
color = "#9c27b0"
```

Colors are `#rgb` or `#rrggbb`, widths are 0.5–4 px, and entries past the
family's plot count are ignored. Invalid colors or widths make the indicator
fail validation and are skipped on load.

## Supported indicators

| Indicator | ID | Default | Placement | Output |
|---|---|---|---|---|
| Simple moving average | `sma` | 20 | overlay | close |
| Exponential moving average | `ema` | 21 | overlay | close |
| Weighted moving average | `wma` | 20 | overlay | close |
| Volume-weighted average price | `vwap` | — | overlay | typical price × volume |
| Bollinger Bands | `bollinger` | 20, 2σ | overlay | upper, middle, lower |
| Relative strength index | `rsi` | 14 | pane | 0–100 |
| MACD | `macd` | 12/26/9 | pane | MACD, signal, histogram |
| Average true range | `atr` | 14 | pane | true range |
| Volume moving average | `volume-ma` | 20 | pane | bar volume |
| Supertrend | <code>supertrend</code> | 14, 3.5 | overlay | ATR trail bands, flip markers |
| Ichimoku | <code>ichimoku</code> | 9/26/52, 26 | overlay | five lines, Kumo cloud, signals |
| Williams Vix Fix | <code>wvf</code> | 22, 20, 2σ | pane | signed exhaustion histogram |
| Ultimate | <code>ultimate</code> | suite | overlay | Supertrend + Ichimoku + confluence |

- **SMA/EMA/WMA** use the bar close. EMA seeds with the simple average of the
  first *period* values; WMA weights recent closes linearly.
- **VWAP** uses the typical price `(high + low + close) / 3` weighted by bar
  volume, and resets at midnight New York time, so each trading day starts a
  new session. With **Ext** enabled, pre-market and after-hours bars contribute
  to the same ET day.
- **RSI** uses Wilder smoothing and is drawn on a fixed 0–100 scale.
- **MACD** is the fast EMA minus the slow EMA, with an EMA signal line over the
  result and a histogram of the difference.
- **Bollinger Bands** use the population standard deviation of closes over the
  period, with configurable band width.
- **ATR** uses Wilder smoothing of true range. **Volume MA** averages bar
  volume over the period.

Warm-up bars return no value and are not drawn; the series resumes once enough
bars exist. Changing symbol, timeframe, or **Ext** recomputes from the displayed
bar set.

## Ultimate suite

![The Ultimate overlay and the WVF pane on the AAPL daily chart](ultimate.png)

The four Ultimate indicators are a native Rust port of the reference
<code>ULTIMATE_INDICATOR.pine</code> modules. They use the reference defaults
and share the same math:

- **Supertrend** trails the price with an ATR band (14 bars, 3.5 ATRs by
  default), flips the active band when price crosses it, and marks each flip.
  The period and multiplier are editable.
- **Ichimoku** uses Tenkan 9, Kijun 26, Senkou B 52, and a 26-bar displacement.
  Tenkan and Kijun crossings, plus Kumo twists, draw the signal triangles. The
  Kumo cloud fills between the displaced Senkou spans, and Chikou is drawn 26
  bars back.
- **Williams Vix Fix** hunts exhaustion bottoms and tops with a 22-bar lookback,
  a 20-bar 2σ band, and a 50-bar percentile threshold. Bottom pings point up
  and top pings point down, so the two histograms do not collide.
- **Ultimate** draws Supertrend, Ichimoku, the 200-bar bias EMA, and the
  confluence markers together. **Strict entries** adds the bias EMA, the
  entry quality legs (RSI divergence, short-RSI stretch, and the volume spike
  cap), and a 4-hour higher-timeframe gate to the ENTRY marker.

Marker shapes in Ultimate:

- **Triangles** — Supertrend and Ichimoku direction signals.
- **Yellow square** — the ALL confluence pill: price on the same side of the
  displaced Kumo, Supertrend, and a fresh side-matched WVF confirmation.
- **Cyan cross** — the ENTRY trigger bar.
- **Yellow circle / purple circle** — filtered or aggressive WVF reversals that
  are not already suppressed by a confluence or ENTRY bar.

The native port computes the cloud and spans on the loaded bars. It does not
draw a projection into blank future space, and it omits the Pine-only alert
conditions, bar colouring, the status table, and the divergence connector
lines. The reference alert rules stay in the source script used for the port;
use the chart markers for now.

The 4-hour gate resamples the loaded bars. On a chart at or above four hours
there is no higher timeframe to resample, so the gate is neutral and Strict
entries rely on the bias and quality legs alone.

## Script indicators

**Script** compiles a sandboxed Pine-like subset from the indicator editor.
Scripts can use price and volume series, arithmetic, series history, ternaries,
typed variables, `if` blocks, `var` state, reassignment, `switch`, and a fixed
set of technical functions, then draw up to 48 plots, markers, levels, or
fills. `plot()` accepts per-plot colors, widths, offsets, and
line/step/histogram/cross/circle styles. `plotshape()` adds circle, square,
triangle, or cross markers above or below price bars on overlays. `hline()`
draws solid, dashed, or dotted levels, and `fill()` shades a band between two
series. The optional
`indicator("Title", overlay=true|false)` call supplies the label and chooses
the price pane or a separate pane.

Scripts can declare up to 128 typed `input.int`, `input.float`, `input.bool`,
and `input.source` values. Each declaration adds a control under **Inputs** in
the editor, and the values are saved with the indicator. Missing values use
the script's defaults; unknown, mistyped, or out-of-range values are dropped
with a warning.

See [`docs/pine.md`](pine.md) for the language, function list, limits,
examples, and persistence format. Scripts are validated with line and column
errors and are read-only; they cannot fetch data or place orders.

## Panes and layout

- Native overlays (SMA, EMA, WMA, VWAP, Bollinger) and scripts with
  `overlay=true` share the price pane.
- RSI, MACD, ATR, Volume MA, and scripts with `overlay=false` each get a fixed
  stacked pane under the price and volume chart, in manager order.
- At most **four visible separate-pane indicators** are allowed. Hiding a pane
  frees its slot; overlays do not count against this limit.
- Up to **16 indicator instances** can be configured in total.
- Panes are fixed-height and never overlap; the price/volume area keeps a
  minimum height, and the time axis moves below the pane stack.
- The crosshair and session bands span every pane, and each pane draws its own
  legend with the current values.

## Live updates

Native incremental calculators keep the state before the latest bar, so a
forming bar can be replaced without recomputing the full series. Scripts are
compiled once per configuration and re-evaluated against the displayed bars
when the last bar changes. Live trades and REST reconciliation update candles
in place; the indicator cache detects whether the bar set was appended, its
last bar replaced, or rebuilt, and recomputes only what changed.

## Persistence

Indicators are stored in `ui.toml` as `[[indicators]]` tables, with optional
nested `[[indicators.plots]]` overrides:

```toml
[[indicators]]
id = "sma-20"
kind = "sma"
period = 20
width = 1.5
visible = true

[[indicators]]
id = "macd-12-26-9"
kind = "macd"
fast = 12
slow = 26
signal = 9
color = "#89b4fa"
width = 1.5
visible = true

[[indicators]]
id = "script"
kind = "script"
source = """
indicator("SMA trend", overlay=true)
length = input.int(20, title="Length", minval=2, maxval=500)
plot(sma(close, length), title="SMA")"""
overlay = true
label = "SMA trend"
color = "#2dd4bf"
width = 1.5
visible = true

[indicators.inputs]
length = 50
```

- `kind` selects the family or `script`; the remaining keys are that type's
  parameters.
- For scripts, `source` holds the text and `overlay` mirrors
  `indicator()`; `[indicators.inputs]` holds saved input values by variable
  name. See [`docs/pine.md`](pine.md).
- `label` is optional and defaults to the family name with its periods, or
  **Script** for a script without a title.
- `color` is optional; without it each instance follows the active theme's
  series color for its position.
- `id` is optional. Missing or duplicate IDs are replaced with a slug such as
  `rsi-14` or `rsi-14-2`, so saved instances stay addressable.
- Invalid entries (malformed parameters, out-of-range values, bad colors, too
  many panes, scripts that no longer compile) are skipped while loading, and a
  warning is logged. Unknown keys are ignored, and the rest of the list
  survives intact.
- Script input values that no longer match a declaration are removed with a
  warning when the script loads.
