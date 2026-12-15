# Pine-like scripts

AlpaCanvas can draw custom indicators from a small, sandboxed Pine-like
language. Scripts are compiled and evaluated in Rust against the bars already
loaded on the chart. They are read-only: there is no exchange access, no
order entry, no network, and no Python sidecar.

This is not a Pine Script interpreter. It is a deliberately small subset for
indicator math, with explicit validation errors when a script uses an
unsupported feature. Scripts evaluate bar by bar, so they can keep state with
`var`, branch with `if`, and choose values with `switch`. Besides plots and
levels, scripts can draw lines, labels, and boxes, and update them through
typed handles.

Scripts can declare typed `input.*` values — integers, numbers, booleans, and
price/volume sources — that appear as generated controls in the editor and are
saved with the indicator.

![SMA script on the price chart and RSI script in a separate pane](pine.png)

![Script editor with generated Length and Source inputs](pine-inputs.png)

![Styled script plots and a crossover marker](pine-styles.png)

![Bollinger band fill and RSI levels](pine-bands.png)

![Script-drawn range box, trend line, and label on a price chart](pine-drawings.png)

## Adding a script

Open the indicator manager with the chart-toolbar indicator button, choose
**Add indicator…**, and set **Type** to **Script**. The editor starts with:

```pine
indicator("SMA trend", overlay=true)
length = input.int(20, title="Length", minval=2, maxval=500)
plot(sma(close, length), title="SMA")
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
- A script must draw something. It may contain at most 48 series drawings —
  `plot()`, `plotshape()`, `hline()`, `fill()`, and `bgcolor()` combined —
  and up to 100 live `line.new()`, `label.new()`, and `box.new()` objects.
- Plot colors default to the instance color for the first plot and theme
  series colors after that. Each plot can override its color, width, and
  drawing style. The indicator-wide **Color** and **Width** controls still
  apply when a plot does not override them.
- Inputs declared with `input.*` appear under **Inputs** in the editor. See
  [Inputs](#inputs).

## Inputs

A script can declare up to **128** typed inputs. Each declaration is a direct
top-level assignment; putting an `input.*` call inside another expression is a
compile error.

```pine
indicator("Trend", overlay=true)
length = input.int(20, title="Length", minval=2, maxval=500)
scale = input.float(1.0, title="Scale", minval=0.1, maxval=5.0, step=0.1)
show = input.bool(true, title="Show")
src = input.source(close, title="Source")
plot(show ? sma(src, length) * scale : 0, title="Trend")
```

| Declaration | Value in expressions | Extra arguments |
|---|---|---|
| `input.int(defval, title=, minval=, maxval=, step=)` | Number series | Integer bounds and step |
| `input.float(defval, title=, minval=, maxval=, step=)` | Number series | Decimal bounds and step |
| `input.bool(defval, title=)` | `1` or `0` | None |
| `input.source(defval, title=)` | The selected series | None |

- The first positional argument is the default value and the second is the
  title. `defval`, `title`, `minval`, `maxval`, and `step` also work as
  named arguments.
- The title defaults to the variable name and is capped at 60 characters.
- `input.int` and `input.float` defaults must lie within `minval`/`maxval`
  when those are set. `step` must be positive. Bounds and steps are optional.
- `input.source` accepts `close`, `open`, `high`, `low`, `hl2`, `hlc3`,
  `ohlc4`, and `volume`.
- The variable becomes a normal series, so it can be passed to functions,
  compared, or combined with history.

The editor rebuilds its controls when the declarations change and keeps values
whose name and type still match. Each value is saved in `ui.toml` under
`[indicators.inputs]`, keyed by the variable name. Missing entries use the
default from the script. On startup, unknown names, wrong types, and values
outside the declared bounds are dropped with a warning, and the default is
used instead. Whole-number floats are accepted for integer inputs and integers
for float inputs when editing TOML by hand.

## Plot styles

`plot()` accepts optional `style`, `color`, `width`, and `offset`
arguments:

```pine
plot(fast, title="Fast", color=color.teal, width=2)
plot(slow, title="Slow", color=color.orange, style=plot.style_stepline)
plot(fast, title="Shifted", offset=1)
```

| Style | Result |
|---|---|
| `plot.style_line` | Connected line (default) |
| `plot.style_stepline` | Step line |
| `plot.style_histogram` | Columns from zero |
| `plot.style_cross` | Cross at each point |
| `plot.style_circles` | Filled circle at each point |

The named colors are `color.red`, `color.green`, `color.blue`,
`color.orange`, `color.yellow`, `color.purple`, `color.gray`,
`color.teal`, and `color.white`.

- `width` must be a constant from 0.5 to 4.0.
- `offset` must be a constant whole number from -500 to 500. Positive values
  move the line to later bars; negative values move it to earlier bars.
  Values shifted past either edge of the chart are dropped.
- Styles and colors are constants; they cannot be computed or read from
  inputs.
- Without `color`, the first plot uses the instance color and later plots use
  theme series colors.
- Without `style`, plots are plain lines.

## Levels

`hline()` draws a horizontal level at a constant price:

```pine
plot(rsi(close, 14))
hline(70, title="Overbought", color=color.red, style=hline.style_dashed)
hline(30, title="Oversold", color=color.green, style=hline.style_dashed)
```

- `price` must be a constant number; a leading minus is allowed.
- `style` is `hline.style_solid`, `hline.style_dashed`, or
  `hline.style_dotted`.
- `color` uses the same named palette as `plot()`, and `width` follows the
  same 0.5–4.0 range.
- Levels work in price overlays and separate panes. They do not add a numeric
  value to the chart legend.
- Levels share the four-drawing limit with plots, markers, and fills.

## Band fills

`fill()` shades the area between two series:

```pine
basis = sma(close, 20)
dev = 2 * stdev(close, 20)
upper = basis + dev
lower = basis - dev
plot(upper, color=color.blue)
plot(lower, color=color.blue)
plot(basis, color=color.gray)
fill(upper, lower, color=color.blue)
```

- The engine takes two series expressions, unlike Pine's plot references.
- `color` uses the named palette and is drawn with a fixed translucent alpha.
- Fills work in price overlays and separate panes. They do not add a numeric
  value to the chart legend.
- A fill counts as one drawing.

## Markers

`plotshape()` draws a marker when a condition is true:

```pine
fast = sma(close, 20)
slow = sma(close, 50)
plot(fast, title="Fast", color=color.teal)
plot(slow, title="Slow", color=color.orange)
plotshape(crossover(fast, slow), title="Cross up",
          style=shape.triangleup, location=location.belowbar,
          color=color.green)
