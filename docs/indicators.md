# Chart indicators

AlpaCanvas computes indicators in Rust from the bars the chart is currently
showing. Overlays are painted on the price pane; oscillators get their own
stacked panes below it. There is no Pine script or Python sidecar.

![Indicators on the AAPL 5-minute chart](indicators.png)

## Adding and managing

Open the manager with the indicator button in the chart toolbar (the bar-chart
icon, left of the timeframe buttons).

![Indicator manager with all nine families](indicators-manager.png)

Each row has a visibility checkbox, the indicator name, its `overlay` or
`pane` placement, **Edit**, move up/down, and delete. **Add indicator…** opens
the editor; **Done** closes the manager.

The editor exposes:

- **Type** — one of the nine families. Changing it resets the parameter fields
  to that family's defaults.
- **Period** — 2–500 bars.
- **MACD periods** — fast, slow, and signal; fast must be shorter than slow.
- **Deviations** — Bollinger width, 0.1–10.
- **Color** — stored per instance as `#rrggbb`.
- **Width** — 0.5–4 px.
- **Visible** — draw or hide this instance.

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

## Panes and layout

- Overlays (SMA, EMA, WMA, VWAP, Bollinger) share the price pane.
- RSI, MACD, ATR, and Volume MA each get a fixed stacked pane under the price
  and volume chart, in manager order.
- At most **four visible separate-pane indicators** are allowed. Hiding a pane
  frees its slot; overlays do not count against this limit.
- Up to **16 indicator instances** can be configured in total.
- Panes are fixed-height and never overlap; the price/volume area keeps a
  minimum height, and the time axis moves below the pane stack.
- The crosshair and session bands span every pane, and each pane draws its own
  legend with the current values.

## Live updates

Incremental calculators keep the state before the latest bar, so a forming bar
can be replaced without recomputing the full series. Live trades and REST
reconciliation update candles in place; the indicator cache detects whether the
bar set was appended, its last bar replaced, or rebuilt, and recomputes only
what changed.

## Persistence

Indicators are stored in `ui.toml` as `[[indicators]]` tables:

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
```

- `kind` selects the family; the remaining keys are that family's parameters.
- `label` is optional and defaults to the family name with its periods.
- `color` is optional; without it each instance follows the active theme's
  series color for its position.
- `id` is optional. Missing or duplicate IDs are replaced with a slug such as
  `rsi-14` or `rsi-14-2`, so saved instances stay addressable.
- Invalid entries (malformed parameters, out-of-range values, bad colors, too
  many panes) are skipped while loading, and a warning is logged. Unknown keys
  are ignored, and the rest of the list survives intact.
