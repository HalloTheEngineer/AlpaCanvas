# Chart navigation and measuring

The price chart and the equity chart share the same measure tool. The price
chart also supports zooming and panning. Technical indicators and their stacked
panes are covered in [`indicators.md`](indicators.md).

## Zoom and pan

- Scroll to zoom the time/X axis in or out. The bar under the pointer stays
  fixed, and the view eases into the new window instead of jumping. Zooming out
  may reveal blank space after the newest bar instead of sliding the anchor.
- Hold **Shift** while scrolling to pan horizontally along the time axis.
  Vertical wheel notches and horizontal trackpad swipes both work, and the
  visible bar count does not change.
- Hold **Ctrl** while scrolling over the chart for uniform XY zoom. The
  bar and price under the pointer are the anchors, and both gesture targets use
  the same effective factor. On macOS, **Cmd** is accepted alongside Ctrl. If
  **Auto** is on, the gesture visibly turns it off and updates the Auto toggle
  instead of silently ignoring the Y-axis intent.
- Hold **Alt** (**Option** on macOS) while scrolling for Y-only zoom, or scroll
  directly over the right-hand price axis. The visible bar count and offset do
  not change, so candle spacing stays fixed while candle heights scale. The
  price under the pointer stays anchored, repeated notches accumulate from the
  animation target, and Smooth zoom eases the range on both linear and
  logarithmic axes. These direct price gestures also turn Auto off visibly when
  necessary.
- Drag or Shift+wheel to pan through the loaded bars in any direction, without
  a hard stop in the blank space before the oldest bar or after the newest.
  Blank views keep their time and price scales, and **F** returns to the loaded
  bars. Older blank space requests available history; a view wholly beyond the
  newest bar does not. A quick horizontal flick coasts briefly after release.
- Press `F` to fit the loaded series within the 20–2,000-bar window limits.
  For fewer than 20 loaded bars, the remaining slots stay blank. This returns
  the view to the latest bars and refits the price range. The configured candle
  offset is included in the window so all loaded bars remain visible when the
  limit allows. If Auto is off, the fitted range becomes the new exact manual
  range. The view eases into the fit when animated fit is enabled. It does not
  start history paging.
- Wheel zoom has a 20-bar minimum (or the loaded count for short series) and
  a 2,000-bar maximum. Zoom-out may grow beyond the loaded count, revealing
  blank padding while the next history page is requested. If the provider has
  no older data, the padding remains so zoom-in and zoom-out stay reversible.
  Blank padding can appear before or after the loaded bars.
