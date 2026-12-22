# AlpaCanvas

A native Alpaca trading dashboard built as a headless core plus thin shells.
Linux-first, Rust, GTK4. The market UI is native; news stories render natively,
with an embedded WebKit fallback for pages that cannot be extracted.

**Status: v0.74.0.** Read-only by construction — there is no order-submission code
in this workspace. Authentication (API keys or paper OAuth), REST reads,
websocket smoke tests, a native candlestick chart with indicators and sandboxed
Pine-like scripts, desktop sign-in, and an end-to-end access check are
implemented. The price chart loads older bars as you pan, up to 5,000 per
symbol and timeframe. Scripts can branch with `if`, keep `var` state, reassign with
`:=`, choose values with `switch`, and draw levels, band fills, and
background shading; keybinds support up to three keys per action with
explicit pane toggles and remappable watchlist deletion. An optional, unofficial TradingView source
can stream chart bars and watchlist quotes, with an optional signed-in account
session for plan entitlements; Alpaca account data stays on Alpaca. A
read-only News view merges Alpaca and TradingView headlines with filters,
persisted read state, and a native article reader with a WebKit fallback. A
market heatmap adds curated index, custom-list, and live portfolio maps with
chart drill-down.
A tab workspace keeps multiple charts, the account curve, the heatmap, the
screener, news, and per-symbol overviews together in one window, and restores
them on launch. See [`docs/tabs.md`](docs/tabs.md).

![AlpaCanvas with synthetic fixture data](docs/screenshot.png)

## Layout

| Path | Purpose |
|---|---|
| `crates/domain` | Market/account types. Decimal money, no I/O. |
| `crates/alpaca` | Auth resolution, secret storage, REST + websocket clients. |
| `crates/chart` | Pure chart geometry: scales, candles, ticks, hit-testing. |
| `crates/indicators` | Pure indicator math: thirteen families, warm-up, incremental state. |
| `crates/pine` | Sandboxed Pine-like script compiler and evaluator; no I/O. |
| `crates/tradingview` | Unofficial TradingView guest data and CLI probes; opt-in, not the default source. |
| `apps/alpaca` | `alpa` binary: CLI commands and the GTK4 desktop shell. |

See [`docs/architecture.md`](docs/architecture.md) for the module map, data
flow, and ownership rules.

## Build

```bash
cargo build                 # includes the GUI
cargo build --no-default-features   # headless CLI only, no GTK
cargo test
```

The GUI build needs GTK 4 and WebKitGTK 6.0 development files. On
Debian/Ubuntu install `libgtk-4-dev`, `libwebkitgtk-6.0-dev`, and `lld`;
on Arch install `gtk4`, `webkitgtk-6.0`, and `lld`.

For the day-to-day loop, run `scripts/check-fast.sh`; the full release gate is
`scripts/check.sh`. See [`docs/development.md`](docs/development.md) for the UI
harness, developer actions, and test shortcuts.

## Download

