# TradingView guest data source

AlpaCanvas 0.27.0 adds an **unofficial, opt-in** TradingView guest data source
alongside the default Alpaca feed. It streams chart bars and watchlist quotes;
account, positions, orders, and equity stay on Alpaca.

This is not a supported TradingView API. The protocol was extracted from the
shipped desktop client. Use it only while the source is enabled, respect
TradingView's terms and rate limits, and do not redistribute provider data.

The same transport is available for inspection through the `alpa tv` commands,
which work without Alpaca credentials.

## Commands

```bash
alpa tv resolve NASDAQ:AAPL
alpa tv history CRYPTO:BTCUSD --resolution 1D --count 30
alpa tv quote NASDAQ:AAPL CRYPTO:BTCUSD
alpa tv search apple --limit 5
alpa tv stream CRYPTO:BTCUSD --resolution 1 --seconds 15 --quote CRYPTO:BTCUSD
```

All commands accept the global `--json` flag and work without Alpaca
credentials. `stream` prints initial bars, live bar updates, and quote updates
until the `--seconds` window ends.

## What is verified

Live guest runs from the development machine:

| Probe | Result |
|---|---|
| Resolve `NASDAQ:AAPL` | `BATS:AAPL`, streaming, Cboe One, `America/New_York` |
| Resolve `CRYPTO:BTCUSD` | `CRYPTO:BTCUSD`, 24x7 |
| Daily history | 5 bars, and 120 bars with `--total` paging |
| Five-minute history | recent intraday bars with volume |
| Quotes | last, change, change %, session, update mode |
| Search `AAPL` | `NASDAQ:AAPL`, `TSX:AAPL`, `BMV:AAPL` |
| Second/tick history | explicit `seconds_not_entitled` / `ticks_not_entitled` |
| Live bars | initial 30 bars, then `du` updates for the forming candle |
| Live quotes | `qsd` updates with `streaming` update mode |
| Crypto daily bars | timestamps at 00:00 UTC, matching the UTC candle buckets |

Observed session release: `release_210-28`.

## Transport

- Endpoint: `wss://data.tradingview.com/socket.io/websocket` with
  `from=chart/`, `type=chart`, and `auth=sessionid`.
- Required headers: `Origin: https://www.tradingview.com`, a browser
  `User-Agent`, and `Accept-Language: en-US,en;q=0.9`.
- Frames are `~m~<length>~m~<payload>`, where length counts UTF-16 code units.
  Multiple frames can share one websocket message.
- Heartbeats are `~h~<n>` payloads and must be echoed unchanged.
- The first frame is session metadata. Guests then send
  `set_auth_token ["unauthorized_user_token"]` and `set_locale ["en","US"]`.
- History uses `chart_create_session`, `resolve_symbol`,
  `create_series`, then `request_more_data` for older pages.
- Live chart updates reuse the same chart session and arrive as `du` /
  `data_update` frames after `series_completed`.
- Quotes use `quote_create_session`, `quote_set_fields`,
  `quote_add_symbols`, and `quote_fast_symbols`; updates arrive as `qsd`.
  Quote frames are partial, so the client merges each field per symbol.
- Symbol search is the public REST endpoint at
  `symbol-search.tradingview.com/symbol_search/v3/`; it requires
  `Origin`, `Referer: https://www.tradingview.com/chart/`, and
  `Accept: application/json`.

Bars are `[time, open, high, low, close, volume]` with seconds since the Unix
epoch. Indices can be negative when older pages are prepended, so the probe
stores them by index and then sorts by timestamp.

## GUI source

**Settings → Market data → Source** switches the chart and watchlist between
the supported Alpaca feed and the unofficial TradingView guest source.

- Account, positions, orders, equity, and account polling remain on Alpaca.
- One persistent guest socket serves both the selected chart and the watchlist.
  Selecting another symbol or timeframe resubscribes without dropping quotes.
- The chart loads history on selection, then applies `du` updates to the
  forming candle. A slower history reconciliation (5 minutes while the market
  is live, 15 minutes when closed) runs as a safety net.
- Watchlist quotes stream from `qsd` updates. The one-shot quote snapshot is
  still used at startup and after watchlist changes so rows fill immediately.
- The live task reconnects with capped exponential backoff (2–30 seconds) and
  resubscribes to the last chart and quote set. The header shows
  `● streaming · TradingView`; the tooltip repeats that the source is
  unofficial and may be delayed.
- Watchlist percentages use TradingView's own `chp` change value, so no local
  regular-close reconstruction is involved.
- Symbol search uses TradingView's REST directory while this source is
  selected. Results are debounced and mapped to provider-neutral symbols:
  US listings drop the exchange prefix (`NASDAQ:AAPL` → `AAPL`), crypto
  pairs use Alpaca's slash form (`CRYPTO:BTCUSD` → `BTC/USD`), and other
  listings stay exchange-qualified. Bonds, futures, and indices are filtered
  out to match the app's equity and crypto scope.
- The developer network panel records TradingView REST search calls and guest
  socket connects, subscriptions, quote frames, and errors alongside Alpaca
  traffic.
- Switching sources clears bars, chart caches, and quotes before loading the
  new provider. Switching away from TradingView stops the guest socket.
- **Ext** currently filters Alpaca intraday bars; TradingView history follows
  the exchange session returned by the provider and does not apply the local
  extended-hours filter.

## Delayed data

`symbol_resolved` and quote updates expose `update_mode`. Guests can receive
`delayed_streaming_<seconds>` and must display that delay; the probe prints it
in the resolve output. The GUI header always labels the source as unofficial
and potentially delayed.

## Scope of this release

Included:

- `crates/tradingview`: framing, transport, guest session, resolve, history
  with paging, quote snapshots, persistent chart/quote streaming, reconnect,
  and REST search.
- `alpa tv` CLI probes, including the live `stream` probe.
- GUI source setting with live chart bars and watchlist quote streaming.
- GUI TradingView symbol search.
- Offline tests for framing (including non-ASCII payloads), payload parsing,
  pagination indexes, duplicate updates, partial quote merging, entitlements,
  stream events, and search mapping.
- Developer network panel instrumentation for TradingView traffic.

Not included:

- Account login, cookies, quote-token refresh, private news, scanner, replay,
  or studies.
- Any order entry. AlpaCanvas remains read-only.

## Next steps

Account login and private data, an opt-in news feed with native notifications,
and a screener remain the TradingView-side milestones. The guest data path is
now streamed and searchable from the GUI.
