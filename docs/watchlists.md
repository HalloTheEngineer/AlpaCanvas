# Watchlists

Watchlists live in the right-hand pane. Every named list is shown as its own
section, so several lists can be visible at once. The pane starts collapsed;
open it with the starred icon in the right rail. See
[`docs/layout.md`](layout.md) for pane resizing and window chrome.

## Adding and removing symbols

- Click a row to load that symbol on the chart.
- Use the **+** button in a list header to append the symbol currently shown on
  the chart. If the list already contains it, the status bar says so and nothing
  changes.
- Drag rows within a list to reorder them.
- Press **Delete** while a row is focused, or right-click a row and choose
  **Remove**, to remove it from that list only. A symbol can appear in several
  lists.
- Symbol search loads the chart and never changes a watchlist.

## Managing lists

- **+** next to the **WATCHLISTS** heading creates a new list. Names must be
  non-empty, at most 40 characters, and unique ignoring case.
- The menu on each section header renames or deletes that list.
- Deleting the last remaining list creates a fresh empty list named **Main**.

## Live quotes

Every symbol in the union of all lists is subscribed to live quotes. The market
stream covers up to 30 unique symbols; any remainder refreshes over REST. A
symbol that appears in several lists updates in every place at once.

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
