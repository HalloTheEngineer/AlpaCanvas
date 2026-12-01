# Watchlists

Watchlists live in the right-hand pane. The pane starts collapsed; click a
color-coded watchlist entry in the right rail to open it. The header reads
`Watchlists - <name>` for the selected list, and the pane shows only that
list's symbols. See [`docs/layout.md`](layout.md) for pane resizing and window
chrome.

## Selecting and managing lists

- Color-coded watchlist entries in the right rail select a list. Clicking an
  entry opens the pane; clicking the selected entry again closes it.
- Right-click a rail entry to **Rename** or **Delete** the list.
- The **+** at the bottom of the right rail creates a new watchlist. Names must
  be non-empty, at most 40 characters, and unique ignoring case.
- Deleting the last remaining list creates a fresh empty list named **Main**.

## Adding and removing symbols

- Click a row to load that symbol on the chart.
- Use the **+** in the `Watchlists - <name>` header to append the symbol
  currently shown on the chart to the selected list. If the list already
  contains it, the status bar says so and nothing changes.
- Drag rows within a list to reorder them.
- Press **Delete** while a row is focused, or right-click a row and choose
  **Remove**, to remove it from that list only. A symbol can appear in several
  lists.
- Symbol search loads the chart and never changes a watchlist.
- Crypto pairs use Alpaca's slash form, for example `BTC/USD`. Legacy
  `BTC-USD` entries are converted when the watchlist is loaded.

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

The percentage under each price separates the daily move from extended-hours
trading:

- During the regular session, the row shows the live daily change against the
  previous regular-session close.
- During pre-market and after-hours, the row shows `(extended) daily`, for
  example `(-2.11%) +4.45%`:
  - the bracketed number is the live move versus the latest regular-session
    close,
  - the unbracketed number is the latest completed regular session versus the
    session before it.
- During a closed period only the completed daily change is shown.
- Crypto shows a 24/7 daily change and never uses extended brackets.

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