```

- `plotshape()` is available on price overlays only. Using it with
  `overlay=false` is rejected at compile time.
- `style` is one of `shape.circle`, `shape.square`, `shape.triangleup`,
  `shape.triangledown`, or `shape.cross`.
- `location` is `location.abovebar` or `location.belowbar`.
- A marker is drawn when the condition is greater than zero and not `na`.
- `color` uses the same named palette as `plot()`.
- `offset` follows the same -500 to 500 range as `plot()`. A shifted marker
  anchors to the high or low of the bar where it is drawn.
- Markers do not add a numeric value to the chart legend.

## Background shading

![EMA with red and green background shading](pine-bgcolor.png)

`bgcolor()` paints a translucent band behind the price bars:

```pine
indicator("EMA reclaim", overlay=true)
ema = sma(close, 20)
plot(ema, title="EMA", color=color.teal)
bgcolor(close < ema, color=color.red)
```

- A boolean condition shades the full chart height wherever it is true.
- Any other series is treated as a price and shades from that price up to the
  top of the chart, so it works as a threshold highlight.
- `na` leaves the bar unshaded.
- `bgcolor()` is available on price overlays only, like `plotshape()`. Using
  it with `overlay=false` is rejected.
- `color` uses the same named palette as `plot()`. The band is always
  translucent, so it never hides candles or lines.
- `offset` follows the same -500 to 500 range as `plot()`.
- The band is drawn behind every other drawing and does not add a numeric
  value to the chart legend. It counts as one drawing.

## Drawing objects

Scripts can draw lines, labels, and boxes on top of the chart. Positions use a
bar index for x and a price for y, so the objects follow the bars when the
chart pans, zooms, or switches timeframe. Objects are created fresh on every
evaluation; they are chart overlays, not saved drawings.

```pine
indicator("Range markers", overlay=true)
upper = highest(high, 20)
lower = lowest(low, 20)
if barstate.islast
    box.new(bar_index - 20, upper, bar_index, lower,
            border_color=color.orange, border_style=line.style_dashed,
            bgcolor=color.new(color.orange, 88))
    line.new(bar_index - 20, close[20], bar_index, close,
             color=color.teal, width=2)
    label.new(bar_index, high, text="20-bar range",
              color=color.teal, style=label.style_label_up)
