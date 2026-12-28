# Watchlists

Watchlists live in the right-hand pane. The pane starts collapsed; click a
color-coded watchlist entry in the right rail to open it. In the Classic look
the header reads `Watchlists - <name>`; in the TradingView-style look it shows
a `● <name> ▾` picker instead. The pane shows only the selected list's symbols.
See [`docs/layout.md`](layout.md) for pane resizing and window chrome.

## Selecting and managing lists

![The TradingView-style watchlist picker](watchlist-selector.png)

- Color-coded watchlist entries select a list. In the Classic look they sit in
  the right rail: clicking an entry opens the pane, and clicking the selected
  entry again closes it. In the TradingView-style look the header picker opens a
  menu with the same entries, the active list on a neutral selection band
  with a check. Hover the closed picker and scroll down/up to select the
  next/previous list, wrapping at either end, without opening the menu. The
  label and color dot preview the accumulated choice immediately; the rows and
  saved choice commit after a 150 ms pause. Mouse or keyboard input cancels the
  pending preview. A committed change of page uses a 160 ms slide when
  **Watchlist animations** and GTK's system animation setting are both enabled;
  rapid choices retarget the running transition. Initial restoration,
  same-list selections, rejected open-menu scrolling, and active drags do not
  animate. Switching lists preserves the chart symbol and row selection and
  does not force a quote refresh because symbols in every list remain
  subscribed.
- In the TradingView-style picker, drag one watchlist entry onto another.
  Dropping in the target's upper or lower half inserts before or after it, with
  a drop indicator showing the insertion side. The saved order controls picker
  scrolling and the Classic rail. Selection stays on the same list during
  reordering and is restored by name after restart.
- Right-click an entry to **Rename** or **Delete** the list.
- The **+** at the bottom of the Classic rail, or the **New watchlist** row at
  the bottom of the TradingView-style picker menu, creates a new watchlist.
  Names must be non-empty, at most 40 characters, and unique ignoring case.
- Deleting the last remaining list creates a fresh empty list named **Main**.

## Adding and removing symbols

- Click a row to show that symbol on a Chart. Middle-click to open a separate
  Chart tab and leave the source tab open.
- Use the **+** in the pane header to append the symbol currently shown on the
  chart to the selected list. If the list already contains it, the status bar
  says so and nothing changes.
- Drag rows within a list to reorder them. Ending a drag while a sorted field
  is active returns the global setting to **Manual order**; a successful
  reorder also updates that list's saved manual order.
- Press **Delete** while a row is focused, or right-click a row and choose
  **Remove**, to remove it from that list only. A symbol can appear in several
  lists.
- Symbol search loads the chart and never changes a watchlist. Middle-click a
  result to open a separate Chart tab.
- Crypto pairs use Alpaca's slash form, for example `BTC/USD`. Legacy
  `BTC-USD` entries are converted when the watchlist is loaded.

## Rows and columns

![A watchlist with round logos and the Symbol/Last/Chg%/Ext header](watchlist-columns.png)

Both looks use the same compact, single-line watchlist. Each row shows a round
logo, the symbol, the last price, the daily change, the extended-hours change,
and the next scheduled earnings date. Rows are about 30 px tall, and a single
header strip sits above the list:

| Column | Meaning |
|---|---|
| **Symbol** | Ticker with a 16 px round logo. Always shown, always first |
| **Last** | Latest price, using the extended-hours quote when one is active |
| **Chg%** | Daily percentage move |
| **Ext** | Extended-hours percentage move, blank outside after-hours trading |
| **Next** | Next scheduled earnings date, blank when the provider has none |
| **Vol** | Volume in today's session |
| **Avg** | Average volume over ten sessions |
| **RVOL** | Today's volume against its ten-day average |
| **Cap** | Market capitalisation |

The header is drawn once per pane, not per list, so switching lists keeps the
columns aligned. It stays visible while the list scrolls.

The first five columns are the default. The four market columns read the
watchlist metric snapshot, which is fetched while one of them is visible, and a
missing value stays an em dash. **Next** is the nearest report still ahead of you.
The date decides what is upcoming, not the figures: a provider can attach a
placeholder actual to a quarter it has not reported, and treating that as
history used to hide whole quarters. It reads the Finnhub earnings calendar with
the Screener key, or the anonymous Webull calendar when `ALPA_WEBULL=earnings`
or `on` is set. The column is always offered; a row with no scheduled report
shows an em dash, and the tooltip names the provider that supplied the date.

