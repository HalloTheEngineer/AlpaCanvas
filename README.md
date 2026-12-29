<p align="center">
  <img src="packaging/markets.alphacanvas.AlpaCanvas.svg" width="84" height="84" alt="AlpaCanvas icon">
</p>

<h1 align="center">AlpaCanvas</h1>

<p align="center"><b>A native market dashboard for Alpaca.</b><br>
Live charts, watchlists, research, and account context in one calm window.<br>
Rust · GTK4 · read-only by construction</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0f766e?style=flat-square" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20x86--64-0f766e?style=flat-square" alt="Platform: Linux x86-64">
  <img src="https://img.shields.io/badge/Rust-2021-0f766e?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021 edition">
  <img src="https://img.shields.io/badge/GTK-4-0f766e?style=flat-square" alt="GTK 4">
  <img src="https://img.shields.io/badge/market_data-read--only-0f766e?style=flat-square" alt="Market data: read-only">
  <a href="https://github.com/HalloTheEngineer/AlpaCanvas/releases"><img src="https://img.shields.io/github/v/release/HalloTheEngineer/AlpaCanvas?style=flat-square&color=0f766e" alt="Latest release"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="#development">Development</a> ·
  <a href="https://github.com/HalloTheEngineer/AlpaCanvas/releases">Releases</a>
</p>

<br>

<p align="center">
  <img src="docs/screenshot.png" alt="AlpaCanvas with a native candlestick chart, watchlist, and account summary using synthetic fixture data" width="880">
</p>

<p align="center">Six chart presentations, thirteen indicator families, and sandboxed Pine-like scripts.<br>
No order-submission code. The screenshot uses synthetic fixture data.</p>

<table align="center">
  <tr>
    <td align="center" width="240"><a href="docs/chart.md"><b>Native GTK4</b></a><br><sub>Rust desktop, not Electron</sub></td>
    <td align="center" width="240"><b>Read-only</b><br><sub>market data and account context</sub></td>
    <td align="center" width="240"><a href="docs/development.md"><b>Offline tested</b></a><br><sub>mock data and real GTK suites</sub></td>
  </tr>
</table>

## Install

### Linux x86-64