```

The example creates three objects on the last bar only. Without the
`barstate.islast` guard a new object would be created on every bar, which
quickly reaches the object limit.

| Call | Arguments |
|---|---|
| `line.new(x1, y1, x2, y2, color=, width=, style=)` | Two chart points |
| `label.new(x, y, text, color=, textcolor=, style=)` | One point and a string |
| `box.new(left, top, right, bottom, border_color=, border_width=, border_style=, bgcolor=)` | Two opposite corners |

- x values are whole bar indexes, for example `bar_index`, `bar_index - 20`,
  or `close`-independent constants. Values outside the visible window are
  clipped.
- y values are prices. `line.new()` and `label.new()` reject `na` points;
  `box.new()` needs all four coordinates.
- `color`, `textcolor`, `border_color`, and `bgcolor` accept the named
  palette, hex literals, and `color.new()` with transparency. Without a
  color, lines and label backgrounds use the indicator color.
- `width` and `border_width` are 0.5 to 4.0 and default to 1.0. Line and box
  border styles are `line.style_solid`, `line.style_dashed`, and
  `line.style_dotted`.
- Label styles are `label.style_none` (plain text), `label.style_label_up`,
  `label.style_label_down`, `label.style_label_left`,
  `label.style_label_right`, and `label.style_label_center`.
- Objects draw above plots and fills. Boxes sit behind lines, and labels sit
  on top. They are available on price overlays and in separate panes.

### Handles and updates

`line.new()`, `label.new()`, and `box.new()` return a handle that can be
stored in a typed variable: `line`, `label`, or `box`. The handle is a
reference to the object, so setters change the drawn object in place:

```pine
var line trend = na
if barstate.islast
    trend := line.new(bar_index - 20, close[20], bar_index, close)
    line.set_xy2(trend, bar_index + 1, close)
    line.set_color(trend, color.teal)
```

| Setter | Effect |
|---|---|
| `line.set_xy1(line, x, y)`, `line.set_xy2(line, x, y)` | Move an endpoint |
| `line.set_color(line, color)`, `line.set_width(line, width)`, `line.set_style(line, style)` | Restyle a line |
| `label.set_xy(label, x, y)`, `label.set_text(label, text)` | Move or retitle a label |
| `label.set_color(label, color)`, `label.set_textcolor(label, color)`, `label.set_style(label, style)` | Restyle a label |
| `box.set_left/right(box, x)`, `box.set_top/bottom(box, y)` | Move a box edge |
| `box.set_border_color(box, color)`, `box.set_bgcolor(box, color)`, `box.set_border_width(box, width)`, `box.set_border_style(box, style)` | Restyle a box |
| `line.delete(line)`, `label.delete(label)`, `box.delete(box)` | Remove an object |

Handles are values, not series properties: a deleted handle cannot be used
again, and passing `na` or the wrong handle type is a runtime error. Typed
declarations are checked like every other variable, so `line l = label.new(...)`
is rejected.

### Object limits

At most **100** lines, labels, and boxes may exist in one evaluation. The
limit counts live objects, so deleting old ones frees room. Objects are
re-created from scratch on every evaluation, which means a script that draws
one object per bar will hit the limit after 100 bars; guard creation with
`barstate.islast` or delete the previous handle. Source, operation, and
drawing limits still apply.

## Language

A script is a sequence of statements separated by newlines:

- `indicator("Title", overlay=true)` — optional, once per script.
- `plot()`, `plotshape()`, `hline()`, `fill()`, and `bgcolor()` —
  series drawings, described above.
- `line.new()`, `label.new()`, `box.new()`, their setters, and
  `line.delete()` / `label.delete()` / `box.delete()` — object drawings and
  updates. See [Drawing objects](#drawing-objects).
- `name = expression` — bind a value. A top-level name may be declared only
  once.
- `var name = expression` — declare state that is initialized on the first
  bar and keeps its value on later bars. Use `:=` to change it.
- `name := expression` — reassign a variable declared earlier.
- `if condition`, `else if condition`, and `else` — branch on a condition.
  The body is an indented block, and only the chosen branch is evaluated.
- `switch value` — choose one expression from an indented list of
  `case => value` arms, with an optional `=> value` default. Without a
  subject, the arms are boolean conditions.
- `bool`, `int`, `float`, `string`, `color`, `line`, `label`, and `box`
  may prefix a declaration, for example `float atr = ta.atr(14)` or
  `var line trend = na`. Values are checked against the annotation; `int`
  also requires a whole number, and drawing types only accept handles returned
  by `line.new()`, `label.new()`, or `box.new()`.
- `name = input.*(...)` — declare a typed input (see [Inputs](#inputs)).
- `plot(expression, title="Name", style=, color=, width=, offset=)` — draw
  one series. See [Plot styles](#plot-styles).
- `plotshape(condition, title="Name", style=, location=, color=, offset=)` —
  draw markers where the condition is true. See [Markers](#markers).
- `hline(price, title="Name", style=, color=, width=)` — draw a constant
  horizontal level. See [Levels](#levels).
- `fill(upper, lower, color=)` — shade the area between two series. See
  [Band fills](#band-fills).

`//` starts a comment that runs to the end of the line. Literals are decimal
numbers, `true`, `false`, `na`, strings in single or double quotes, and hex
colours such as `#ff0000` or `#ff000080`. Strings can be compared and used in
`switch` arms; plot series must be numeric.