The header also has a **Copy summary** button: it builds a text block for the
list on screen. See [the summary guide](summary.md) for the fields and their
sources.

### Configuring columns

**Right-click any header** to open the column menu. Every optional column has a
checkbox; unchecking **Chg%**, for example, removes it from the header and
every row without rebuilding them, so prices and flashes are untouched.
**Symbol** is pinned: it has no checkbox and cannot be moved or hidden. The
menu also moves the column that was right-clicked with the **Move** arrows and
offers **Reset columns** to return to the built-in five.

![The watchlist column menu](watchlist-column-menu.png)

**Drag a header** to reorder it. The closest divider is highlighted when the
pointer is near one; dragging there resizes instead. A drag on a heading shows
a vertical insertion marker and drops the column where it is released. Header
and rows always move together.

### Resizing columns

**Symbol** is left-aligned and sized to the longest symbol text in the visible
watchlist, including the header and the current font and UI scale. Full symbol
text is reserved before **Last** receives flexible space, so available room is
not lost to an ellipsis. **Last** absorbs the remaining spare width; the other
columns have fixed widths and right-aligned content. There is no trailing slack
or gap between numeric columns.

Hovering anywhere in the column header shows the draggable lines at every
boundary except **Symbol | first column**, which is deliberately not a handle.
The nearest line is highlighted, and the active line stays visible while
dragging. The lines hide when the pointer leaves the header.

- Each boundary resizes the adjacent pair: dragging right widens the left
  column and narrows the right one by the same amount.
- **Last** uses its actual flexible allocation, so a wide pane does not cause a
  jump or prevent reversing the drag.
- The right edge of the rightmost column is the pane edge, not a resize handle.

The header and every visible row resize together with identical column bounds.
**Last** has a 56 px minimum. Its saved preference is clamped to 56–160 px, but
its actual flexible allocation can exceed 160 px when the pane has spare width.
Every other column stops at its 42–160 px limits. Numeric preferences are
written to `ui.toml` when you release the drag:

```toml
[watch_columns]
last = 54
chg = 44
ext = 44
earn = 52
volume = 52
average_volume = 50
relative_volume = 42
market_cap = 52
```

These are the defaults. Visibility and order are saved in the same table, and
each key is omitted while it holds its default:

```toml
[watch_columns]
order = ["volume", "last", "change", "extended", "earnings"]
hidden = ["change", "market_cap"]
```

`order` lists the optional columns left to right; a column missing from it is
appended after the listed ones in its built-in order, so a file written before
a column existed still opens with every column available. `hidden` names the columns to leave out. Hidden
columns keep their place in the order, so re-showing one returns it to the same
spot. Out-of-range widths are clamped on load, unknown names are ignored, and
older configs may still contain a `symbol` width entry, which is accepted but
not written back.

The columns always fit side by side: the pane's minimum width is the sum of the
shown columns at their saved widths, so widening the drawer gives spare room to
**Last** and narrowing it stops at the compact width instead of clipping a
value. There is no horizontal scrollbar. With the built-in five columns that
minimum is about 260 px; showing all nine columns raises it to about 460 px,
and the headings shorten to **Vol**, **Avg**, **RVOL**, and **Cap** to keep
that figure small. Full names and meanings stay in the header tooltips and the menu.

![All nine columns fitting in one row](watchlist-all-columns.png)

## Sorting

![Watchlist sorting gear popover](watchlist-sorting.png)

