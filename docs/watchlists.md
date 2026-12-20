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
  with a check.
- Right-click an entry to **Rename** or **Delete** the list.
- The **+** at the bottom of the Classic rail, or the **New watchlist** row at
  the bottom of the TradingView-style picker menu, creates a new watchlist.
  Names must be non-empty, at most 40 characters, and unique ignoring case.
- Deleting the last remaining list creates a fresh empty list named **Main**.

## Adding and removing symbols

- Click a row to load that symbol on the chart.
- Use the **+** in the pane header to append the symbol currently shown on the
  chart to the selected list. If the list already contains it, the status bar
  says so and nothing changes.
- Drag rows within a list to reorder them.
- Press **Delete** while a row is focused, or right-click a row and choose
  **Remove**, to remove it from that list only. A symbol can appear in several
  lists.
- Symbol search loads the chart and never changes a watchlist.
- Crypto pairs use Alpaca's slash form, for example `BTC/USD`. Legacy
  `BTC-USD` entries are converted when the watchlist is loaded.

## Rows and columns

![A watchlist with round logos and the Symbol/Last/Chg%/Ext header](watchlist-columns.png)

Both looks use the same compact, single-line watchlist. Each row shows a round
logo, the symbol, the last price, the daily change, and the extended-hours
change. Rows are about 30 px tall, and a single header strip sits above the
list:

| Column | Meaning |
|---|---|
| **Symbol** | Ticker with a 16 px round logo |
| **Last** | Latest price, using the extended-hours quote when one is active |
| **Chg%** | Daily percentage move |
| **Ext** | Extended-hours percentage move, blank outside after-hours trading |

The header is drawn once per pane, not per list, so switching lists keeps the
columns aligned. It stays visible while the list scrolls.

### Resizing columns

**Symbol** is left-aligned and sized to the longest symbol text in the visible
watchlist, including the header and the current font and UI scale. Full symbol
text is reserved before **Last** receives flexible space, so available room is
not lost to an ellipsis. **Last** absorbs the remaining spare width;
**Chg%** and **Ext** have fixed widths and right-aligned content, with **Ext**
flush against the pane's right edge. There is no trailing slack or gap between
numeric columns.

Hovering anywhere in the column header shows the two draggable lines at
**Last | Chg%** and **Chg% | Ext**. The nearest line is highlighted, and the
active line stays visible while dragging. The lines hide when the pointer
leaves the header. There is deliberately no **Symbol | Last** handle.

- **Last | Chg%** resizes the adjacent pair. Dragging right widens Last and
  narrows Chg%; dragging left does the reverse. The drag uses Last's actual
  flexible allocation, so a wide pane does not cause a jump or prevent
  reversing the drag.
- **Chg% | Ext** moves with the pointer, widening the left column and narrowing
  the right one by the same amount.
- **Ext's right edge is fixed** because it is the pane edge, not a resize handle.

The header and every visible row resize together with identical column bounds.
**Last** has a 56 px minimum. Its saved preference is clamped to 56–160 px, but
its actual flexible allocation can exceed 160 px when the pane has spare width.
**Last | Chg%** stops at Last's minimum or Chg%'s 42–160 px limits;
**Chg% | Ext** stops at both columns' 42–160 px limits. Numeric preferences are
written to `ui.toml` when you release the drag:

```toml
[watch_columns]
last = 58
chg = 46
ext = 46
```

These are the defaults. Out-of-range preferences are clamped on load. Older
configs may contain a `symbol` entry; it is still accepted for compatibility,
but Symbol now follows its content and that legacy entry is not written back.
Unknown fields are ignored.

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
- During the regular session and closed periods, **Ext** is blank.
- Crypto shows a 24/7 daily change in **Chg%** and never uses **Ext**.

### Change flashes

When a row's price or percentage changes, the row briefly flashes green for an
increase or red for a decrease, then fades back. The direction comes from the
numeric change, not the sign of the percentage. The first quote after startup
does not flash, and the animation is skipped when GTK animations are disabled
in the desktop settings.

Turn the effect off without losing price updates in **Settings → Appearance →
Watchlist animations**. The switch applies immediately and is saved as
`watch_flash` in `ui.toml`; a missing value defaults to on.

Regular-session closes are read from the final minute of each session and
cached by New York trading date. Chart bars only provide a price fallback; they
do not substitute a different change basis, so the percentage does not flicker
when a snapshot request fails.

## Persistence

Lists, names, and order are stored in `ui.toml`:

```toml
[[watchlists]]
name = "Main"
symbols = ["SPY", "QQQ", "AAPL"]

[[watchlists]]
name = "Growth"
symbols = ["NVDA", "AMD", "META"]
```

The selected chart symbol is stored separately and may be outside every list.
Old files with a single `watchlist = [...]` array are migrated to one list
named **Main** the next time the app saves state. Symbols are normalized to
uppercase and de-duplicated within each list.
