# Movers

The **Movers** tab shows the anonymous Webull daily ranking: the biggest
gainers and the biggest losers among U.S. listings. It is off unless
`ALPA_WEBULL` includes `movers` (or `on`).

![Daily gainers in the Movers tab](movers.png)

## What the data means

The values come from the same guest route Webull's own gainers and losers pages
call. Each row carries the provider's last price, percent change against the
previous close, session volume, and the ticker's own id and exchange. The
ranking's own timestamp (`values as of …`) says which session the numbers
belong to; the fetched time says when this copy was read. The one-day window is
the only one verified against quote snapshots, so no other window is offered.

Order is the provider's: descending change for gainers, ascending for losers.
It is never re-sorted locally, and the rows are not filtered, so sub-dollar and
over-the-counter listings can appear exactly as Webull ranks them.

## What it does not do

- It never changes quotes, alerts, scores, valuation, or calibration. A ranked
  row is a display value, nothing more.
- It is not a market-wide breadth measure. The ranking is a top slice, so it
  cannot say how many listings rose or fell.
- Activating a row opens the exact listing the ranking named, not a symbol
  guessed from the text. Share classes are shown dotted (`BRK B` as `BRK.B`)
  so they are chartable.

Rows are cached for a minute and refetched on open, when the side changes, and
from **Refresh**. A failed fetch keeps the previous rows and reports the
failure in the status line.

## Offline checks

`ALPA_WEBULL_BASE` points the client at a local server, and
`tools/mock_webull.py` answers the ranking routes with populated, empty, or
failing responses. `tools/ui/screener-webull-smoke.sh` opens the tab, checks
gainers and losers through the provider's own ordering, and covers the empty
and failed cases. No response carries credentials, because these routes take
none.