Download both files from the [latest release](https://github.com/HalloTheEngineer/AlpaCanvas/releases/latest), then:

```bash
sha256sum -c alpacanvas-0.83.0-x86_64-linux.tar.gz.sha256
tar -xzf alpacanvas-0.83.0-x86_64-linux.tar.gz
cd alpacanvas
./install.sh
alpa
```

<sub>Installs the binary, desktop entry, AppStream metadata, and icon under `~/.local` · override with `PREFIX=/usr/local` · ensure `~/.local/bin` is on `PATH`</sub>

<details>
<summary><b>Build from source</b></summary>
<br>

```bash
cargo build --release --locked
packaging/install-local.sh
alpa gui
```

The source install also defaults to `~/.local`; override it with `PREFIX=/usr/local`.
The release binary is a stripped x86-64 ELF built with thin LTO. GitHub Releases
are the supported distribution. The optional Flatpak manifest lives in
[the packaging directory](https://github.com/HalloTheEngineer/AlpaCanvas/tree/main/packaging);
Flathub publishing is not planned.

</details>

<details>
<summary><b>Dependencies and headless build</b></summary>
<br>

Rust 1.89 or later is required. The GUI needs GTK 4, WebKitGTK 6.0, and `lld`
development files. On Debian/Ubuntu, install `libgtk-4-dev`,
`libwebkitgtk-6.0-dev`, and `lld`; on Arch, install `gtk4`,
`webkitgtk-6.0`, and `lld`.

```bash
cargo build                       # GUI and CLI
cargo build --no-default-features # headless CLI only, no GTK
cargo test
```

</details>

## Features

<table>
  <tr>
    <td width="50%" valign="top"><b>Charts that stay raw</b><br>Six price presentations, thirteen indicator families, sandboxed Pine-like scripts, drawings, Volume Profile, and Bar Replay. <a href="docs/chart.md">Chart guide</a></td>
    <td width="50%" valign="top"><b>Watchlists with less busywork</b><br>Live quotes, global multi-field sorting, independent manual orders, optional motion, and debounced scroll selection. <a href="docs/watchlists.md">Watchlist guide</a></td>
  </tr>
  <tr>
    <td valign="top"><b>Research in one workspace</b><br>Run bounded evidence-backed agent research with local ratings and history, then restore charts, screeners, news, and overviews together. <a href="docs/research.md">Research guide</a> · <a href="docs/tabs.md">Workspaces</a></td>
    <td valign="top"><b>Account context</b><br>Equity and cashflow-adjusted performance, positions, open orders, extended hours, benchmarks, and local price alerts. <a href="docs/equity.md">Equity guide</a></td>
  </tr>
  <tr>
    <td valign="top"><b>Native and themeable</b><br>Classic and TradingView-style looks, persistent layouts, bundled fonts, community themes, and remappable shortcuts. <a href="docs/settings.md">Settings guide</a></td>
    <td valign="top"><b>Read-only and reproducible</b><br>No order-submission path. Synthetic mocks and real-GTK suites exercise the UI without credentials. <a href="docs/development.md">Development guide</a></td>
  </tr>
</table>

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <a href="docs/chart.md"><img src="docs/heikin-ashi.png" width="480" alt="Heikin Ashi chart with raw indicators and dual crosshair readouts"></a>
      <p><b>Charts and raw analysis.</b><br><sub>Six presentations with shared indicators, drawings, and scaling.</sub></p>
    </td>
    <td width="50%" align="center">
      <a href="docs/watchlists.md"><img src="docs/watchlist-sorting.png" width="480" alt="Global watchlist sorting popover with Symbol and ASC selected"></a>
      <p><b>Sorting and motion.</b><br><sub>Global fields, ASC/DESC controls, and independent manual orders.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="docs/screener.md"><img src="docs/screener-narrow.png" width="480" alt="AlpaCanvas stock screener in a narrow window"></a>
      <p><b>Screener.</b><br><sub>Local Alpaca or TradingView data with saved screens and chart drill-down.</sub></p>
    </td>
    <td width="50%" align="center">
      <a href="docs/news.md"><img src="docs/news.png" width="480" alt="Native AlpaCanvas news reader"></a>
      <p><b>Native news.</b><br><sub>Merged headlines and a native reader with WebKit fallback.</sub></p>
    </td>
  </tr>
</table>

## More

<details>
<summary><b>Charts, indicators, and analysis</b></summary>
<br>

- Candlesticks and volume for 1Min / 5Min / 15Min / 1Hour / 1Day, with filled,
  hollow, OHLC, Heikin Ashi, raw-close Line, and raw-close Area presentations.
  Indicators and volume remain raw; Heikin Ashi crosshairs show HA and raw OHLC.
- Thirteen native indicator families: SMA, EMA, WMA, VWAP, RSI, MACD, Bollinger
  Bands, ATR, volume MA, Supertrend, Ichimoku, Williams Vix Fix, and Ultimate.
- Sandboxed Pine-like scripts support up to 48 drawing calls, bar-by-bar state,
  `if`/`var`/`switch`, `:=` reassignment, plot styles, levels, fills, typed
  drawing objects, generated input controls, overlays, and four fixed stacked
  panes. See [the indicator guide](docs/indicators.md) and [the Pine guide](docs/pine.md).
- Session-only Bar Replay selects a loaded bar, steps or plays at four speeds,
  and restores the exact live view. Replay prefixes isolate candles, indicators,
  scripts, drawings, measuring, crosshair values, and refreshes from later data.
- Volume Profile supports visible and two-anchor fixed ranges, approximate OHLCV
  allocation, up/down histograms, POC/value-area levels, and replay isolation.
- Scroll to zoom, drag to pan, and press `F` to fit. Auto scale, manual ranges,
  logarithmic scaling, extended sessions, crosshair readouts, measuring, and
  persistent drawings share the same viewport. With **Auto** off, `Ctrl+scroll`
  zooms around the pointer and the price axis can be dragged to rescale it.
- Configurable latest-candle offset leaves blank slots on the right while
  preserving tab-relative pan/zoom positions across Fit, live updates, and Replay.
- Historical loading continues while panning, up to 5,000 bars per symbol and
  timeframe. Shift-click measures price, percentage, bar-count, and duration
  differences. Drawings support move, resize, delete, undo/redo, and styling.
- Invalid tickers show a dedicated placeholder. Optional position-entry and
  open-order price levels include stop and limit orders. A live candle countdown
  and round ticker logos are available; see [the logo guide](docs/logos.md).

</details>

<details>
<summary><b>Watchlists and workspace</b></summary>
<br>

- Multiple named watchlists use either the Classic header or the TradingView-style
  `● <name> ▾` picker. Add the current symbol with **+**, create lists from the
  rail, and rename or delete entries with a right-click.
- Rows show a round logo, symbol, last price, daily change, and extended-hours
  change. Drag the **Last | Chg%** and **Chg% | Ext** boundaries to resize columns;
  widths are clamped and persisted in `ui.toml`.
- Global sorting covers symbol, live quote, volume, technical, and return fields
  with ASC/DESC controls. Missing values stay last, ties use symbol order, and
  each list keeps an independent manual order. Dragging while sorted restores Manual.
- Advanced metrics load asynchronously from local Alpaca calculations or
  exact-symbol TradingView scanner requests, with loading and provider status.
- Optional animations slide committed list pages and ease explicit sort changes.
  Live-quote and metric-arrival re-sorts remain immediate.
- Closed custom dropdowns and pickers preview scroll choices immediately and
  commit the final choice after 150 ms; clicks remain immediate.
- Drag rows to reorder, press `Delete` or right-click to remove, and use symbol
  search without changing a watchlist unless **+** is clicked. Quotes are seeded
  from a shared store, with optional green/red change flashes.
- Tab workspaces keep multiple charts, the account curve, heatmap, screener,
  news, and overviews together and restore them on launch. Opening another chart
  tab preserves the previous tab's latest viewport. See [the tabs guide](docs/tabs.md).

</details>

<details>
<summary><b>Desktop, appearance, and shortcuts</b></summary>
<br>

- Borderless custom chrome is shared by the main window, Settings, About, alerts,
  sign-in, prompts, and the full positions/orders window. Set
  `ALPA_NATIVE_DECORATIONS=1` for native title bars.
- Classic and TradingView-style looks offer collapsible panes, fixed rails, and
  draggable dividers. Window size, maximized state, pane state, selected list,
  tabs, and scroll positions persist in `ui.toml`. See [the layout guide](docs/layout.md)
  and [the looks guide](docs/looks.md).
- Remappable keyboard shortcuts include conflict detection and per-action reset;
  defaults cover search, timeframes, Chart/Equity, refresh, Settings, and the
  developer panel. See [the keybind guide](docs/keybinds.md).
- Built-in themes, twelve community presets, a TradingView-inspired palette, and
  a custom color editor support per-token colors, transparency, live preview,
  import/export, and safe TOML validation. See [the theme guide](docs/themes.md).
- Bundled Inter, IBM Plex, Source Sans 3, Geist, JetBrains Mono, Fira Code, and
  Source Code Pro families include interface and numeric presets. Text size is
  adjustable from 100–150%. See [the font guide](docs/fonts.md).
- The developer network panel shows sanitized HTTP/WebSocket events, latency and
  throughput counters, filters, pause/clear, and JSONL export. Settings groups
  market data, feeds, refresh cadences, appearance, themes, keybinds, and caches.

</details>

<details>
<summary><b>Account, research, and alerts</b></summary>
<br>

- Account strip with equity, day P&L, buying power, positions, and market clock;
  positions and open-orders tables include live P&L and chart drill-down.
- Equity ranges include 1D / 1W / 1M / 3M / 1Y / ALL, custom dates, crosshair
  detail, cashflow-adjusted performance, drawdown, volatility, win rate, monthly
  returns, and an optional SPY benchmark. See [the equity guide](docs/equity.md).
- Optional extended-hours reporting, shaded chart sessions, session separators,
  and dashed live-price lines use the same session-aware quote data as watchlists.
- Stock screener supports TradingView and local Alpaca providers, fundamentals
  and technical filters, relative volume, 52-week range, trailing returns,
  returns versus SPY, saved screens, paging, and chart drill-down. See
  [the screener guide](docs/screener.md).
- Movers shows the anonymous Webull daily gainers and losers ranking, display
  only, with session and fetch times and exact-listing drill-down. See
  [the movers guide](docs/movers.md) and, for the source itself,
  [the Webull guide](docs/webull.md).
- Calendar lists watchlist earnings, ex-dividend, and split dates in one order,
  and offers opt-in U.S.-wide earnings, split, and ex-dividend views with their
  page counts and coverage stated. See [the calendar guide](docs/calendar.md).
- Market heatmap supports curated indices, named custom lists, and live portfolio
  maps with selectable sizing/coloring, share-class deduplication, sector grouping,
  deep zoom, and chart drill-down. See [the heatmap guide](docs/heatmap.md).
- Read-only News merges Alpaca, TradingView, and RSS/Atom headlines with filters,
  persisted read state, opt-in notifications, and a native article reader with
  WebKit fallback. See [the news guide](docs/news.md).
- Per-stock overviews include sparkline, snapshot, fundamentals, technicals,
  company profile, peers, insiders, news, and earnings. See
  [the overview guide](docs/overview.md).
- Bounded evidence-backed Research uses the configured cloud provider and
  Finnhub, with deterministic ratings, local history, and configurable 1–30
  minute deadlines. **Settings → AI** manages provider/model selection and credentials.
  See [the Research guide](docs/research.md).
- Local one-shot price alerts provide desktop notifications and persistent history.
  See [the alerts guide](docs/alerts.md).

</details>

<details>
<summary><b>Authentication and data sources</b></summary>
<br>

Click the key icon in the desktop header or run `alpa gui --sign-in`:

- **API keys** (recommended): full features, including the live WebSocket.
- **Browser OAuth**: paper only, REST only. Charts refresh on a polling interval
  because Alpaca does not accept OAuth on market-data WebSockets.

Both modes validate before saving and reconnect without restarting. See
[the OAuth guide](docs/oauth.md) to register an app and configure client credentials.

```bash
alpa login                 # prompts for API key + secret, paper account
alpa login --oauth         # browser OAuth, paper + REST only
alpa login --live          # API keys for the live account
alpa doctor                # config, credential source, connectivity
alpa verify                # account, clock, positions, orders, equity, bars, websocket
```

Environment keys override profiles:

```bash
export ALPACA_API_KEY=PK...
export ALPACA_SECRET_KEY=...
alpa account
```

Precedence is atomic: environment key pair → profile OAuth token → profile key pair.
Paper is the default; only `ALPACA_LIVE_TRADE=true` (exact value) or `live = true`
in a profile selects the live API. `alpa verify` is the fastest end-to-end credential
check; see [the paper-account runbook](docs/paper-run.md).

The chart uses IEX by default. Choose **Settings → Market data → Source → TradingView**
for unofficial TradingView bars and watchlist quotes. Optional `alpa tv login` adds
an account session and plan entitlements; guest mode remains available. Alpaca account,
positions, orders, and equity data stay on Alpaca. See
[the TradingView guide](docs/tradingview.md).

</details>

<details>
<summary><b>CLI</b></summary>
<br>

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

# Unofficial TradingView guest data and account session
alpa tv resolve NASDAQ:AAPL
alpa tv history CRYPTO:BTCUSD --resolution 1D --count 30
alpa tv quote NASDAQ:AAPL CRYPTO:BTCUSD
alpa tv search apple
alpa tv stream CRYPTO:BTCUSD --resolution 1 --seconds 15 --quote CRYPTO:BTCUSD
alpa tv login                 # browser sign-in; add --2fa-code CODE if prompted
alpa tv status
alpa tv logout
```

Add `--json` to any read command. On a headless machine, bare `alpa` prints the
command list; use `alpa gui` for the explicit desktop form and
`alpa gui --sign-in` to open sign-in at startup.

</details>

<a name="development"></a>
<details>
<summary><b>Build, test, and offline UI development</b></summary>
<br>

Use `scripts/check-fast.sh` for the day-to-day loop and `scripts/check.sh` for
the full release gate. See [the development guide](docs/development.md) for the UI
harness, developer actions, and test shortcuts.

The screenshot and layout tests run without credentials using the bundled mock
server with synthetic data and a fixed seed:

```bash
python3 tools/mock_alpaca.py &   # requires the Python websockets package
export ALPACA_API_KEY=PKMOCK ALPACA_SECRET_KEY=SKMOCK
export ALPACA_BASE_URL=http://127.0.0.1:8765
export ALPACA_DATA_URL=http://127.0.0.1:8765
export ALPACA_STREAM_URL=ws://127.0.0.1:8766
export ALPA_SECRET_BACKEND=file   # keep mock credentials out of the real keyring
alpa gui
```

The mock rejects the wrong key pair on HTTP and WebSocket, exercising authentication
failures too. For repeatable checks, `tools/ui/start.sh --reset` boots the display,
mock, and fixtures; `tools/ui/smoke.sh` verifies the news reader and fonts offline.
Scripted checks can use the opt-in actions in
[the developer-action reference](docs/dev-actions.md).

</details>

<details>
<summary><b>Storage</b></summary>
<br>

- `~/.config/alpa/config.toml` (override with `ALPA_CONFIG_DIR`) and
  `~/.config/alpa/profiles/<name>.toml`.
- Secrets use the OS keyring when available, with an owner-only `0600` file
  fallback and a visible warning. Force a backend with `--secrets keyring|file`
  or `ALPA_SECRET_BACKEND`; the choice is recorded in the profile.
- Historical bars are cached under `~/.cache/alpacanvas/bars` (respecting
  `XDG_CACHE_HOME`), keyed by market, symbol, timeframe, feed, and adjustment,
  and pruned to 256 files / 50 MB. Manage them with `alpa cache path|stats|clear|prune`.
- The active equity and crypto asset list is cached for 24 hours under
  `~/.cache/alpacanvas/assets.json` for validation and search.
- Account equity history is cached separately under `~/.cache/alpacanvas/equity`,
  scoped to account and environment with `0600` files. Manage it with
  `alpa cache equity path|stats|clear` or Settings.
- Watchlists, selected symbol/timeframe, polling cadences, chart preferences,
  equity options, text size, keybinds, look, theme, and layout are stored in
  `~/.config/alpa/ui.toml` (non-secret, `0600`). Custom themes live in
  `~/.config/alpa/themes/`.

See [the auth design](docs/auth.md), [the OAuth guide](docs/oauth.md), and
[the cache guide](docs/cache.md).

</details>

<details>
<summary><b>Architecture</b></summary>
<br>

| Path | Purpose |
| --- | --- |
| `crates/domain` | Market/account types. Decimal money, no I/O. |
| `crates/alpaca` | Auth resolution, secret storage, REST and WebSocket clients. |
| `crates/chart` | Pure chart geometry: scales, candles, ticks, and hit-testing. |
| `crates/indicators` | Pure indicator math, warm-up, and incremental state. |
| `crates/pine` | Sandboxed Pine-like compiler and evaluator; no I/O. |
| `crates/tradingview` | Unofficial TradingView guest data and CLI probes; opt-in. |
| `crates/llm` | Provider-independent LLM contracts and OpenAI-compatible transport. |
| `crates/agent` | Bounded tool runner with cancellation and partial history. |
| `crates/research` | Evidence, deterministic scoring, curated web tools, and local run storage. |
| `apps/alpaca` | `alpa` binary: CLI commands and the GTK4 desktop shell. |

See [the architecture guide](docs/architecture.md) for the module map, data flow,
and ownership rules.

</details>

## Documentation

| Document | Content |
| --- | --- |
| [Chart](docs/chart.md) · [Indicators](docs/indicators.md) · [Pine](docs/pine.md) | Presentations, navigation, Replay, Volume Profile, indicators, and scripts. |
| [Watchlists](docs/watchlists.md) · [Layout](docs/layout.md) · [Looks](docs/looks.md) · [Tabs](docs/tabs.md) | Sorting, quotes, animations, panes, columns, and workspace persistence. |
| [Research](docs/research.md) · [Screener](docs/screener.md) · [Movers](docs/movers.md) · [Calendar](docs/calendar.md) · [Heatmap](docs/heatmap.md) · [News](docs/news.md) · [Overview](docs/overview.md) | Evidence-backed agent reports, research and market views, and chart drill-down. |
| [UI components](docs/components.md) | Shared card, metric, notice, badge, form, and responsive-layout primitives. |
| [Equity](docs/equity.md) · [Auth](docs/auth.md) · [OAuth](docs/oauth.md) | Account analysis, credential storage, and sign-in limits. |
| [Settings](docs/settings.md) · [Themes](docs/themes.md) · [Fonts](docs/fonts.md) · [Keybinds](docs/keybinds.md) | Appearance, themes, text, and shortcuts. |
| [Development](docs/development.md) · [Architecture](docs/architecture.md) · [Releasing](docs/releasing.md) | Build loops, module ownership, UI harness, and releases. |
| [Webull guest data](docs/webull.md) | Opt-in capabilities, what was verified, and the permission status that gates release. |
| [Changelog](CHANGELOG.md) · [Developer actions](docs/dev-actions.md) · [Cache](docs/cache.md) | User-facing changes, scripted UI checks, and cache management. |

## Notes

- OAuth tokens work for REST but **cannot** authenticate market-data WebSockets;
  streaming requires API keys. OAuth is paper-only, matching Alpaca's official CLI.
- Historical charts should use `feed=iex` on the free plan. SIP requires a
  market-data subscription.
- Crypto pairs use Alpaca's slash form (`BTC/USD`); legacy `BTC-USD` watchlist
  entries migrate automatically. The feed setting does not apply to crypto requests.
- `unrealized_plpc` from Alpaca is a fraction; renderers multiply it by 100.
- TradingView data is unofficial and may be delayed. Alpaca and TradingView return
  windows can differ, and unsupported metrics remain missing rather than becoming zero.
- Screenshots use a local mock server with synthetic bars; they are not investment data.

## License

AlpaCanvas is free software under the [MIT License](LICENSE).

<br>

<p align="center">
  <img src="packaging/markets.alphacanvas.AlpaCanvas.svg" width="32" height="32" alt="">
</p>