The gear beside **+** opens a small **Watchlist sorting** popover. It sorts
**every watchlist** with one global field and direction while keeping the pane
header compact. The gear is highlighted for non-Manual sorting, and its tooltip
shows the current field, direction, and status. **Manual order** is the default
and preserves existing behavior. Click the compact **DESC**/**ASC** toggle in
the popover to change direction; it is disabled in Manual mode. Escape or an
outside click closes the popover. Sorting changes only the displayed rows, not the saved symbol
arrays, and row selection, removal, quote flashes, and chart activation continue
to work on the same row widgets. Explicit field and ASC/DESC changes apply the
new model order immediately, then ease visible rows from their old positions for
120 ms. Larger reshuffles add bounded stagger of up to 60 ms; direct pair swaps
have none. Live-quote updates and arriving metric snapshots use the same effect
only when they actually change sorted positions. Only the mapped list is drawn
in motion; hidden lists, Manual mode, active drags, and disabled animations
apply the final order immediately. Unchanged invalidations preserve the active
generation, while newer order changes retarget from current visual positions.

Available fields are:

- **Symbol**, **Last price**, **Daily change**, and **Extended change**. The
  price and percentage fields use the same live quote/session values shown in
  the row, including crypto and extended-hours handling.
- **Volume**, **Average volume (10D)**, **Relative volume**, and **Market cap**.
  Relative volume of `1.4` means 140% of the average.
- **RSI (14)**, **SMA 50**, **SMA 200**, **MACD line**, and **MACD histogram**.
  These are fixed presets, not the indicator configuration currently open on
  the chart.
- **1M**, **3M**, **6M**, and **1Y return**.
- **Next earnings**. The nearest scheduled report sorts first in the default
  descending direction; symbols without a known date sort last.

Missing, NaN, and infinite values always sort **last in both directions**.
Equal values use an ascending symbol tie-break, also in both directions; no
missing value is treated as zero. While an advanced snapshot is loading, rows
with unavailable values therefore move to the end until their data arrives.

Dragging a row while any sorted field is active switches the global setting
back to **Manual order** immediately, without a sort animation, when the drag
ends, even if it is canceled or dropped on itself. A successful reorder also updates that list's saved manual order;
canceled and same-row drags leave it unchanged. Each list keeps an independent
manual order. Selecting Manual from the popover's field dropdown restores the
saved order without dragging anything.

### Next earnings

![A watchlist with the Next earnings column](watchlist-earnings.png)

The **Next** column shows the next scheduled report date from Webull's public
guest calendar. Dates refresh every six hours and whenever the set of
watchlist symbols changes. Hover a date for the fiscal quarter, the release
time when the provider gives one, the EPS and revenue estimates, the estimate
date, and when the data was fetched. Symbols the calendar has no event for,
including most ETFs, show a dash with an explanatory tooltip.

Dates are evidence, not a forecast. A failed refresh keeps the last known dates
visible and reports the failure in the dash tooltip instead of clearing the
column. Dates older than the fetch are dropped on the next refresh, so a
reported quarter disappears instead of leaving a past date in place. The
calendar is independent of the price feed: it never changes quotes, alerts,
charts, or any research score.

Webull's guest endpoints are anonymous and undocumented, so they are opt-in.
Set `ALPA_WEBULL=on` (or `ALPA_WEBULL=earnings`) to fetch the calendar; without
it the **Next** column is hidden and reminders stay idle, and Research reads no
earnings evidence. Developer actions keep the column reachable so offline
smokes can inject dates without network access.

The column keeps its dates while a refresh fails and the tooltip then names the
failure. Each tooltip also shows how old the fetch is, so a cached date is never
mistaken for a live one.

### Webull snapshots

With `ALPA_WEBULL=on` (or `ALPA_WEBULL=quotes`), a grid button in the watchlist
header opens a snapshot popover for the open list: symbol, price, change, and
the age of the provider’s last trade. Hovering a row shows the exchange, the
exact trade time, the request time, and the source. Opening the popover fetches
a batch; the refresh button fetches again.

The snapshots are display-only. The guest endpoint states a trade time but not
a delay or session, so these prices never feed alerts, the chart, or a research
valuation. A symbol with no Webull listing, an ambiguous listing, or no returned
snapshot keeps its row with a dash and the reason instead of a filled price. A
failed refresh keeps the last snapshot visible with its original timestamp and
names the failure. The button is hidden when Webull is off, so the default
header and the five watchlist columns are unchanged.

### Metric providers and refresh

Advanced fields load asynchronously for the union of symbols in all lists;
Manual, Symbol, and the three live-quote fields do not download this snapshot.
List, provider, and fundamentals changes start a generation-checked refresh,
and a completed snapshot is reused for about five minutes. An older worker
cannot overwrite a newer list or provider. Last/Daily/Extended sorting instead
uses the normal coalesced live-quote flush.

- **Alpaca:** technical fields reuse the local screener's daily-bar
  calculations (260 bars requested): RSI(14), SMA 50/200, MACD(12, 26, 9), a
  10-session average-volume window, and 21/63/126/252-session trailing returns.
  Market cap requires the optional **Settings → Market data → Screener
  fundamentals** source (TradingView or Finnhub). With fundamentals off or a
  symbol unsupported by that source, market cap is missing and sorts last.
  Exchange-qualified symbols require TradingView metrics.
- **TradingView:** the unofficial global scanner answers exact-symbol requests.
  Bare tickers resolve to their primary US listing, exchange-qualified symbols
  keep their exchange, and crypto pairs use their `CRYPTO:` representation.
  RSI/SMA/MACD, volume, market cap, relative volume, and `Perf.` returns are
  provider-native scanner fields; MACD histogram is MACD line minus signal.
  TradingView performance windows are calendar-based, so they can differ from
  Alpaca's trading-session windows. Unsupported listings stay missing rather
  than silently switching providers.

The popover's status row shows loading, the available-value count, or a
provider/partial-data warning. Its tooltip includes the source and update time;
warnings explain unavailable or partial provider data.

## Live quotes

Every symbol in the union of all lists is subscribed to live quotes. Stock and
crypto symbols use separate market streams, each covering up to 30 symbols.
Initial prices come from one batched Alpaca snapshot request per market. The
snapshot cache is reused while switching lists or reopening the pane, and the
engine falls back to batched bars for a price if snapshots are unavailable. A
shared quote store seeds each row as it is created, so hidden lists are already
populated when you select them. Any remainder refreshes over REST. A symbol
that appears in several lists updates in every place at once.

### Percentage columns

The two percentage columns separate the last regular session from the
current extended session:

- **Chg%** is the last completed regular-session move while the market is
  pre-market, after-hours, or closed. It compares the latest regular close
  with the close before it, so it keeps the meaning of the prior session.
  During the regular session it is the live move from the latest regular
  close.
- **Ext** is the current pre- or post-market move from the latest regular
  close. A pre-market row can read `+25.00%` under **Chg%** and `-1.00%`
  under **Ext**; after hours the same row can read `+25.00%` and `-2.00%`.
- During the regular session and closed periods, **Ext** is blank. On scheduled
  early-close days the after-hours window ends at 17:00 ET, so the row switches
  to **Closed** then instead of at 20:00.
- Crypto shows a 24/7 daily change in **Chg%** and never uses **Ext**.

### Change flashes

When a row's price or percentage changes, the row briefly flashes green for an
increase or red for a decrease, then fades back. The direction comes from the
numeric change, not the sign of the percentage. The first quote after startup
does not flash, and the animation is skipped when GTK animations are disabled
in the desktop settings.

Turn the effect off without losing price updates in **Settings → Appearance →
Logos & watchlist → Quote change flashes**. The switch applies immediately and
is saved as `watch_flash` in `ui.toml`; a missing value defaults to on. This
is independent of **Motion → Watchlist animations**, which controls list slides
and sorted-row motion after explicit or automatic order changes and is saved as
`motion.watchlist_animations`.

Regular-session closes are read from the final minute of each session and
cached by New York trading date. Chart bars only provide a price fallback; they
do not substitute a different change basis, so the percentage does not flicker
when a snapshot request fails.

## Persistence

Lists, names, and **manual** order are stored in `ui.toml`:

```toml
[[watchlists]]
name = "Main"
symbols = ["SPY", "QQQ", "AAPL"]

[[watchlists]]
name = "Growth"
symbols = ["NVDA", "AMD", "META"]
```

The global sort is stored separately and never rewrites these arrays:

```toml
watch_sort = "rsi"
watch_sort_descending = false
```

`watch_sort` accepts `manual`, `symbol`, `last_price`, `daily_change`,
`extended_change`, `volume`, `average_volume`, `market_cap`,
`relative_volume`, `rsi`, `sma50`, `sma200`, `macd`,
`macd_histogram`, `return_1m`, `return_3m`, `return_6m`, and
`return_1y`. A missing or unknown field falls back to `manual`; a missing
direction defaults to DESC.

The selected chart symbol is stored separately and may be outside every list.
Old files with a single `watchlist = [...]` array are migrated to one list
named **Main** the next time the app saves state. Symbols are normalized to
uppercase and de-duplicated within each list.
