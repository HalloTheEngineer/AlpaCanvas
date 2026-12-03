# TradingView guest protocol probe

AlpaCanvas 0.24.0 adds an **unofficial, development-only** probe for
TradingView's chart data socket. It validates the protocol before any GUI
integration and does not replace Alpaca as the default market-data source.

This is not a supported TradingView API. The protocol was extracted from the
shipped desktop client. Use it only for the probe, respect TradingView's terms
and rate limits, and do not redistribute provider data.

## Commands

```bash
alpa tv resolve NASDAQ:AAPL
alpa tv history CRYPTO:BTCUSD --resolution 1D --count 30
alpa tv history NASDAQ:AAPL --resolution 5 --count 50 --total 500
alpa tv quote NASDAQ:AAPL CRYPTO:BTCUSD
alpa tv search apple --limit 5
```

All four accept the global `--json` flag and work without Alpaca credentials.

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
- Quotes use `quote_create_session`, `quote_set_fields`,
  `quote_add_symbols`, and `quote_fast_symbols`; updates arrive as `qsd`.
- Symbol search is the public REST endpoint at
  `symbol-search.tradingview.com/symbol_search/v3/`; it requires
  `Origin`, `Referer: https://www.tradingview.com/chart/`, and
  `Accept: application/json`.

Bars are `[time, open, high, low, close, volume]` with seconds since the Unix
epoch. Indices can be negative when older pages are prepended, so the probe
stores them by index and then sorts by timestamp.

## Delayed data

`symbol_resolved` and quote updates expose `update_mode`. Guests can receive
`delayed_streaming_<seconds>` and must display that delay; the probe prints it
in the resolve output.

## Scope of this release

Included:

- `crates/tradingview`: framing, transport, guest session, resolve, history
  with paging, quote snapshots, and REST search.
- `alpa tv` CLI probes with human and JSON output.
- Offline tests for framing (including non-ASCII payloads), payload parsing,
  pagination indexes, duplicate updates, entitlements, and search mapping.

Not included:

- GUI provider selection or chart/watchlist integration.
- Persistent streaming sessions, reconnect loops, or quote-token refresh.
- Account login, cookies, private news, scanner, replay, or studies.
- Any order entry. AlpaCanvas remains read-only.

## Next step

0.25.0 introduces the `MarketDataProvider` seam, adapts the existing Alpaca
client, and wires guest TradingView data into the chart and watchlist behind an
explicit opt-in setting with delayed-data labels. The live probe above is the
gate for that work.
