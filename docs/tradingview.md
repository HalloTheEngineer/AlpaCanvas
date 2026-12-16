# TradingView data source

AlpaCanvas adds an **unofficial, opt-in** TradingView data source alongside the
default Alpaca feed. It streams chart bars and watchlist quotes, and can use an
optional signed-in account session for plan entitlements. Alpaca account,
positions, orders, and equity stay on Alpaca.

This is not a supported TradingView API. The protocol was extracted from the
shipped desktop client. Use it only while the source is enabled, respect
TradingView's terms and rate limits, and do not redistribute provider data.

The same transport is available for inspection through the `alpa tv` commands,
which work without Alpaca credentials.

## Commands

```bash
alpa tv resolve NASDAQ:AAPL
alpa tv history CRYPTO:BTCUSD --resolution 1D --count 30
alpa tv history NASDAQ:AAPL --resolution 5 --count 300 --extended
alpa tv quote NASDAQ:AAPL CRYPTO:BTCUSD
alpa tv search apple --limit 5
alpa tv stream CRYPTO:BTCUSD --resolution 1 --seconds 15 --quote CRYPTO:BTCUSD
alpa tv stream NASDAQ:AAPL --resolution 5 --seconds 30 --extended
alpa news AAPL --source tradingview --limit 10   # public headlines
alpa tv login                 # browser sign-in; add --2fa-code CODE if prompted
alpa tv status
alpa tv logout
```

All commands accept the global `--json` flag and work without Alpaca
credentials. `stream` prints initial bars, live bar updates, and quote updates
until the `--seconds` window ends. Add `--extended` to include pre-market and
after-hours bars. Data probes work as a guest; `login` is only needed for
account entitlements. When a session is stored, `resolve`, `history`, `quote`,
and `stream` use its quote token automatically.

## What is verified

Live guest and authenticated reference runs from the development machine:

| Probe | Result |
|---|---|
| Resolve `NASDAQ:AAPL` | `BATS:AAPL`, streaming, Cboe One, `America/New_York` |
| Resolve `CRYPTO:BTCUSD` | `CRYPTO:BTCUSD`, 24x7 |
| Daily history | 5 bars, and 120 bars with `--total` paging |
| Five-minute history | recent intraday bars with volume |
| Quotes | last, extended last, change, change %, session, update mode |
| Search `AAPL` | `NASDAQ:AAPL`, `TSX:AAPL`, `BMV:AAPL` |
| Second/tick history | explicit `seconds_not_entitled` / `ticks_not_entitled` |
| Live bars | initial 30 bars, then `du` updates for the forming candle |
| Live quotes | `qsd` updates with `streaming` update mode |
| Crypto daily bars | timestamps at 00:00 UTC, matching the UTC candle buckets |
| Browser login | `201 Created` with a user object and `sessionid` cookies |
| Quote token | a JWT with roughly a four-hour expiry |
| Authenticated socket | `set_auth_token` accepted with no protocol error |
| Temporary handler | the previous `tradingview://` handler restored after the callback |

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
- Symbols are subscribed with a session spec,
  `={"session":"24h","symbol":"NASDAQ:NVDA"}`, rather than the bare symbol.
  The plain subscription only carries the regular-session price (`lp`); the
  `24h` session adds `rtc` and `rtc_time` (last trade including pre- and
  post-market), `regular_close`, and `prev_close_price`. The reply echoes
  the spec in `n`, so the client parses the symbol back out of it.
- Symbol search is the public REST endpoint at
  `symbol-search.tradingview.com/symbol_search/v3/`; it requires
  `Origin`, `Referer: https://www.tradingview.com/chart/`, and
  `Accept: application/json`.

Bars are `[time, open, high, low, close, volume]` with seconds since the Unix
epoch. Indices can be negative when older pages are prepended, so the probe
stores them by index and then sorts by timestamp.

## Account sessions

`alpa tv login` reproduces the Desktop app's browser exchange:

1. Generate a random key and its SHA-256 digest.
2. Open `auth.tradingview.com/accounts/tvd/connect/` with
   `redirect_url=tradingview://browser-auth/`.
3. Register a temporary `tradingview://` handler for this binary.
4. Receive the callback token on a loopback server, verify its `jti` against
   the key digest, and reject expired tokens.
5. POST `/accounts/tvd/complete/` with the token and key, capturing the
   session cookies.
6. If TradingView asks for a second factor, complete it and rerun with
   `--2fa-code CODE`.
7. POST `/quote_token/` for the account quote JWT and fetch the profile.
8. Store only the cookies, quote token, expiry, user name, plan, and user id.

The handler is restored after success or failure. If there was no previous
handler, the temporary `mimeapps.list` association is removed. If the process
is interrupted, `alpa tv restore-handler` restores it from the saved login
state.

Sessions live in the same secret backend as Alpaca credentials: the OS keyring
when available, otherwise an owner-only 0600 file. Use the same `--secrets`
value for login and the GUI. Tokens and cookies are redacted from debug output
and are never part of network payload previews.

Quote tokens last about four hours. The client refreshes them from the saved
cookies five minutes before expiry and retries once after an authentication
error. If the session is rejected outright, the GUI removes the stored session,
drops to guest data, and the stream reconnects without the account token.

