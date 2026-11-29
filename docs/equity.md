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
| Custom | start/end dates | automatic |

While the Equity view is active, keys `1`–`6` select the preset ranges. The
selected view, range, and display options persist in
`~/.config/alpa/ui.toml`.

The range summary shows the latest equity, the change in dollars and percent
from the period baseline, the baseline, and a dashed baseline on the chart.
Hover over the curve for the timestamp, point value, and change from baseline.
Shift-click and then click again to measure the difference between two points;
see [`docs/chart.md`](chart.md).

## Custom ranges

Open the **Equity options** menu and choose **Custom range…**. Pick a start
and end date, then Apply. The resolution is chosen from the span:

| Span | Resolution |
|---|---|
| 2 days or less | 1 minute |
| 7 days or less | 5 minutes |
| 30 days or less | 1 hour |
| More than 30 days | daily |

Custom daily ranges use UTC day boundaries. Intraday ranges use New York day
boundaries so the end session is fully included. If Alpaca rejects the chosen
resolution, AlpacaCanvas retries with daily bars.

The custom dates are stored as `equity_start` and `equity_end` in `ui.toml`.

## Cashflow-adjusted performance

Open the **Equity options** menu and enable **Exclude cashflows** to remove
external cash movements from the curve. AlpacaCanvas requests the external
transfer activity types `JNLC`, `CSD`, and `CSW`, then subtracts cumulative
external flows relative to the first point:

```text
adjusted[i] = equity[i] - (cumulative_flow[i] - cumulative_flow[0])
```

Dividends, fees, and trading gains remain part of performance. If Alpaca
returns no cashflow data, or the arrays do not align with the equity points,
the raw curve is shown.

The summary switches its baseline to the first adjusted point and labels the
curve `cashflow adj.`. Toggling does not require a refetch.

## Extended hours

Enable **Extended hours** in the Equity options menu to include pre-market and
after-hours valuation for intraday ranges. Daily ranges are unchanged. The
choice sends `intraday_reporting=extended_hours` and is persisted.

## Performance details

Enable **Stats** in the equity toolbar to show a performance panel below the
chart:

- Period return
- Maximum drawdown
- Best and worst day
- Daily volatility
- Win rate
- Monthly returns

The panel follows the selected curve. With **Exclude cashflows** enabled, all
metrics use the cashflow-adjusted points. Daily metrics group intraday points
by New York calendar day and daily points by UTC date. Monthly returns compare
the last point of each month with the prior month close. The Stats toggle
persists in `ui.toml`.

## SPY benchmark

Enable **Compare to SPY** in the **Equity options** menu to overlay SPY on the
equity chart. AlpacaCanvas requests SPY bars with the same resolution as the
equity range, applies split and dividend adjustments, and aligns each bar to
the displayed equity timestamps.

- The dashed line is normalized to the first displayed account value, so both
  curves start at the same point.
- With **Stats** enabled, the panel shows the SPY return and the relative
  return over the same displayed window.
- The benchmark follows the selected market-data feed (IEX by default, SIP
  when configured). IEX bars can be sparse; SIP provides consolidated data.
- Benchmark bars are kept in memory for the session and are not written to
  the equity disk cache.
- If the request fails, the chart shows `SPY unavailable`; the rest of the
  equity view keeps working.

The choice persists in `ui.toml`.

## Percent return

Enable **Percent return** in the Equity options menu to label the y axis,
baseline, last point, and crosshair as a percentage of the period baseline.
The large summary value and dollar change remain dollars so the account value
stays visible. The choice persists in `ui.toml`.

## Data and calculation

- Source: `GET /v2/account/portfolio/history` on the paper or live trading API
- Benchmark source: `GET /v2/stocks/SPY/bars` with `adjustment=all` and the
  active feed
- Regular market hours are the default for intraday ranges
- Cashflow adjustment uses `JNLC,CSD,CSW`; dividends and fees are not removed
- P&L is calculated as `equity - base_value` and `equity / base_value - 1`
- If Alpaca omits `base_value`, the first non-zero equity point is used
- Null or unparseable points are skipped; points are sorted by timestamp
- Daily timestamps are displayed in UTC; intraday timestamps use New York time
- Cashflow arrays are treated as the net flow during each time window

## Cache and privacy

Equity history is cached on disk because it makes startup and range switching
instant. It is the only account-data cache.

- Location: `$XDG_CACHE_HOME/alpacanvas/equity/`
- Scope: hash of paper/live environment plus account id
- Key: range or custom dates, plus the intraday reporting mode
- Permissions: `0600` files, owner-only directory
- Contents: timestamps, equity values, base value, cashflows, and fetch time
- Benchmark bars are memory-only and are not written to disk
- Never stored: account number, tokens, credentials, positions, or orders
- Freshness: 60 seconds open / 300 seconds closed, adjusted by cadence
- Limits: 64 files / 20 MB

Inspect or clear it with:

```bash
alpa cache equity path
alpa cache equity stats
alpa cache equity clear
```

The settings dialog also shows the cache path and size and can clear it.

## Limitations

- Intraday P&L from Alpaca resets per trading day; the chart summary uses the
  period baseline so multi-day ranges stay comparable
- Cashflow adjustment assumes per-window cashflow amounts; a real deposit
  should be checked if the result looks surprising
- Portfolio-history timestamps are interval start labels, not trade times
- The endpoint updates on Alpaca cadence, not live tick-by-tick
- Accounts with no funded history show an empty state