Prebuilt Linux tarballs are published on
[GitHub Releases](https://github.com/HalloTheEngineer/AlpaCanvas/releases).

```bash
# download both files from the release first
sha256sum -c alpacanvas-0.74.0-x86_64-linux.tar.gz.sha256
tar -xzf alpacanvas-0.74.0-x86_64-linux.tar.gz
cd alpacanvas
./install.sh
alpa
```

`install.sh` installs the binary, desktop entry, AppStream metadata, and icon
under `~/.local` by default. Override with `PREFIX=/usr/local` and make sure
`~/.local/bin` is on `PATH`.

## Install from source

```bash
cargo build --release
packaging/install-local.sh
alpa gui
```

This installs under `~/.local` by default; override with `PREFIX=/usr/local`.
The release binary is a stripped 14 MB x86-64 ELF built with thin LTO.

GitHub Releases are the supported distribution. The optional Flatpak manifest
lives in [the packaging directory](https://github.com/HalloTheEngineer/AlpaCanvas/tree/main/packaging); Flathub publishing is not planned.

## Authenticate

From the desktop app, click the key icon in the header (or run
`alpa gui --sign-in`). The dialog offers two modes:

- **API keys** (recommended): full features, including the live WebSocket.
- **Browser OAuth**: paper only, REST only. The chart refreshes every 20
  seconds but does not receive live trades, because Alpaca does not accept
  OAuth on market-data WebSockets.

Both modes validate before writing anything, save the profile, and reconnect
without restarting. See [`docs/oauth.md`](docs/oauth.md) to register an OAuth
app and configure the client credentials.

From a terminal:

```bash
alpa login                 # prompts for API key + secret, paper account
alpa login --oauth         # browser OAuth, paper + REST only
alpa login --live          # API keys for the live account
alpa doctor                # config, credential source, connectivity
alpa verify                # account, clock, positions, orders, equity, bars, websocket
```

`--oauth` requires a registered OAuth app; see
[`docs/oauth.md`](docs/oauth.md). Without credentials configured, the CLI
explains what to set and the GUI disables the browser tab.

`alpa verify` is the fastest way to prove that real credentials work
end to end. See [`docs/paper-run.md`](docs/paper-run.md) for a step-by-step
paper-account runbook.

Environment keys override profiles:

```bash
export ALPACA_API_KEY=PK...
export ALPACA_SECRET_KEY=...
alpa account
```

Precedence is atomic: env key pair → profile OAuth token → profile key pair.
Paper is the default; only `ALPACA_LIVE_TRADE=true` (exact value) or
`live = true` in a profile selects the live API.

## Native window

```bash
alpa                       # opens the dashboard when a display is available
alpa gui                   # explicit form
alpa gui --sign-in         # open the sign-in dialog at startup
```

On a headless machine, bare `alpa` prints the command list instead.

- Borderless window with a custom title bar and window controls
- Set `ALPA_NATIVE_DECORATIONS=1` to use the desktop's native title bar
- The same borderless custom chrome is used for Settings, About, price alerts,
  sign-in, prompts, and the full positions/orders window
- Two selectable looks: **Classic** with side rails, or **TradingView-style**
  with a compact top bar, left drawing rail, right watchlist, and bottom
  positions/orders panel (see [`docs/looks.md`](docs/looks.md))
- Collapsible positions/orders and watchlist panes with fixed vertical rails.
  Panes start collapsed on a first launch; click a rail icon to open a pane
- Drag the pane divider to resize a side pane. The chart shrinks first and the
  panels keep their width instead of being clipped (see
  [`docs/layout.md`](docs/layout.md))
- Window size, maximized state, pane visibility and size, the bottom-panel tab,
  the selected watchlist, and the watchlist scroll offset are remembered in a
  `[layout]` table in `ui.toml` and restored on the next launch
- Sign in from the title bar with API keys or browser OAuth
- Multiple named watchlists in the right-hand pane. The header shows the
  selected list, as `Watchlists - <name>` in the Classic look or a
  `● <name> ▾` picker in the TradingView-style look; color-coded entries switch
  lists, clicking the selected Classic entry again closes the pane, and
  right-clicking an entry renames or deletes it
- The header **+** appends the current chart symbol to the selected list; the
  always-visible rail **+** creates a new watchlist
- Compact, single-line watchlist rows in both looks: a round logo, symbol,
  last price, daily change, and extended-hours change under a single
  `Symbol / Last / Chg% / Ext` header
- Drag the **Last | Chg%** and **Chg% | Ext** header boundaries to resize the
  adjacent columns; widths are clamped and persisted in `ui.toml`
- Watchlist quotes are seeded from a shared quote store so hidden lists are
  already populated when selected; changed values flash green or red and fade
  back
- Drag watchlist rows to reorder within a list; press Delete or right-click to
  remove (see [`docs/watchlists.md`](docs/watchlists.md))
- Sort every watchlist by symbol, live quote, volume, technical, or return
  fields with ASC/DESC controls, independent manual orders, missing-value
  handling, and optional list-switch and explicit-sort animations
- Closed custom dropdowns and pickers preview scroll choices immediately and
  commit the final choice after a 150 ms pause; clicks remain immediate
- Remappable keyboard shortcuts with conflict detection and per-action
  reset; defaults include `Ctrl+F` or `/` search, `1`–`5` timeframes,
  `Ctrl+E` toggle Chart/Equity, `Ctrl+R` or `F5` refresh, `Ctrl+,` or
  `F1` settings, and `Ctrl+Shift+D` developer panel
  (see [`docs/keybinds.md`](docs/keybinds.md))
- Built-in themes, twelve community presets (Catppuccin, Atom One, Nord,
  Dracula, Tokyo Night, Solarized, Gruvbox), a TradingView-inspired dark
  palette, and a custom color editor with per-token colors, transparency,
  live preview, import/export, and safe TOML validation
  (see [`docs/themes.md`](docs/themes.md))
- Developer network panel with live HTTP and WebSocket events, sanitized
  payload previews, latency/throughput counters, filters, pause/clear, and
  JSONL export (see [`docs/developer-panel.md`](docs/developer-panel.md))
- Settings dialog for the market-data source (Alpaca or unofficial
  TradingView guest data), Alpaca feed (IEX/SIP), chart refresh, account
  refresh, watchlist quote cadence, appearance, layout look, themes,
  keybinds, and clearing the bar and account-equity caches
- TradingView mode shows `● streaming · TradingView` and repeats in its
  tooltip that guest data is unofficial and may be delayed
- Optional TradingView account sign-in through `alpa tv login`, with a
  temporary `tradingview://` handler, 2FA support, quote-token refresh, and
  session storage in the OS keyring or an owner-only file. The Settings dialog
  shows the signed-in account, and rejected sessions fall back to guest data
- Account equity view with 1D / 1W / 1M / 3M / 1Y / ALL ranges, custom
  start/end dates, crosshair detail, range P&L, and an account-scoped on-disk
  cache (see [`docs/equity.md`](docs/equity.md))
- Cashflow-adjusted performance that removes external deposits, withdrawals,
  and journals while keeping dividends and fees in the return
- Optional extended-hours reporting for intraday equity ranges
- Price-chart **Ext** toggle with shaded pre-market/after-hours sessions,
  dimmed extended candles and volume, session separators, and day labels
- Dashed live-price line during pre/post when **Ext** is off or the chart is on
  1D, with a session-colored price tag
- Watchlist change versus the previous regular close, with after-hours moves
  bracketed and pre-market values tagged **PRE**
- Round clock-interval chart grid and two-axis panning with **Auto** off
- Equity performance panel with period return, max drawdown, best/worst day,
  daily volatility, win rate, and monthly returns
- Optional SPY benchmark overlay with SPY and relative returns
- Percent-return labels for the equity axis, baseline, and crosshair
- The connection indicator shows the actual transport: `● live · WebSocket`
  or `● polling · <interval>s`, with the selected market and refresh cadence
  in its tooltip
- OAuth profiles show `● polling` with their configured interval
- Symbol search loads a chart without changing any watchlist; add it with the
  list's **+** button
- Candlesticks and volume for 1Min / 5Min / 15Min / 1Hour / 1Day
- Six persisted price presentations — filled candles, hollow candles, OHLC
  bars, Heikin Ashi, raw-close line, and raw-close area — with configurable
  series width, grid, and volume. Indicators and volume remain raw; HA
  crosshairs include both HA and raw OHLC
- Configurable latest-candle offset (default 0) leaves X blank slots on the
  right, preserves tab-relative pan/zoom positions, and is included in Fit and
  Replay navigation
- Thirteen native indicators — SMA, EMA, WMA, VWAP, RSI, MACD, Bollinger
  Bands, ATR, volume MA, Supertrend, Ichimoku, Williams Vix Fix, and the
  combined Ultimate suite — each with per-instance and per-plot color, width,
  and visibility, plus **Script** indicators using a sandboxed
  Pine-like subset with up to 48 drawing calls, bar-by-bar state, `if`/`var`/
  `switch` control flow, per-plot colors, widths,
  offsets, and line/step/histogram/cross/circle styles, `plotshape()` markers, `hline()`
  levels, `fill()` band fills, typed `line`/`label`/`box` objects with
  setters and delete, line/column validation, typed `input.*`
  declarations with generated editor controls, price overlays, up to four
  fixed stacked panes, per-instance color and width,
  live updates, and persistence in `ui.toml`
  (see [`docs/indicators.md`](docs/indicators.md) and
  [`docs/pine.md`](docs/pine.md))
- Crosshair with raw OHLCV readout, dual HA/raw values in Heikin Ashi mode,
  Volume Profile rows, and price/time tags
- Session-only **Bar Replay** with loaded-bar start selection, stepping,
  play/pause, four speeds, and exact live-view restoration. Replay snapshots
  isolate candles, indicators, scripts, and refreshes from future live data
  (see [`docs/chart.md`](docs/chart.md))
- **Volume Profile** with visible or two-anchor fixed ranges, approximate
  OHLCV volume-at-price allocation, up/down histograms, POC/value-area levels,
  crosshair row readouts, persisted preferences, and replay-cursor isolation
  (see [`docs/chart.md`](docs/chart.md))
- Scroll to zoom, drag to pan, `F` to fit all loaded bars. With **Auto** off,
  **Ctrl+scroll** zooms around the pointer on both axes. The **Auto** button
  turns off automatic Y scaling; drag the right-hand price axis to stretch or
  compress it
- Shift-click measure tool on the price and equity charts with dollar,
  percentage, bar-count, and duration differences (see
  [`docs/chart.md`](docs/chart.md))
- Persistent price-chart drawings: horizontal lines, trendlines, rectangles,
  and Fibonacci retracements, with body move and endpoint/corner resizing,
  delete, undo/redo, and per-drawing color, width, and dashed styles
- Symbol search backed by Alpaca's active US-equity and crypto asset list,
  with full company names and watchlist symbols first
- Crypto support for Alpaca pairs written as `BTC/USD` or `ETH/USD`:
  crypto bars, crypto snapshots, and a dedicated crypto market stream. Legacy
  `BTC-USD` watchlist entries migrate automatically
- Live watchlist quotes over separate stock and crypto market streams (up to
  30 symbols each), backed by batched Alpaca snapshots for initial prices,
  fallback, and coalesced refreshes
- A live candle countdown under the last price, with crypto day/week/month
  candles rolling at UTC and equity daily candles counting down to the market
  close (see [`docs/chart.md`](docs/chart.md))
- Invalid tickers show a dedicated `Ticker not found` chart placeholder and a
  status message instead of the generic offline state
- Toggleable position entry and open-order price levels on the chart, including
  stop and limit orders
- Round ticker logos from Elbstream (default) or TradingView, with a
  provider-specific local disk cache and visible attribution (see
  [`docs/logos.md`](docs/logos.md))
- Bundled Inter, IBM Plex, Source Sans 3, Geist, JetBrains Mono, Fira Code,
  and Source Code Pro families with six interface presets and seven numeric
  options (see [`docs/fonts.md`](docs/fonts.md))
- Adjustable text size in Settings (100–150%) applied immediately
- Categorized Settings sidebar with grouped subpages, independent scrolling,
  and last-page restoration for the running session (see
  [`docs/settings.md`](docs/settings.md))
- Compact positions and orders tables in the left panel, with a button that
  opens the full column set in a larger window
- Local one-shot price alerts with desktop notifications and persistent
  history (see [`docs/alerts.md`](docs/alerts.md))
- Read-only news view with Alpaca, TradingView, and RSS/Atom headlines, filters,
  persisted read state, and opt-in desktop notifications (see
  [`docs/news.md`](docs/news.md))
- Stock screener with TradingView and local Alpaca providers, fundamentals and
  technical filters, relative volume, 52-week range, 1M–1Y trailing returns and
  returns versus SPY, local trend conditions, opt-in TradingView or Finnhub
  fundamentals for local scans, sorting,
  paging, saved screens, and chart drill-down (see
  [`docs/screener.md`](docs/screener.md))
- Market heatmap window with curated index maps, named custom symbol lists,
  and a live portfolio map, with market-cap or equal sizing, day-to-YTD or open
  P&L colouring, TradingView-style colour buckets, share-class deduplication,
  sector grouping, deep zoom that resolves labels and logos, and chart
  drill-down including exchange-qualified non-US listings (see
  [`docs/heatmap.md`](docs/heatmap.md))
- Per-stock overview window from a watchlist right-click: sparkline, snapshot,
  fundamentals, technicals, company profile, peers, insiders, news, and
  earnings, with a watchlist picker that switches the current tab to another
  symbol (see [`docs/overview.md`](docs/overview.md))
- Account strip: equity, day P&L, buying power, positions, market clock
- Positions and open-orders tables with live P&L; position symbols join the
  WebSocket trade subscription, and authoritative account data is reconciled
  over REST every 10 seconds by default
- Click a position or order row once to load its chart without table rebuilds
  switching it back
- Live trades and 1-minute bars over WebSocket, aggregated client-side into
  5m / 15m / 1h / 1D candles, with a WebSocket/polling connection indicator
- The chart keeps working from REST if the stream drops; polling intervals are
  configurable

The chart uses IEX by default (free plan). SIP requires a market-data
subscription.

Choose **Settings → Market data → Source → TradingView** to stream unofficial
TradingView chart bars and watchlist quotes instead. Run `alpa tv login` once to
use your TradingView account session and plan entitlements; without it the
source stays in guest mode. Account, positions, orders, and equity remain on
Alpaca.

## CLI

```bash
alpa account
alpa positions
alpa orders --status open
alpa bars AAPL --timeframe 1Day --limit 30
alpa clock
alpa verify               # 7 checks; OAuth profiles skip the stream
alpa verify --require-stream
alpa watch AAPL MSFT --trades --count 5
alpa watch BTC/USD --trades --bars --count 5
alpa cache equity stats

# Unofficial TradingView guest data (no Alpaca keys needed; also selectable in Settings)
alpa tv resolve NASDAQ:AAPL
alpa tv history CRYPTO:BTCUSD --resolution 1D --count 30
alpa tv quote NASDAQ:AAPL CRYPTO:BTCUSD
alpa tv search apple
alpa tv stream CRYPTO:BTCUSD --resolution 1 --seconds 15 --quote CRYPTO:BTCUSD
alpa tv login                 # browser sign-in; add --2fa-code CODE if prompted
alpa tv status
alpa tv logout
```

Add `--json` to any read command. The TradingView source and probes are
documented in [`docs/tradingview.md`](docs/tradingview.md).

## Offline UI development

The screenshot and layout tests can be reproduced without credentials using the
bundled mock server (synthetic data, fixed seed):

```bash
python3 tools/mock_alpaca.py &   # requires the Python `websockets` package
export ALPACA_API_KEY=PKMOCK ALPACA_SECRET_KEY=SKMOCK
export ALPACA_BASE_URL=http://127.0.0.1:8765
export ALPACA_DATA_URL=http://127.0.0.1:8765
export ALPACA_STREAM_URL=ws://127.0.0.1:8766
export ALPA_SECRET_BACKEND=file   # keep mock credentials out of the real keyring
alpa gui
```

The mock now rejects the wrong key pair on both HTTP and WebSocket, so it also
exercises authentication failures.

For repeatable UI checks, `tools/ui/start.sh --reset` boots the display, mock,
and fixtures in one step, and `tools/ui/smoke.sh` verifies the news reader and
fonts offline. See [`docs/development.md`](docs/development.md).

## Storage

- `~/.config/alpa/config.toml` (overridable with `ALPA_CONFIG_DIR`)
- `~/.config/alpa/profiles/<name>.toml`
- Secrets, including OAuth access tokens, go to the OS keyring (Secret
  Service on Linux). When no keyring is reachable, the client falls back to a
  `0600` file and shows a warning in the header (the CLI prints it).
  Force either backend with `--secrets keyring|file` or `ALPA_SECRET_BACKEND`.
  The chosen backend is recorded in the profile so later `auto` runs read the
  same store.
- Historical bars are cached under `~/.cache/alpacanvas/bars` (respects
  `XDG_CACHE_HOME`), keyed by market, symbol, timeframe, feed, and
  adjustment, and pruned to 256 files / 50 MB. Manage it with
  `alpa cache path|stats|clear|prune`. See [`docs/cache.md`](docs/cache.md).
- The active equity and crypto asset list is cached for 24 hours under
  `~/.cache/alpacanvas/assets.json` and used for ticker validation and search.
- Account equity history is cached separately under
  `~/.cache/alpacanvas/equity` (respects `XDG_CACHE_HOME`). Files are scoped
  to the account and environment and stored `0600`; manage them with
  `alpa cache equity path|stats|clear` or the settings dialog.
- Watchlists, the selected symbol, timeframe, feed, chart/account/quote
  polling cadences, chart auto-scale and extended-hours preferences, chart
  view, equity range, custom dates, cashflow-adjustment toggle, equity
  extended-hours toggle, text size, keybinds, the selected look, and the
  selected theme are stored in `~/.config/alpa/ui.toml` (non-secret, `0600`).
  Custom themes live in `~/.config/alpa/themes/`.

See [`docs/auth.md`](docs/auth.md) for the auth design and
[`docs/oauth.md`](docs/oauth.md) for OAuth setup, limits, and troubleshooting.

See [`CHANGELOG.md`](CHANGELOG.md) for user-facing changes and
[`docs/releasing.md`](docs/releasing.md) for the release process. Scripted UI
checks can use the opt-in developer actions described in
[`docs/dev-actions.md`](docs/dev-actions.md).

## Notes

- OAuth tokens work for REST but **cannot** authenticate market-data
  websockets; streaming requires API keys. OAuth is also paper-only, matching
  Alpaca's official CLI.
- Historical charts should use `feed=iex` on the free plan.
- Crypto pairs use Alpaca's slash form (`BTC/USD`); the feed setting does not
  apply to crypto requests.
- `unrealized_plpc` from Alpaca is a fraction; renderers multiply by 100.
- The screenshot uses a local mock server with synthetic bars; it is not
  investment data.
