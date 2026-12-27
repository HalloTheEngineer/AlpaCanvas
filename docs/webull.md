# Webull guest data

AlpaCanvas can read a small set of **Webull guest routes** — the same anonymous
JSON the web client uses — as an opt-in, read-only addition. Nothing here is a
supported Webull API, no credential is ever sent, and no order path exists
anywhere in the app. Alpaca remains the default source for charts, quotes, and
accounts.

## Capabilities

Webull is off unless `ALPA_WEBULL` names it. `ALPA_WEBULL=on` enables every
capability; a comma-separated list enables only those named.

| Capability | What it adds | Default |
| --- | --- | --- |
| `search` | Exact U.S. listings in the asset search | Off |
| `quotes` | Display-only watchlist snapshot popover | Off |
| `history` | 1D/1W chart fallback when the primary provider has no series | Off |
| `earnings` | Watchlist earnings dates and the U.S. earnings/split/dividend calendar | Off |
| `screener` | U.S. screener provider with price, market cap, and session volume | Off |
| `movers` | U.S. daily gainers and losers ranking | Off |

Each capability is display-only. A Webull series never feeds indicators,
returns, scores, valuation, calibration, or reminders, and the fallback series
is replaced whole when the primary provider returns.

## What was verified

- Routes are the ones the web client calls: `/api/search/pc/tickers`,
  `/api/bgw/quote/realtime`, `/api/quote/charts/query`,
  `/api/market/financial/earnings`, `/api/market/financial/dividend-split`,
  and the screener and ranking routes, all on `quotes-gw.webullfintech.com`.
- Sampling was checked against independent records rather than taken on trust:
  MU and GE dividends matched the issuers' own declarations, ADBT's reverse
  split matched its SEC exhibit, and AAOI's reported quarter matched its 10-Q.
- Coverage is stated, never implied. Calendars report page counts and a stop
  reason; the screener separates totals, loaded rows, and bucket totals; Movers
  is a top slice, not a measure of market breadth.
- The offline suites drive the real HTTP shape through `tools/mock_webull.py`,
  including a fixture where two venues share one ticker.

## Access and permission

The guest routes are undocumented and carry no stated permission for automated
retrieval, caching, retention, or display. Webull's documented path is the
OpenAPI, and its documentation makes the contrast explicit:

- Market data through the OpenAPI needs an **approved, funded brokerage
  account** and a **separate OpenAPI Advanced Quotes subscription**; app or
  desktop subscriptions do not apply, and an unsubscribed request returns HTTP
  403 `MARKET_DATA_NOT_SUBSCRIBED`.
- Displaying market data to other people is a **Hosted Display Solution**
  arrangement, where the distributor is the Vendor of Record for exchange
  reporting.

These documents describe Webull's supported products; they do not say what an
undocumented guest route permits or forbids. They do establish that comparable
retrieval and display are sold and licensed rather than free, which is why the
guest routes are treated as unlicensed until someone with authority says
otherwise.

Until permission is settled, the
Webull capabilities stay opt-in and off by default, caching stays local and
bounded (see [the cache guide](cache.md)), nothing is redistributed, and the
features carry no claim of provider endorsement. Releasing them needs an
explicit decision about that permission, not just working code.

## Commands

```bash
alpa webull lookup AAPL      # exact listings for a symbol
alpa webull search AAPL      # raw listing search
alpa webull quote 913256135  # one display-only quote
alpa webull bars 913256135   # daily guest bars
alpa webull calendar --days 7
alpa webull splits --days 7
alpa webull dividends --day 2
alpa webull screen --limit 50
alpa webull movers --side gainers
```

See [the chart guide](chart.md), [the calendar guide](calendar.md), [the
screener guide](screener.md), and [the movers guide](movers.md) for the
per-surface behavior.
