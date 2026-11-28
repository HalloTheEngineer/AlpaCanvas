# Account equity history

The **Equity** view plots the account's portfolio value over time using
Alpaca's portfolio-history endpoint. It is read-only and never places orders.

Open it with the **Chart / Equity** switch in the chart toolbar or press
`Ctrl+E`. Selecting a watchlist symbol or position returns to the Chart view
for that symbol.

## Ranges

| Button | Period | Resolution |
|---|---|---|
| `1D` | one day | 1 minute |
| `1W` | one week | 5 minutes |
| `1M` | one month | 1 hour |
| `3M` | three months | daily |
| `1Y` | one year | daily |
| `ALL` | full history | daily |

While the Equity view is active, keys `1`–`6` select these ranges. The
selected view and range persist in `~/.config/alpa/ui.toml`.

The range summary shows the latest equity, the change in dollars and percent
from the period baseline, the baseline date, and a dashed baseline on the
chart. Hover over the curve for the timestamp, point value, and change from
baseline.

## Data and calculation

- Source: `GET /v2/account/portfolio/history` on the paper or live trading API
- Intraday ranges use regular market hours by default
- P&L is calculated as `equity - base_value` and `equity / base_value - 1`
- If Alpaca omits `base_value`, the first non-zero equity point is used
- Null or unparseable points are skipped; points are sorted by timestamp
- Daily timestamps are displayed in UTC; intraday timestamps use New York time
- Cashflows are not removed from the equity line

If Alpaca rejects an intraday resolution for a range, AlpacaCanvas retries that
range with daily bars.

## Cache and privacy

Equity history is cached on disk because it makes startup and range switching
instant. It is the only account-data cache.

- Location: `$XDG_CACHE_HOME/alpacanvas/equity/`
- Scope: hash of paper/live environment plus account id
- Permissions: `0600` files, owner-only directory
- Contents: timestamps, equity values, base value, and fetch time
- Never stored: account number, tokens, credentials, positions, or orders
- Freshness: 60 seconds open / 300 seconds closed, adjusted by the refresh cadence
- Limits: 64 files / 20 MB

Inspect or clear it with:

```bash
alpa cache equity path
alpa cache equity stats
alpa cache equity clear
```

The settings dialog also shows the cache path and size and can clear it.

## Limitations

- Intraday P&L from Alpaca resets per trading day; the chart's summary uses the
  period baseline so multi-day ranges stay comparable
- Portfolio-history timestamps are interval start labels, not trade times
- The endpoint updates on Alpaca's cadence, not live tick-by-tick
- Accounts with no funded history show an empty state
