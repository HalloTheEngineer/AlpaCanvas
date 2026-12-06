# Pine-like scripts

AlpaCanvas can draw custom indicators from a small, sandboxed Pine-like
language. Scripts are compiled and evaluated in Rust against the bars already
loaded on the chart. They are read-only: there is no exchange access, no
order entry, no network, and no Python sidecar.

This is not a Pine Script interpreter. It is a deliberately small subset for
indicator math, with explicit validation errors when a script uses an
unsupported feature.

![SMA script on the price chart and RSI script in a separate pane](pine.png)

## Adding a script

Open the indicator manager with the chart-toolbar indicator button, choose
**Add indicator…**, and set **Type** to **Script**. The editor starts with:

```pine
indicator("SMA 20", overlay=true)
plot(sma(close, 20), title="SMA 20")
```

**Save** compiles the script and, when bars are loaded, evaluates it once
before accepting it. Compile and evaluation errors stay in the editor with a
1-based line and column, such as
`line 2:20: expected ')', found the end of the script`.

- The optional `indicator()` call names the indicator and chooses its
  placement. Without it, the label is **Script** and the placement is an
  overlay.
- `overlay=true` draws on the price pane. `overlay=false` uses a separate
  pane and counts toward the four-pane limit shared with RSI, MACD, ATR, and
  Volume MA.
- The indicator title is limited to 60 characters.
- A script must contain at least one and at most four `plot()` calls.
- Plot colors are automatic: the first plot uses the instance color, later
  plots use theme series colors. The indicator-wide **Color** and **Width**
  controls still apply.

## Language

A script is a sequence of statements separated by newlines:

- `indicator("Title", overlay=true)` — optional, once per script.
- `name = expression` — bind a series to a name. Each name may be assigned
  only once; reassignment with `:=` is rejected.
- `plot(expression, title="Name")` — draw one series. The optional title is
  for readability; the chart legend uses the indicator title.

`//` starts a comment that runs to the end of the line. Literals are decimal
numbers, `true`, `false`, `na`, and strings in titles. Strings cannot be used
as values.

### Built-in series

| Name | Value |
|---|---|
| `open`, `high`, `low`, `close` | Bar fields |
| `volume` | Bar volume |
| `hl2` | `(high + low) / 2` |
| `hlc3` | `(high + low + close) / 3` |
| `ohlc4` | `(open + high + low + close) / 4` |
| `bar_index` | Zero-based index of the bar in the loaded chart |

History uses a constant offset: `close[1]` is the previous close,
`close[5]` is five bars back, and values before the start of the chart are
`na`. The offset must be a non-negative constant.

### Operators

- Arithmetic: `+`, `-`, `*`, `/`, `%`
- Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`
- Boolean: `and`, `or`, `not`
- Ternary: `condition ? when_true : when_false`

Comparisons and booleans produce `1` or `0` series. A `na` input propagates
through the expression, and the ternary yields `na` when its condition is
`na`.

### Functions

| Function | Result |
|---|---|
| `sma(source, length)` | Simple moving average |
| `ema(source, length)` | Exponential moving average |
| `rma(source, length)` | Wilder moving average |
| `wma(source, length)` | Linearly weighted moving average |
| `rsi(source, length)` | Relative strength index, 0–100 |
| `highest(source, length)` | Highest value in the window |
| `lowest(source, length)` | Lowest value in the window |
| `sum(source, length)` | Sum of the window |
| `atr(length)` | Average true range from high, low, and close |
| `change(source, length=1)` | Difference from `length` bars ago |
| `crossover(a, b)` | `1` when `a` crosses above `b`, otherwise `0` |
| `crossunder(a, b)` | `1` when `a` crosses below `b`, otherwise `0` |
| `nz(source, replacement=0)` | `replacement` where `source` is `na` |
| `na(source)` | `1` where `source` is `na`, otherwise `0` |
| `abs`, `sqrt`, `log`, `round`, `floor`, `ceil` | Element-wise math |
| `min(a, b)`, `max(a, b)`, `pow(a, b)` | Element-wise math |

A `ta.` or `math.` prefix is accepted, so `ta.sma(close, 20)` and
`math.abs(x)` work. Lengths must be constants from 1 to 5000.

Warm-up bars produce `na` and are not drawn:

- `sma`, `wma`, `sum`, `highest`, and `lowest` need `length` values.
- `ema` and `rma` seed with the simple average of the first `length`
  values.
- `rsi` seeds after `length` price changes.
- `atr` needs the previous close and seeds after `length` true ranges.
- `change` needs `length` prior bars.

### Examples

A two-line trend overlay:

```pine
indicator("SMA trend", overlay=true)
fast = sma(close, 20)
slow = sma(close, 50)
plot(fast, title="Fast")
plot(slow, title="Slow")
```

A separate RSI pane:

```pine
indicator("RSI 14", overlay=false)
plot(rsi(close, 14))
```

Mark bars where price is above its 20-bar average:

```pine
indicator("Above SMA 20", overlay=false)
plot(close > sma(close, 20) ? 1 : 0)
```

## Limits and unsupported features

- Source is capped at **8 KiB**, **500 expression nodes**, and
  **50 million** approximate series operations per evaluation.
- A script may draw at most **4 plots**. The manager keeps at most 16
  indicators and 4 visible separate panes across native and script entries.
- There are no user-defined functions, loops, `if`/`var` statements,
  arrays, matrices, objects, tables, labels, lines, boxes, inputs,
  `security()`, `request.*()`, strategies, alerts, `plotshape`,
  `plotchar`, or recursion. Use a ternary instead of `if`.
- Scripts only see the chart's loaded bars. They cannot fetch other symbols or
  timeframes, read files, or persist state between evaluations.

Unsupported identifiers and functions are rejected with a diagnostic rather
than being silently ignored.

## Persistence

Scripts use the same `[[indicators]]` tables as native indicators:

```toml
[[indicators]]
id = "script"
kind = "script"
source = """
indicator("SMA 20", overlay=true)
plot(sma(close, 20), title="SMA 20")"""
overlay = true
label = "SMA 20"
color = "#2dd4bf"
width = 1.5
visible = true
```

- `source` stores the script text. `overlay` mirrors `indicator()`.
- `label` is normally the `indicator()` title. If it is missing, startup
  restores the title from the source.
- Stored scripts are compiled when `ui.toml` loads. Entries that no longer
  compile are dropped with a warning, and the rest of the indicator list is
  kept.
- Editing a script recompiles it; the chart cache re-evaluates scripts when
  the symbol, timeframe, extended-hours setting, configuration, or latest bar
  changes.

Pine Script is a trademark of TradingView. This engine is an independent,
unofficial subset and does not implement the Pine Script language.