- Viewport (zoom offset, bar count, manual range) persists per tab
  in the workspace file, relative to the global candle offset. Global chart
  defaults (Auto, Log scale, candle offset) persist in `ui.toml`. Set the
  individual motion preferences in **Settings → Appearance → Motion**: smooth
  zoom, animated fit, pan momentum, auto-scale easing, page transitions,
  watchlist animations, hover transitions, and the series fade. Turning one off
  makes that action immediate; the others keep working. Watchlist motion is
  documented in [Watchlists](watchlists.md#sorting).

![Motion settings](motion.png)

### Candle offset

**Settings → Chart → Chart layout → Candle offset** sets how many blank slots
appear to the right of the latest bar. The default **0** preserves the original
right-edge position. Use the numeric field or its **− / +** buttons to enter
any non-negative integer; there is no configured maximum. Clicking elsewhere
in Settings removes the field's keyboard focus.

A value of **X** moves the latest candle and the entire price chart X slots to
the left. Indicators, volume, drawings, measuring, and every price presentation
share the same viewport, while the underlying bars remain unchanged. New bars
keep the latest candle at the same screen position. Changing X preserves each
tab's manual pan/zoom position relative to the new default.

Fit includes the X right-side slots in its visible window, up to the existing
20–2,000-bar limits. Out-of-view Replay entries use the same margin, visible
selections keep their window, and Exit restores the exact live view.

The global preference is stored as top-level `chart_candle_offset` in `ui.toml`:

```toml
chart_candle_offset = 10
```

Tab workspaces store offsets relative to this value, so changing it does not
discard manual positions.

![Latest candle offset ten slots to the left](candle-offset.png)

## History loading

The chart opens with a recent window: 260 bars for daily, weekly, and monthly
charts, and 300 for intraday. Older bars are fetched while you browse.

- Panning or zooming within about half a screen of the oldest loaded bar
  requests one more page, sized to twice the visible window (240 to 1,000
  bars). The request fires before the oldest bar reaches the left edge, so
  dragging feels continuous. A zoom-out that asks for the whole loaded series
  also requests a page immediately, which keeps a continued zoom growing.
- A page is prepended to the series. Because the view is measured back from the
  newest bar, the candles on screen stay exactly where they were and the newly
  loaded bars appear as you keep panning.
- At most 5,000 bars are kept per symbol and timeframe. Older bars are dropped
  first once the cap is reached.
- TradingView pages its chart history backwards; Alpaca is asked for a window
  that ends just before the oldest loaded bar. When a provider has no older
  data left, the series is marked exhausted and no further requests are made.
- Pan, zoom, and indicator warmup request history. A visible indicator keeps at
  least its lookback ahead of the viewport (for example 200 bars for a 200-period
  SMA), so the line exists at the left edge even when the chart opens away from
  the newest candle. Script indicators use a bounded 500-bar warmup. Pressing
  `F` to fit stays on the loaded series and does not start a chain of fetches.
- While a page is in flight, a small **Loading older bars** indicator and
  spinner appear at the left edge of the price plot. The chart is not blanked;
  the status line reports "history extended" when the page arrives.
- A periodic refresh merges the newest bars into the loaded series, so extended
  history survives the five-minute refresh and restarts from the disk cache.

## Bar Replay

Bar Replay rehearses historical chart analysis without exposing later bars. It
is read-only and does not simulate orders or change account data.

### Start and control replay

1. Click **Replay** in the row below the chart toolbar.
2. Click a loaded bar. That bar becomes the newest visible bar and replay starts
   paused. **Esc** cancels before a bar is chosen.
3. Use the replay row to step backward or forward, play/pause, change speed
   (**0.5×**, **1×**, **2×**, or **4×**), and **Exit**. Playback advances one bar
   per second at **1×** and pauses at either loaded-history boundary.

**Space** toggles playback and **Left**/**Right** step one bar while replay is
active. These bindings are remappable; outside replay they retain their normal
GTK behavior. **Esc** exits active replay before applying the usual clear
interaction behavior.

### Data and viewport isolation

- Entry snapshots the currently loaded display series, including the active
  extended-hours filter. Subsequent WebSocket trades, REST refreshes, and older
  history responses update the underlying live series but cannot mutate the
  snapshot.
- Candles, volume, native indicators, Pine-like scripts, drawings, measuring,
  crosshair values, and automatic price scaling use only bars through the
  cursor. Blank slots after the cursor do not expose extrapolated future times.
- Zoom, pan, **Auto**, manual price ranges, and logarithmic scaling continue to
  work. Older-history backfill is suspended during replay.
- The last-price line uses the cursor close. Live extended-price lines, candle
  countdowns, and current position/order levels are hidden. A **REPLAY · chart
  only** badge distinguishes the chart from the still-live watchlist, account,
  and alerts.
- **F5**, **Ctrl+R**, and toolbar refresh still rerender and fetch data, but do
  not change the replay cursor, snapshot, indicator output, or viewport.
- **Exit** restores the pre-replay offset, visible bar count, and manual price
  range using current live data. Changing symbol, timeframe, extended hours,
  market-data source, or tab exits replay; the destination keeps its own normal
  view.

Replay is session-only. Its cursor, snapshot, and temporary viewport are not
written to `workspace.toml`; tab persistence keeps the pre-replay live view.
The initial release uses the existing loaded-history limit (up to 5,000 bars per
symbol and timeframe), with no synchronized multi-chart replay or automatic
history expansion during playback.

## Volume Profile

Volume Profile is a read-only volume-at-price histogram on the right side of
the price plot. Open the **VP** toolbar popover to enable it and choose its
range, rows, value area, up/down split, opacity, and maximum width. It starts
disabled with 40 rows, a 70% value area, up/down colors, 75% opacity, and a
width of 20% of the price plot.

### Visible and fixed ranges

- **Visible Range** follows the rendered bar window, including partially
  visible edge bars, and the current rendered price bounds. Panning, zooming,
  manual or logarithmic price scaling, and display-series updates recalculate
  it. Volume outside explicit viewport price bounds is excluded, so its total
  can be lower than the selected bars' full volume.
- **Fixed Range** derives its price bounds from the selected bars' lows and
  highs. Choose **Choose fixed range** (or **Reselect fixed range**), then click
  two loaded bars in either order. Both endpoint bars are included. **Esc**
  cancels an incomplete selection. Dashed markers identify the two anchors.
- Fixed anchors are session-only. Changing symbol, timeframe, extended hours,
  feed/data source, or tab clears them without clearing the saved preferences.
  If Fixed Range remains selected, the chart asks for a new range instead of
  reusing anchors from another context.

The popover offers 12/24/40/60/80/120 rows, 50/68/70/80/90/95% value areas,
and 15/20/25/30% maximum widths. **POC** marks the point of control; **VAH**
and **VAL** mark the value-area high and low. Hovering over the price plot adds
the row's volume and percentage of profile volume to the OHLCV crosshair box,
with up/down volumes when the split is enabled.

### Calculation and data resolution

OHLCV bars do not record the prices at which each individual trade occurred.
AlpaCanvas therefore approximates volume at price by allocating each bar's
volume proportionally to its overlap with every price row intersecting that
bar's high–low range. A bar with `close >= open` contributes to up volume;
otherwise it contributes to down volume. Tick history and automatic
lower-timeframe reconstruction are out of scope, so the histogram is an
allocation estimate, not exact executed volume at each price.

The POC is the row with the greatest allocated volume; ties choose the lower
price row. The value area starts at the POC and repeatedly adds the adjacent
lower or upper row with more volume until the requested percentage is covered.
Equal-volume expansion ties choose the upper row. Empty or zero-volume input
produces no profile, and a zero-width price range collapses to one row.

Preferences persist in `ui.toml` under `[chart_style.volume_profile]`;
fixed anchors and incomplete selections never persist to `ui.toml` or
`workspace.toml`.

### Volume Profile during Bar Replay

Visible Range uses only replay's display prefix, so raw live updates and
refreshes cannot introduce later volume. A fixed range whose inclusive end is
after the replay cursor is hidden in full and labeled **VP · OUTSIDE REPLAY**;
it is not silently clipped to the cursor. It reappears when the cursor reaches
its end bar. Fixed-range calculations otherwise remain independent of panning
and zooming.

## Price scaling

- **Auto** is enabled by default. The Y axis fits the visible candles,
  including overlay indicators such as Ichimoku clouds and bands, so a series
  that reaches past the candles is never cut off at the pane edge.
- Turn on **Logarithmic price scale** in **Settings → Chart → Price scale** to
  space prices by percentage change instead of dollars. Ticks follow 1-2-5 decades, axis
  drags and free zoom are geometric, and the setting is saved in `ui.toml`.
  A range that touches zero or a negative price falls back to linear.
- Click **Auto** to turn automatic Y scaling off. This captures the current
  range once. Later X-only zoom and horizontal pan leave that exact range
  unchanged; turning Auto back on resumes continuous fitting. **Auto-scale
  easing** applies only while Auto is on.
- Drag the chart in any direction: horizontal movement pans time (including
  past the data) and vertical movement pans the price range. A vertical drag
  while Auto is on freezes the current range and turns Auto off. The pointer
  stays a crosshair over the plot in both Auto and manual modes; it becomes a
  horizontal resize cursor only over the price axis and a move cursor over a
  drawing handle.
- With Auto off, drag the right-hand price axis vertically to stretch or
  compress the Y scale around the dragged price. Scrolling over that axis zooms
  Y only. Manual ranges are always exact: candles and indicators may leave the
  pane, and later X-only gestures never widen the range to contain them.
- Vertical drags, right-axis stretches, Y-only wheel zoom, and Ctrl zoom all
  use that same exact manual range without a distance limit. If the series
  leaves the pane completely, a floating **Reset view (F)** button appears.
  Turn Auto back on or press `F` or the button to refit.
- Scroll and drag still control X zoom and pan. With Auto off they never
  change the manual Y range; with Auto on the Y axis follows the visible data.
- Hovering the empty space before the first bar or past the newest one still
  snaps a crosshair to that slot and labels its extrapolated time. The OHLC
  readout appears once a bar exists in that slot.
- `F` refits the loaded series. In manual mode it stores the fresh fitted Y
  range as the new exact manual range.
- Changing symbol or timeframe also captures a fresh fitted range in manual
  mode instead of silently returning to automatic scaling.
- Auto and Log scale are stored in `ui.toml`; viewport state is saved with the
  chart tab in the workspace file.

## Candle rollover

The y-axis price tag shows a second line with the time remaining in the current
candle, for example `10h 22m left`. The countdown updates every second even
when no trade arrives.

- Crypto `1D`, `1W`, and `1M` candles roll at UTC midnight, Monday 00:00 UTC,
  and the first of the month at 00:00 UTC. This matches Alpaca's crypto bar
  timestamps, so live BTC/USD trades stay inside the current daily candle.
- Equity `1D` candles count down to the regular close: 16:00 ET, or 13:00 ET
  on a scheduled early-close day. After the close, or over a weekend or holiday,
  the countdown targets the next trading day's close.
- Intraday timeframes count down to the next 1m, 5m, 15m, 30m, 1h, or 4h
  boundary.

## Extended hours

- **Ext** in the chart toolbar shows or hides pre-market and after-hours bars on
  intraday timeframes.
- During pre-market or after-hours, if **Ext** is off (or the chart is on 1D),
  a dashed line marks the live quote price using the session color, so the
  current pre/post price is still visible when those bars are hidden. The
  session comes from the exchange calendar, so the line also appears when
  quotes come from TradingView, which does not report a last-close date. The
  line belongs to the newest bar of the series, not the right edge of the
  window, so scrolling back over older candles does not move it to their close.
- A second muted **CLOSE** line marks the newest chart bar's close, even when
  that bar is outside the visible window. It stays fixed while the live
  extended line moves and remains visible after the extended session ends, when
  the extended line freezes at its final price. When both prices are equal only
  one line is drawn.
- With TradingView quotes the line, its tag, and the watchlist row use the
  extended last trade (`rtc`) rather than the regular-session close, and the
  after-hours bracket is measured from the regular close.
- Pre-market (04:00–09:30 ET) and after-hours (16:00–20:00 ET, or
  13:00–17:00 ET on early-close days) are shaded and their candles and volume
  are dimmed.
- Session boundaries and new trading days get separators and labels
  (`PRE`, `OPEN`, `POST`, and the date).
- Bars remain equally spaced by index, so overnight and weekend gaps stay
  compressed. The separation is shown by the session markers instead.
- Intraday time-grid lines snap to round clock intervals (for example 10:00,
  11:00, or 10:30) rather than an arbitrary number of bars. A line sits on the
  boundary where its bar starts, the same position as a session or day-break
  marker, so the grid and the breaks line up.
- On 1-hour and 4-hour charts the clock phase comes from the session open, so
  the grid starts at 09:30 (or 04:00 with extended hours) and a line lands on
  every daily break even when the view starts mid-session.
- Ext is enabled by default and persisted in `ui.toml`.
- Session classification uses New York local time, weekdays, DST, recurring
  NYSE holidays, and scheduled early closes. On early-close days, regular
  trading ends at 13:00 ET and after-hours ends at 17:00 ET.
- The calendar covers recurring NYSE holidays — including Juneteenth from 2022
  — and the scheduled early closes on July 3, the day after Thanksgiving, and
  Christmas Eve. Unscheduled closures such as national days of mourning are
  not represented.
- Alpaca intraday bars include pre-market and after-hours trades for the IEX
  and SIP feeds, so the toggle filters what is drawn rather than what is
  fetched.
- This setting is separate from the equity-history **Extended hours** option,
  which controls `intraday_reporting=extended_hours` for account equity data.

## Chart style

Settings (gear icon) → **Chart** controls how the price chart is drawn. Style
options are persisted in `ui.toml` under `[chart_style]`. The separate candle
offset preference uses top-level `chart_candle_offset` as described above.

![Hollow candles, a dashed grid, and dimmed volume](chart-style.png)

- **Chart style** — **Filled candles**, **Hollow candles**, **OHLC bars**,
  **Heikin Ashi**, **Line**, or **Area**. Hollow falls back to filled when a
  body is narrower than 2 px. Line and area use raw closes; Heikin Ashi uses
  the derived OHLC series below.
- **Series width** — 1, 2, or 3 px for wicks, OHLC bars, and line/area strokes.
- **Grid** — **Solid**, **Dashed**, or **Dotted** price and time lines. Session
  and day separators stay solid.
- **Volume** — bars anchored to the bottom of the full-height price canvas,
  with no pane background or separator. Price series, indicators, and drawings
  remain fully visible behind them. The strip shares the price canvas hit
  region, so the crosshair, measuring, dragging, and wheel gestures work there
  too. Turning volume off hides the bars without changing the price scale.
  Colors come from the theme's volume tokens.
- **Volume opacity** — 25, 50, 75, or 100% scaling for the volume bars.
  Extended-hours volume keeps its stronger dimming.
- **Extended-hours dimming** — 15, 30, 45, or 55% opacity for pre- and
  post-market candles or line/area segments when **Ext** is on. The default 45%
  matches earlier releases.

```toml
[chart_style]
candle = "hollow"
wick_width = 2
grid = "dashed"
volume = true
volume_opacity = 75
extended_opacity = 45
```

`candle` accepts `filled`, `hollow`, `bars`, `heikin-ashi`, `line`, or `area`;
`grid` accepts `solid`, `dashed`, or `dotted`. Unknown names and out-of-range
numbers fall back to the defaults instead of discarding the rest of `ui.toml`.
The field name remains `candle` for configuration compatibility.

### Heikin Ashi

Heikin Ashi is a presentation transform, not a replacement for the analytical
bar series. For each raw bar, HA close is `(open + high + low + close) / 4`.
The first HA open is `(open + close) / 2`; every later HA open averages the
previous HA open and close. HA high and low include the raw extremes plus the
derived HA open and close.

The transform runs across the full loaded display prefix before viewport
slicing, so panning does not reseed it and replay prefixes match a truncated
live series. Live updates recompute changed content without altering earlier
prefix values. Auto-scaling uses rendered HA bounds plus raw indicator overlays;
manual and logarithmic ranges keep their existing exact behavior.

Indicators, Pine-like scripts, volume bars and direction, Volume Profile, and
last-price lines continue using raw data. The crosshair shows an **HA** OHLC
line and a **RAW** OHLCV line together. Fixed Volume Profile results therefore
stay identical across styles; Visible Range still follows the rendered price
bounds and can clip differently when those bounds change.

![Heikin Ashi candles with raw indicators and dual HA/raw crosshair values](heikin-ashi.png)

### Line and area

Line and area connect raw close points without connecting blank padding. Their
auto-scale bounds retain raw highs and lows plus indicator overlays. Area fills
to the lower viewport price bound, not zero, so ordinary price variation stays
visible and logarithmic/manual scales retain their meaning. A single visible
close renders as a dot. Extended-hours segments use the existing dimming
preference, and the crosshair retains raw OHLCV.

![Raw-close line chart](line-chart.png)

![Raw-close area chart with a viewport baseline](area-chart.png)

## Measure

- **Shift-click** on the price or equity chart to set the start point.
- Move the pointer to preview the measurement.
- **Click** again to lock the end point.
- **Esc** clears the measurement. A plain click after a locked measurement
  also clears it. Shift-click starts a new measurement.
- Switching symbol, timeframe, range, or view clears the measurement.

The overlay shows:

- price change in dollars
- percentage change from the start point
- start and end values
- number of bars in the selected range
- elapsed wall-clock time

The x position snaps to the nearest bar or equity point. The y position uses
the pointer price, so the measurement can start and end between bar closes.

Measurements are ephemeral. They are not persisted and are not written to the
equity cache. If one endpoint scrolls out of view, the overlay is hidden until
both endpoints are visible again.

The price chart hint shows the current shortcuts. The same shortcuts apply
while the asset-search modal is closed.

## Position and order levels

The **Positions** toggle in the price toolbar draws levels for the selected
symbol:

- average entry price, labelled `LONG` or `SHORT` with quantity
- stop prices from open stop and stop-limit orders
- limit prices from open limit and stop-limit orders

Levels are drawn only when the price is inside the visible chart range. The
toggle is session-only and starts enabled.

## Drawings

The price chart supports persistent drawings. Open the **Draw** menu in the
price toolbar, or use the keyboard:

![Draw menu with selected-drawing style controls](draw-style.png)

| Key | Tool |
|---|---|
| `D` | Open the Draw menu |
| `V` | Select |
| `H` | Horizontal line |
| `T` | Trendline |
| `R` | Rectangle |
| `B` | Fibonacci retracement |

- **Horizontal line**: click once to place it.
- **Trendline, rectangle, Fibonacci**: click once for the start and again for
  the end.
- Hold **Shift** while clicking to snap the price to the nearest OHLC value.
- **Esc** cancels a draft, clears a measurement, or clears the selection.
- With **Select** active, drag the body to move a drawing, or drag an
  endpoint/corner handle to resize it. Rectangles expose four corner handles;
  trendlines and Fibonacci drawings expose both endpoints.
- Drawings may extend into the volume overlay, and their handles can be
  grabbed there. This also works on a logarithmic price axis.
- **Delete** removes the selected drawing.
- **Ctrl+Z** undoes; **Ctrl+Shift+Z** or **Ctrl+Y** redoes.
- **Clear all** in the Draw menu removes every drawing for the current chart.
- Select a drawing, open the Draw menu, and use **Selected style** to set its
  color, line width, or dashed line. Style changes are undoable.
- **Esc** cancels a draft or measurement, clears the selection, and returns to
  the Select tool when a drawing tool is active.

![Centered asset search with category filters and rich results](asset-search.png)

The compact top-bar **Search** button (with its `/` hint), `Ctrl+F`, or `/`
opens a centered modal with its own input and supported category filters: All,
Stocks, Crypto, and Funds when TradingView provider metadata is available.
Results include the ticker, full name, kind, exchange, provider, and a cached
logo or monogram.
Alpaca searches active US-equity and crypto assets, ranking watchlist matches
first; TradingView supports stocks/DRs, funds, and crypto/spot assets while
omitting unsupported classes. Duplicate chart destinations are deduplicated,
category filtering happens before the 50-result cap, and the Alpaca asset list
is cached for 24 hours with a small built-in fallback.

With `ALPA_WEBULL=history`, the chart falls back to Webull daily or weekly
guest bars when the selected provider returns no usable series for **1D** or
**1W**. The status line names it with the interval's actual coverage, for
example `120 bars · Jun 10 2025 – Dec 23 2026 · Webull fallback · updated
11:38 ET`. A fallback series is display-only and fully separate: live trades
and bars from the primary provider are not merged into it, an older-history
page is dropped instead of extending it, it never changes the watchlist price,
and indicators are not computed on it. When the primary provider recovers, its
complete series replaces the fallback in one step and indicators return. An
empty primary response leaves an already displayed fallback on screen while
the app checks for updated history.

A fallback answer that has become stale is discarded rather than applied. That
covers the answer to a request that started while the chart was still empty but
lands after the primary series has arrived — applying it would replace a full
series and switch indicators off — and an answer whose newest candle is older
than the fallback already on screen. A fallback for the same session is still
applied, because today's close moves during the session.

Providers re-adjust history after a split. When a refresh prices the same
sessions on another scale (a consistent move beyond 2% across the overlapping
completed bars), the cached series is dropped instead of merged, so indicators
never read a phantom jump from pre-split and post-split bars sitting side by
side. A dividend-sized correction stays a normal merge.

A provider that answers with no bars is remembered as having no series, not as
having an empty one: an empty answer is never served from the in-memory or disk
cache, so revisiting a timeframe still asks again and can still find the
fallback instead of leaving the chart blank.

Symbols are not unique across venues: Webull lists the same ticker on more than
one exchange. The chart therefore remembers the exact listing the visible series
belongs to, and the status line reports it alongside the symbol. Activating that
symbol again from a different venue is a series change, not a repeat selection:
the app clears its in-memory bars on every interval, even if another ticker was
open in between, and replaces the live streams. Webull's disk cache keeps
guest history separate by listing and interval. The listing also travels with
the response, so pending history from the previous venue cannot be shown or
cached as the new listing's history.

Changing a symbol, listing, or timeframe cancels pending fallback history and
chart marker reads. A quick switch away and back starts a new selection, so a
response for the earlier selection cannot replace its chart. Empty answers are
never displayed as a series. Daily and weekly Webull bars are split-adjusted (checked
around NVDA's 10:1 and TSLA's 3:1 splits); early closes, daylight-saving
boundaries, and missing bars still need their own check, so fallback bars stay
out of returns, Forecast, and calibration. The command-line view is `alpa
webull bars`. See [the Webull guide](webull.md) for the source and its
the attribution that its permission rests on. With the guest capability off, the same markers come from
Finnhub earnings dates and Alpaca corporate actions, and the marker tooltip
names the calendars that answered.

## Earnings and corporate-action markers

With `ALPA_WEBULL=earnings`, the **1D** and **1W** charts mark reported and
scheduled earnings, dividend ex-dates, and splits. Each marker is a dashed
vertical line on the bar whose exchange-local date carries the event:

| Marker | Label | Colour | Hover detail |
|---|---|---|---|
| Earnings | `Q3` | accent when reported, warning while scheduled | fiscal quarter, state, actual EPS when reported |
| Dividend | `D` | session-post blue | cash per share and currency, ex-date, pay date |
| Split | `10:1` | accent-bright | ratio, ex-date, announcement date |

![A split badge and its details on the chart](chart-event-badge.png)

Each marker also gets a badge at the foot of its line, just above the time
axis: a dark disc with a coloured ring and **E**, **D**, or **S**. Click a badge
to open that event's figures in a small popover, including the reported EPS, the
cash per share, or the split ratio, plus the observation time. Badges are drawn
above the volume columns, and a badge whose events fall within one weekly candle
or too close together at the current zoom carries all of them: a `+` disc opens
one entry per event, so no event becomes unreachable. Badges follow the same
listing, timeframe, and display-only rules as the lines beneath them.

Hovering a marked bar adds that line to the crosshair box together with the
date and how long ago the calendar was fetched. Markers describe the listing the
chart is showing: each cached calendar remembers the Webull ticker it was
fetched for, is dropped when another venue is selected for the same symbol, and
a response that arrives after such a switch is discarded rather than shown.
Weekly charts place a marker in its own exchange-local week, so a Monday or a
Friday bar stamp both work and a week with no bar gets no marker instead of
borrowing a neighbouring candle. A rescheduled quarter moves to
its new date instead of leaving a second marker, and an event with no session
on its date (for example a weekend) gets no marker rather than being attached
to the latest candle. Intraday timeframes have no markers. Markers are
display-only: they never change scores, signals, or fair value, and each marker
kind shows only its own figures, so a split never shows an EPS and a dividend
never shows a ratio.

The marker calendar is a single request per symbol: earnings, dividends, and
splits are fetched together and cached for six hours, and the cache keeps the
oldest served fetch time. If one guest route fails the other markers still
appear; only when both fail is the error recorded and retried after fifteen
minutes.

With `ALPA_WEBULL=on` (or `ALPA_WEBULL=search`), Webull also contributes US
listings that the local asset list does not know about. The provider name and
exchange appear on each row, and a hit already present locally is skipped, so
local ranking is never reordered. Only U.S. listings are offered because
selecting a result opens a chart that other providers must resolve; share-class
separators match Webull's spacing, so `BRK.B` and `BRK B` find the same
listing. The guest search runs after a short debounce and never blocks typing:
a slow or failed request leaves the local results untouched.

Press Enter or click a result to load it on the current Chart. Middle-click
opens a new Chart tab. Up/Down wrap and scroll through results immediately,
while wheel and trackpad movement ease through the result list. Clear empties
only the query, and Escape or an outside click closes the modal and restores
focus. Search never changes a watchlist; use the **+** button on a list to
append the current chart symbol.

Ticker logos in asset search, the watchlist, positions, and orders come from
Elbstream. See [`docs/logos.md`](logos.md).

Drawings are stored per symbol and timeframe in
`~/.config/alpa/drawings.toml` (or under `ALPA_CONFIG_DIR`).
The file is owner-only (`0600`) and versioned. At most 500 drawings are kept
per chart and 128 charts are loaded.

Trendlines, rectangles, and Fibonacci drawings need both endpoints in the
visible chart, including the blank space before the oldest bar or after the
newest one. Blank-slot endpoints use a time extrapolated from the nearest bar,
so they stay anchored as new bars arrive. Horizontal lines render across the
plot whenever their price is in the visible range. Drawings are currently
available on the price chart, not the equity chart.