An expression continues on the next line when the line ends with an operator
such as `and`, `?`, or `:`, or while inside parentheses or brackets. Block
bodies must be indented consistently; indentation that does not match an
enclosing block is a compile error. Statements can run inside a block,
including assignments, nested `if` statements, and drawing calls.

### Built-in series

| Name | Value |
|---|---|
| `open`, `high`, `low`, `close` | Bar fields |
| `volume` | Bar volume |
| `hl2` | `(high + low) / 2` |
| `hlc3` | `(high + low + close) / 3` |
| `ohlc4` | `(open + high + low + close) / 4` |
| `bar_index` | Zero-based index of the bar in the loaded chart |
| `barstate.islast` | `true` on the newest bar |
| `barstate.isfirst` | `true` on the oldest bar |
| `barstate.isnew` | `true` while evaluating a bar |

History uses a non-negative whole-number offset from 0 to 5000: `close[1]` is
the previous close, `close[5]` is five bars back, and values before the start
of the chart are `na`. A reassigned variable stores its final value for the
bar, so `x[1]` sees the value left by the previous bar's last `:=`.
`ta.tr` is the true range of the current bar and can also be indexed.

### Operators

- Arithmetic: `+`, `-`, `*`, `/`, `%`
- Comparison: `==`, `!=`, `<`, `<=`, `>`, `>=`
- Boolean: `and`, `or`, `not`
- Ternary: `condition ? when_true : when_false`

Comparisons produce booleans, which plot as `1` or `0`. `and` and `or`
short-circuit and use three-valued logic with `na`; arithmetic propagates
`na`; and the ternary yields `na` when its condition is `na`.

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
| `tr()` | True range for each bar, including gap extensions |
| `change(source, length=1)` | Difference from `length` bars ago |
| `stdev(source, length)` | Population standard deviation of the window |
| `barssince(condition)` | Bars since the condition was last true |
| `valuewhen(condition, source, occurrence=0)` | Source value at an earlier true condition |
| `rising(source, length)` | `1` when the source is above its value `length` bars ago |
| `falling(source, length)` | `1` when the source is below its value `length` bars ago |
| `crossover(a, b)` | `1` when `a` crosses above `b`, otherwise `0` |
| `crossunder(a, b)` | `1` when `a` crosses below `b`, otherwise `0` |
| `nz(source, replacement=0)` | `replacement` where `source` is `na` |
| `na(source)` | `1` where `source` is `na`, otherwise `0` |
| `abs`, `sqrt`, `log`, `round`, `floor`, `ceil` | Element-wise math |
| `min(a, b)`, `max(a, b)`, `pow(a, b)` | Element-wise math |