```bash
alpa tv login --no-browser          # print the URL instead of opening a browser
alpa tv login --force               # start a fresh sign-in
alpa tv login --2fa-code 123456     # complete a two-factor challenge
alpa tv status --json               # account, plan, expiry, backend
alpa tv restore-handler             # recover after an interrupted login
```

## GUI source

**Settings → Market data → Source** switches the chart and watchlist between
the supported Alpaca feed and the unofficial TradingView guest source.

- Account, positions, orders, equity, and account polling remain on Alpaca.
- One persistent socket serves both the selected chart and the watchlist. It
  uses the account quote token when a session is stored and the guest token
  otherwise.
  Selecting another symbol or timeframe resubscribes without dropping quotes.
- The chart loads history on selection, then applies `du` updates to the
  forming candle. Each `du` payload is a provider snapshot, so the matching bar
  is replaced by timestamp and its cumulative volume replaces the previous
  value rather than adding to it. This keeps daily bars current and stops the
  latest volume from growing on every update. A slower history reconciliation
  (5 minutes while the market is live, 15 minutes when closed) runs as a
  safety net.
- History requests are session-scoped. Frames that are still in flight for a
  chart session deleted by the previous symbol are ignored, so switching
  symbols cannot fold the old symbol's forming bar into the new chart.
- Watchlist quotes stream from `qsd` updates. The one-shot quote snapshot is
  still used at startup and after watchlist changes so rows fill immediately.
- The live task reconnects with capped exponential backoff (2–30 seconds) and
  resubscribes to the last chart and quote set. The header shows
  `● streaming · TradingView`; the tooltip repeats that the source is
  unofficial and may be delayed.
- The watchlist and dashed chart price use `rtc` as the live price outside
  the regular session. Percentages use `regular_close` for the after-hours
  bracket and `prev_close_price` for the daily move, so the number matches the
  price shown for that phase. During the regular session TradingView's own
  `chp` change value is used.
- Symbol search uses TradingView's REST directory while this source is
  selected. Results are debounced and mapped to provider-neutral symbols:
  US listings drop the exchange prefix (`NASDAQ:AAPL` → `AAPL`), crypto
  pairs use Alpaca's slash form (`CRYPTO:BTCUSD` → `BTC/USD`), and other
  listings stay exchange-qualified. Bonds, futures, and indices are filtered
  out to match the app's equity and crypto scope.
- The top-bar **News** button loads public TradingView headlines through a
  separate REST endpoint. It works with either market-data source and does not
  require an account session; see [`news.md`](news.md) for filters and limits.
- The top-bar **Screener** button defaults to TradingView's public scanner for
  fundamentals and technicals, including relative volume and the 52-week range.
  It needs no sign-in and is labelled as unofficial. A local Alpaca-backed
  provider can screen a bounded universe without TradingView; see
  [`screener.md`](screener.md).
- The top-bar **Market heatmap** button loads curated index maps and custom
  symbol lists from the same public scanner. Non-US tiles stay
  exchange-qualified, so charting them needs this source; see
  [`heatmap.md`](heatmap.md).
- Settings shows the signed-in TradingView account and plan, or `Guest`, with
  **Sign in**, **Reload**, and **Sign out** buttons. Sign in launches the
  browser login in a subprocess and applies the new session when it returns.
  Reload applies a session created with `alpa tv login` without restarting.
  Sign out clears the stored session and returns the engine to guest data.
- A rejected session falls back to guest data instead of failing the chart.
- The developer network panel records TradingView symbol-search calls plus
  socket connects, subscriptions, quote frames, and errors alongside Alpaca
  traffic.
- Switching sources clears bars, chart caches, and quotes before loading the
  new provider. Switching away from TradingView stops the guest socket.
- **Ext** works for both sources. With TradingView selected it refetches
  history and resubscribes the live stream with the provider's extended
  session, so pre-market and after-hours bars are loaded from the source
  rather than filtered locally.

## Delayed data

`symbol_resolved` and quote updates expose `update_mode`. Guests can receive
`delayed_streaming_<seconds>` and must display that delay; the probe prints it
in the resolve output. The GUI header always labels the source as unofficial
and potentially delayed.

## Scope of this release

Included:

- `crates/tradingview`: framing, transport, guest and account sessions,
  resolve, history with paging and extended sessions, quote snapshots,
  persistent chart/quote streaming, reconnect, REST search, public news
  headlines, JWT/cookie handling, and quote-token refresh.
- `alpa tv` CLI probes, including live `stream`, `login`, `status`,
  `logout`, and account-token-aware data commands.
- GUI source setting with live chart bars and watchlist quote streaming,
  authenticated when a session is stored.
- GUI TradingView symbol search, live bar snapshots, extended-hours loading,
  account controls in Settings, and public news headlines in the News view.
- Temporary `tradingview://` handler registration and restoration.
- Offline tests for framing (including non-ASCII payloads), payload parsing,
  pagination indexes, duplicate updates, partial quote merging, entitlements,
  stream events, search mapping, JWT claims, cookie parsing, and session
  redaction.
- Developer network panel instrumentation for TradingView traffic.

Not included:

- Private account news, replay, and studies.
- Any order entry. AlpaCanvas remains read-only.

## Next steps

Public headlines are available in the News view and `alpa news --source
tradingview`. The public scanner remains the default screener provider, and a
local Alpaca-backed provider now covers technical screens for tracked symbols.
Private account news still depends on entitlements and is the main remaining
account feature.