A `ta.` or `math.` prefix is accepted, so `ta.sma(close, 20)`,
`math.abs(x)`, and `ta.tr` work. Lengths must stay constant from bar to bar
(usually an `input.int` or a literal) and lie from 1 to 5000.

Warm-up bars produce `na` and are not drawn:

- `sma`, `wma`, `sum`, `highest`, and `lowest` need `length` values.
- `ema` and `rma` seed with the simple average of the first `length`
  values.
- `rsi` seeds after `length` price changes.
- `atr` needs the previous close and seeds after `length` true ranges.
- `tr` is `na` on the first bar, which has no previous close.
- `change` needs `length` prior bars.
- `stdev` needs `length` values and uses the population deviation.
- `barssince` is `na` until the first true condition, then counts from
  zero and resets on every true bar.
- `valuewhen` is `na` until the requested occurrence exists. The occurrence
  is a constant from 0 to 10.
- `rising` and `falling` produce `0` during warm-up or when either side is
  `na`.

### Examples

A two-line trend overlay:

```pine
indicator("SMA trend", overlay=true)
fast = sma(close, 20)
slow = sma(close, 50)
plot(fast, title="Fast")
plot(slow, title="Slow")
```

A separate RSI pane with levels:

```pine
indicator("RSI 14", overlay=false)
plot(rsi(close, 14))
hline(70, title="Overbought", color=color.red, style=hline.style_dashed)
hline(30, title="Oversold", color=color.green, style=hline.style_dashed)
```

Mark bars where price is above its 20-bar average:

```pine
indicator("Above SMA 20", overlay=false)
plot(close > sma(close, 20) ? 1 : 0)
```

A Bollinger band fill:

```pine
indicator("Bollinger bands", overlay=true)
basis = sma(close, 20)
dev = 2 * stdev(close, 20)
upper = basis + dev
lower = basis - dev
plot(upper, color=color.blue)
plot(lower, color=color.blue)
plot(basis, color=color.gray)
fill(upper, lower, color=color.blue)
```

A styled trend overlay with crossover markers:

```pine
indicator("Trend signals", overlay=true)
fast = sma(close, 20)
slow = sma(close, 50)
plot(fast, title="Fast", color=color.teal, width=2)
plot(slow, title="Slow", color=color.orange, style=plot.style_stepline)
plotshape(crossover(fast, slow), title="Cross up",
          style=shape.triangleup, location=location.belowbar,
          color=color.green)
```

## Limits and unsupported features

- Source is capped at **128 KiB**, **20,000 expression nodes**, and
  **50 million** approximate operations per evaluation. A script may declare
  at most **128 inputs**.
- A script may draw at most **48 plots, markers, levels, fills, and
  background bands combined**. The manager keeps at most 16 indicators and 4
  visible separate panes across native and script entries.
- Plot and marker offsets are limited to **-500 to 500** bars.
- There are no user-defined functions, loops, arrays, matrices, tables,
  polylines, `barcolor`, `input.string`, `input.color`, `input.timeframe`,
  `input.symbol`, `security()`, `request.*()`, strategies, alerts,
  `plotchar`, or recursion. `if` is a statement, not an expression, and
  `fill()` takes two series expressions rather than Pine plot handles.
- Line, label, and box coordinates use bar indexes rather than times. There is
  no `xloc.bar_time`, no `extend` option, and no drawing-object arrays.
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

- `source` stores the script text. `overlay` mirrors `indicator()`.
- `inputs` stores saved script input values by variable name. Missing values
  fall back to the defaults declared in `source`; stale or invalid values are
  dropped with a warning when the script loads.
- `label` is normally the `indicator()` title. If it is missing, startup
  restores the title from the source.
- Stored scripts are compiled when `ui.toml` loads. Entries that no longer
  compile are dropped with a warning, and the rest of the indicator list is
  kept.
- Editing a script recompiles it; the chart cache re-evaluates scripts when
  the symbol, timeframe, extended-hours setting, configuration, or latest bar
  changes.
- Drawing objects are not persisted. They are rebuilt from the script on every
  evaluation and disappear when the indicator is hidden, removed, or the chart
  changes symbol.

Pine Script is a trademark of TradingView. This engine is an independent,
unofficial subset and does not implement the Pine Script language.
