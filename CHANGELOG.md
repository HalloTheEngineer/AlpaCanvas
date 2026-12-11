# Changelog

## 0.39.1 — 2026-12-11

### Changed

- Internal code cleanup only. No behavior or settings change.

### Improved

- Split the watchlist row builder into `watchlist_row.rs` and the
  `watchlist.delete_symbol` key handling into a helper, taking
  `watchlist.rs` from 800 to 680 lines.
- Moved the portfolio, equity-history, and benchmark update handlers into
  `updates_equity.rs`, taking `updates.rs` from 793 to 683 lines.
- Moved the watchlist quote flush and the one-second account tick out of
  `build()` into `timers.rs`, taking `mod.rs` from 800 to 778 lines.

## 0.39.0 — 2026-12-11

### Added

- Up to three keys per action, edited as binding chips: click a chip to
  replace it, use `+` to add another, and `×` to remove a binding.
- Explicit positions/orders and watchlist pane toggles, with defaults
  `Ctrl+Shift+P` and `Ctrl+Shift+W`. Each opens a closed pane, closes it only
  when it is open and focused, and otherwise focuses it without closing.
- Remappable watchlist-row deletion as `watchlist.delete_symbol`, defaulting
  to `Delete`, while a selected drawing still takes precedence.

### Improved

- Resetting one action restores all of its defaults; reset-all restores every
  action.
- New bindings are checked for conflicts across all keys already assigned to
  an action, and each action is capped at three keys.
- Watchlist deletion is ignored while an editable field has focus, so typing
  `Delete` does not remove rows.

### Notes

- `Delete` is shared by drawing deletion and watchlist deletion; focus decides
  which action runs.
- The keybind editor is split into its own module to keep files under the
  800-line limit.

## 0.38.0 — 2026-12-06

### Added

- `hline()` horizontal levels in price overlays and separate panes, with
  solid, dashed, and dotted styles, named colors, and widths.
- `fill()` translucent bands between two series, with a named color.
- `offset=` on `plot()` and `plotshape()` calls from -500 to 500 bars.
- `stdev()`, `barssince()`, `valuewhen()`, `rising()`, and `falling()`
  series functions, with `ta.` aliases.
- Documentation and examples for RSI levels and Bollinger band fills.

### Improved

- Levels, fills, plots, and markers share the four-drawing cap; levels and
  fills do not add numeric legend values.
- Constant level prices, offsets, styles, and colors are validated at compile
  time.
- Offset series are clipped at the chart edges, and shifted markers anchor to
  the bar where they are drawn.

### Notes

- `fill()` takes two series expressions rather than Pine plot handles.
- Marker text and size, `bgcolor`, `barcolor`, `plotchar`, hex colors, and
  `color.new` remain unsupported.
- Scripts remain sandboxed and read-only: no loops, arrays, `security()`,
  strategies, alerts, recursion, or order entry.

## 0.37.0 — 2026-12-06

### Added

- Per-plot `color`, `width`, and `style` arguments on script `plot()` calls:
  line, step line, histogram, cross, and circle styles.
- A named color palette: `color.red`, `color.green`, `color.blue`,
  `color.orange`, `color.yellow`, `color.purple`, `color.gray`,
  `color.teal`, and `color.white`.
- `plotshape()` markers for script conditions, with circle, square, up/down
  triangle, and cross shapes placed above or below price bars.
- A styled crossover example in the script documentation.

### Improved

- Plot styles and colors are validated at compile time, so invalid constants
  and out-of-range widths stay in the editor with a diagnostic.
- `plot()` and `plotshape()` share the four-drawing cap. Markers do not add
  numeric values to the chart legend.
- Scripts without the new arguments render exactly as before.

### Notes

- `plotshape()` is overlay-only. Marker text, marker size, offsets,
  `location.absolute`, area fills, line breaks, hex colors, and `color.new`
  are unsupported.
- Scripts remain sandboxed and read-only: no loops, arrays, `security()`,
  strategies, alerts, `plotchar`, recursion, or order entry.

## 0.36.1 — 2026-12-06

### Fixed

- Chart session annotations now follow recurring NYSE holidays. Holiday bars
  are classified as closed, so shading and PRE/OPEN/POST markers no longer
  use regular weekday windows on market holidays.
- Scheduled early closes now end regular trading at 13:00 ET and after-hours
  at 17:00 ET on July 3, the day after Thanksgiving, and Christmas Eve.
- Weekend-observed holidays shift to the correct weekday, including the
  New Year's Day rule that leaves the preceding Friday open.

### Notes

- The calendar covers recurring NYSE holidays and scheduled early closes,
  including Juneteenth from 2022. Unscheduled closures such as national days
  of mourning are not represented.
- Data providers, account handling, and session behavior on normal days are
  unchanged.

## 0.36.0 — 2026-12-06

### Added

- Typed `input.int`, `input.float`, `input.bool`, and `input.source`
  declarations in Pine-like scripts, with optional titles, bounds, and steps.
- Generated input controls in the script editor for every declaration. The
  controls rebuild when the script's inputs change and save their values with
  the indicator.
- Persisted script input values in `ui.toml` under `[indicators.inputs]`,
  matched to declarations by variable name.

### Improved

- Startup and script edits reconcile saved values with the compiled script:
  missing inputs use their declared defaults, and unknown, mistyped, or
  out-of-range values are dropped with a warning.
- Hand-written TOML may use whole-number floats for integer inputs and
  integers for float inputs; values are normalized to the declared type.
- The starter script now uses `input.int` for its period.

### Notes

- Inputs are limited to 12 per script; string, color, timeframe, and symbol
  inputs remain unsupported.
- Nested `input.*` calls are rejected at compile time; declarations must be
  direct top-level assignments.
- Scripts remain sandboxed and read-only. No loops, arrays, `security()`,
  strategies, `plotshape`, alerts, recursion, or order entry.

## 0.35.0 — 2026-12-06

### Added

- A sandboxed **Script** indicator type with custom price overlays or separate panes, up to four plots, automatic plot colors, and a multiline editor in the indicator manager.
- A Pine-like language subset: `indicator()`, variable assignments, arithmetic, comparison and boolean operators, ternaries, constant series history (`close[1]`), and built-ins for SMA, EMA, RMA, WMA, RSI, highest, lowest, sum, ATR, change, crossover, crossunder, `nz`, `na`, and element-wise math.
- Script validation at save time with compile and evaluation diagnostics, including 1-based line and column locations.
- Script persistence in `ui.toml` as `kind = "script"` with source and overlay metadata. Startup drops scripts that no longer compile, logs a warning, and restores titles and pane placement from `indicator()`.
- A new pure `alpa-pine` crate for lexing, parsing, evaluation, and diagnostics.

### Improved

- The chart cache compiles scripts once per configuration and re-evaluates them when the latest bar changes, alongside native incremental calculators.
- Scripts with `overlay=false` join the stacked-pane limit and layout; overlays share the price pane. Legends, live values, and the selected color and width work the same as native indicators.
- The indicator manager now lists nine built-in families plus Script, and explains the supported subset in the editor.

### Notes

- Phase 1 is GUI-only: there is no script CLI probe and no `input.*` support.
- Loops, arrays, `security()`, `strategy`, `plotshape`, alerts, user-defined functions, recursion, and reassignment are unsupported and rejected with diagnostics. This is not a full Pine Script interpreter.
- No order entry. AlpaCanvas remains read-only.

## 0.34.0 — 2026-12-06

### Added

- Technical depth in the stock screener: 10-day average volume, relative volume, 52-week high and low, percent off the 52-week high, SMA/MACD columns, and a **Trend** filter for Local scans.
- Local universe now includes Alpaca's daily gainers and losers in addition to watchlists, positions, and most-active stocks.
- New CLI filter and sort fields: `average_volume`, `relative_volume`, `week52_high`, `week52_low`, plus local-only `price_vs_sma50`, `price_vs_sma200`, `macd_histogram`, and `off_high`.
- TradingView rows now include average volume, relative volume, and the 52-week high and low; the screener shows RVOL and percent off high for both providers.

### Improved

- The screener table adapts its columns to the active provider, showing fundamentals for TradingView and technicals for Local.
- Sort options now include SMA50, SMA200, MACD, and relative volume.
- The local CLI table prints technical columns instead of blank fundamental columns.

### Notes

- Derived technical filters (price vs SMA, MACD histogram, percent off high) remain Local-only because the TradingView scanner cannot filter them.
- No order entry. AlpaCanvas remains read-only.

## 0.33.0 — 2026-12-06

### Added

- A **Local (Alpaca)** screener provider. It scans the selected symbol, watchlists, open positions, and Alpaca's top 100 most-active stocks, capped at 150 symbols.
- Daily-bar RSI(14), SMA50, SMA200, and MACD(12,26,9) for local rows, with price and change from Alpaca snapshots and volume from the most-actives list.
- A provider switch in the screener dialog, persisted in `ui.toml` and with every saved screen.
- `alpa screen --provider local` with `--symbols` for extra tickers and `--feed` for the market-data feed.

### Improved

- Local mode disables fundamentals and sector filters and rejects unsupported filters or sorts with a clear message instead of dropping them silently.
- Saved screens restore their provider, filters, and sort together.

### Notes

- TradingView remains the default provider, so existing screens behave as before.
- The local universe is bounded by design and is technical-only. Market cap, P/E, dividend yield, sector, and recommendation data stay on TradingView.
- No order entry. AlpaCanvas remains read-only.

## 0.32.0 — 2026-12-05

### Added

- A **Stock screener** dialog with market cap, price, volume, change, P/E, dividend yield, RSI, and sector filters, plus sorting and 100-row paging.
- Saved screens in `ui.toml`: name the current filters and reload them later, up to 20 screens.
- Click-through from a scan result to the chart.
- `alpa screen` with first-class filter flags, a generic repeatable `--filter field:op:value`, sorting, paging, and JSON output.
- A provider-neutral screener model in `alpa-domain` and a TradingView scanner provider in `alpa-tradingview`, with scan traffic in the developer network panel.

### Improved

- Scans are limited to NASDAQ, NYSE, and AMEX, keeping ordinary stocks and ADRs while excluding preferred and depositary shares, funds, and OTC listings.
- Reader-facing warning states that the scanner is unofficial and may be delayed.

### Notes

- The screener is always available and clearly labelled, unlike the opt-in TradingView chart feed. No credentials are required.
- The screener is read-only and does not submit orders.

## 0.31.0 — 2026-12-05

### Added

- RSS/Atom feeds in the News view. Add feed URLs in Settings, filter by source with **RSS feeds**, and enable/disable individual feeds. The parser also accepts JSON Feed.
- Background news polling with a configurable interval (2–30 minutes, default 5). Provider failures stay isolated and unchanged feeds are skipped with ETag/If-None-Match.
- Opt-in desktop notifications for new matching stories, with burst coalescing, a minimum gap, an hourly cap, quiet hours in local time, and a test notification.
- `alpa news --source rss` and repeatable `--feed URL` for ad-hoc feed probes.
- A **Feed HTTP** source in the developer network panel.

### Improved

- Refreshing the News view keeps stories from providers that return no new items, instead of replacing the list with only the latest response.
- Stories already present on first launch are marked seen silently, so enabling notifications does not replay old headlines.
- Split the oversized engine session loop into smaller included files and removed the last 800-line allowlist entry.

### Notes

- Notifications are off by default and only deliver while AlpaCanvas is running.
- TradingView news remains unofficial and may be delayed. Private TradingView account news is still deferred.
- No order entry. AlpaCanvas remains read-only.

## 0.30.0 — 2026-12-05

### Added

- An in-app **News** dialog. It merges Alpaca and TradingView headlines, deduplicates stories by id or canonical URL, and filters by selected symbol, watchlist symbols, provider, and keyword.
- News read state. Opening a story or using **Mark all read** persists read ids in the config directory with a 1,000-story cap.
- `alpa news` for CLI probes. `--source all|alpaca|tradingview` selects the provider and `--limit` caps the result count.
- Alpaca REST news support and a TradingView public news probe with symbol resolution through the provider's symbol search.

### Improved

- Provider failures are isolated: an unavailable Alpaca plan or a TradingView error no longer discards stories from the other source.
- TradingView news HTTP traffic is recorded in the developer network panel.

## 0.29.0 — 2026-12-04

### Added

- TradingView account controls in Settings. **Sign in** runs the browser login
  from the app, **Reload** applies a session created with `alpa tv login`
  without restarting, and **Sign out** clears the stored session and returns
  the engine to guest data.
- TradingView extended-hours data. `alpa tv history` and `alpa tv stream`
  accept `--extended`, and the GUI **Ext** toggle refetches history and
  resubscribes the live stream with the provider's extended session.

### Fixed

- TradingView daily and intraday bars now replace the provider snapshot by
  timestamp instead of keeping a stale bar from the earlier history load. The
  `1d` chart updates again as the session progresses.
- The latest TradingView bar no longer accumulates volume on every `du` update.
  Snapshots replace the cumulative volume instead of adding to it.
- The **Ext** toggle now works with the TradingView source. It no longer just
  filters existing bars; it asks the engine to load extended-session data.
- The chart cursor stays a crosshair inside the plot when manual price scaling
  is on, instead of switching to the dragging hand.

## 0.28.0 — 2026-12-04

### Added

- TradingView account sessions. `alpa tv login` signs in through TradingView's
  browser exchange, supports a two-factor code, refreshes the quote token with
  the saved cookies, and stores the session in the OS keyring or an owner-only
  file. `alpa tv status` and `alpa tv logout` inspect and remove it.
- The GUI uses the stored TradingView session for chart bars, watchlist quotes,
  and the live stream, shows the account and plan in Settings, and falls back
  to guest data while removing the stored session when TradingView rejects it.
- The login flow registers a temporary `tradingview://` handler and restores
  the previous handler afterwards, including `mimeapps.list` cleanup when no
  previous handler existed.

### Security

- Session tokens and cookies are redacted from `Debug` output and never
  written to logs or network previews.
- Sessions are stored through the configured secret backend, with the same
  keyring-first and 0600-file fallback as Alpaca credentials.

## 0.27.0 — 2026-12-04

### Added

- The TradingView source now streams live chart bars and watchlist quotes over
  one persistent guest socket instead of polling. The stream reconnects with
  capped backoff and resubscribes to the selected chart and watchlist, and the
  header shows `● streaming · TradingView`.
- GUI symbol search uses TradingView's public directory while the TradingView
  source is selected. Results are debounced, filtered to stocks, funds, DRs,
  and crypto, and mapped to provider-neutral symbols such as `AAPL` and
  `BTC/USD`.
- `alpa tv stream` probes live bars and quotes from the CLI.
- The developer network panel records TradingView search requests and guest
  socket events, with separate source labels and counters.

### Changed

- TradingView chart history is now a safety-net reconciliation every 5 minutes
  while the market is live (15 minutes when closed) instead of the normal chart
  refresh interval. Watchlist quote polling is disabled for TradingView while
  the stream is connected.
- Partial TradingView quote frames are merged per symbol so the change
  percentage survives last-price-only ticks.
- Live trade and bar updates are applied while TradingView is selected; they
  were previously dropped to keep Alpaca streams out of the guest chart.

## 0.26.0 — 2026-12-04

### Added

- The live price tag now shows a second line with the time remaining in the
  current candle, for example `10h 22m left`. Crypto daily, weekly, and
  monthly candles count down to their UTC boundary, equity daily candles count
  down to the next weekday 16:00 ET close, and intraday candles count down to
  the next bar boundary. The tag updates every second even when no trade
  arrives.

### Fixed

- Crypto daily, weekly, and monthly candles now use UTC boundaries, matching
  Alpaca's crypto bar timestamps. A live BTC/USD trade no longer creates a
  duplicate daily candle, and weekly and monthly candles align to the same
  UTC periods as the historical series. Equity candles keep their New York
  boundaries.

## 0.25.3 — 2026-12-04

### Fixed

- The chart no longer reserves a permanent blank gutter at the right edge.
  Candles fill the plot up to the price axis, and chart panning uses the real
  candle slot width so the series tracks the pointer instead of lagging behind.
- Pre-market and after-hours now use the normal live polling cadence for chart
  bars and watchlist quotes instead of the slower closed-market intervals.
- The dashed extended-hours price line is kept inside the automatic price
  range, so a pre-market or after-hours quote that moves outside the regular
  session's range remains visible.
- Equity quotes keep the snapshot's previous close as a fallback when the
  session-close lookup is unavailable, and the latest minute bar is used when
  the snapshot has no latest trade. This prevents pre-market rows from showing
  `PRE +0.00%` while quotes are still settling.

### Added

- Chart auto-scaling accepts an optional live mark price so extended-hours
  quotes can extend the price range without affecting manual ranges.

## 0.25.2 — 2026-12-03

### Changed

- Scroll up now zooms in and scroll down zooms out. Ctrl+scroll uses the same
  direction on both axes while keeping the pointer-anchored behavior.

### Fixed

- Hovering a closed dropdown no longer paints the selection color behind its
  label. GTK embeds an activatable list row inside the dropdown button, and
  the base theme filled that row on hover.

## 0.25.1 — 2026-12-03

### Fixed

- Ctrl+scroll free zoom now scales the time and price axes by the same
  effective factor around a fixed pointer. Previously the price range zoomed
  in while the time window zoomed out, so the targeted point could not stay
  put.
- Wheel-in and wheel-out use reciprocal factors, so a full zoom cycle returns
  to the same time window and price range instead of drifting.
- Dropdown menus no longer paint a hover fill behind their rows. Only the
  selected row keeps its highlight.

## 0.25.0 — 2026-12-03

### Added

- **Market data source** setting: Alpaca (default) or TradingView
  (unofficial). The choice persists as `market_data` in `ui.toml`.
- TradingView chart source: guest history loads on symbol or timeframe
  changes and polls at the configured chart refresh interval.
- TradingView watchlist quotes poll every 10 seconds, with percentages taken
  from the provider's own `chp` change instead of a local regular-close
  reconstruction.
- `● polling · TradingView` connection state, with a tooltip warning that
  the source is unofficial and may be delayed.
- `dev-set-market-data alpaca|tradingview` developer action.

### Changed

- Switching the market-data source clears bars, chart caches, quotes, and
  pending quote updates before the new provider loads.
- With TradingView selected, the Alpaca stream supplies positions only; live
  Alpaca trades, live bars, and watch prices no longer drive the chart or
  watchlist.
- Settings descriptions now distinguish Alpaca streaming from TradingView
  polling.
- `docs/tradingview.md` documents the GUI source, its polling model, and its
  limits.

### Notes

- Account, positions, orders, equity, and account polling remain on Alpaca.
- The TradingView API is unofficial. Guest data may be delayed, and chart and
  watchlist data are polled rather than streamed.
- The chart **Ext** filter does not apply to TradingView history; the provider
  returns its own exchange session.

## 0.24.0 — 2026-12-03

### Added

- Experimental `alpa-tradingview` crate implementing the unofficial
  TradingView chart-data socket: UTF-16 frame codec, heartbeat echo, browser
  headers, guest session, symbol resolution, history paging, quote snapshots,
  and REST symbol search.
- `alpa tv` CLI probes: `resolve`, `history`, `quote`, and `search`, with
  human-readable and `--json` output. They work without Alpaca credentials.
- Explicit entitlement diagnostics for second and tick resolutions.
- Offline protocol tests for framing, non-ASCII payloads, bar indexing,
  duplicate updates, symbol mapping, quotes, search, and entitlements.
- `docs/tradingview.md` documenting the verified guest behaviour and limits.

### Notes

- This is a protocol spike, not a user-facing data source. Alpaca remains the
  chart and watchlist provider.
- The API is unofficial; use is subject to TradingView's terms and rate limits.

## 0.23.1 — 2026-12-03

### Added

- **Ctrl+scroll** on the price chart with **Auto** off zooms freely around the
  pointer: time stays anchored to the cursor bar and the manual price range
  scales around the cursor price.
- A right margin between the newest bar and the price axis, so live candles no
  longer sit flush against the edge. The margin is outside crosshair, measure,
  and hit-test targets.
- During pre-market and after-hours, the chart shows a dashed live-price line
  when **Ext** is off or the timeframe is **1D**, colored by session and tagged
  in the price axis.

### Changed

- The watchlist main percentage is now always the move from the previous
  regular-session close. Pre-market values carry a **PRE** tag; after-hours
  moves remain bracketed as **AH**.
- Watchlist percentages use Alpaca's exchange clock instead of wall-clock
  time, and the tooltip shows the baseline close date and feed.
- The chart canvas cursor now matches the region: crosshair over the plot,
  grab while panning, resize over the price axis, and move over drawings.

### Fixed

- Watchlist changes stay correct on early-close half-days and market holidays
  instead of showing zero or the wrong session's move.
- A missing latest close no longer silently compares against an older session;
  the after-hours bracket is withheld until today's close is available.

## 0.23.0 — 2026-12-02

### Added

- Native Rust indicator engine with SMA, EMA, WMA, VWAP, RSI, MACD, Bollinger
  Bands, ATR, and volume MA. All values are computed from the bars the chart
  displays, including the **Ext** preference.
- Chart indicator manager: add, edit, reorder, hide, and delete instances;
  per-instance color, line width, and visibility.
- Price overlays for moving averages, VWAP, and Bollinger Bands, plus fixed
  stacked panes for RSI, MACD, ATR, and volume MA. Up to four separate panes
  and 16 instances total.
- Pane legends, a shared time axis, session bands spanning every pane, and a
  crosshair that tracks across overlays and panes.
- Incremental indicator state for live trades and bar reconciliation, backed by
  a fingerprint cache that recomputes only when bars are appended, the forming
  bar is replaced, or the series is rebuilt.
- Indicator configuration persisted in `ui.toml`; invalid entries are skipped
  with a warning, IDs are de-duplicated, and pane caps are enforced on load.
- Developer actions for scripted indicator checks:
  `dev-open-indicators`, `dev-add-indicator`, `dev-clear-indicators`,
  `dev-set-hover`, and `dev-set-extended`.

### Changed

- Chart paint helpers now use theme tokens for tags, crosshair labels, handles,
  and legend backgrounds, keeping light themes readable.
- The indicator dialog fits all nine indicator families without clipping.

### Fixed

- Session marker labels no longer overlap at day boundaries where adjacent bars
  cross midnight.

## 0.22.0 — 2026-12-02

### Added

- Theme system with built-in dark, light, and high-contrast palettes plus
  Catppuccin (Mocha, Macchiato, Frappé, Latte), Atom One Dark/Light, Nord,
  Dracula, Tokyo Night, Solarized Dark/Light, and Gruvbox Dark presets.
- **Settings → Appearance** theme picker with New custom, Edit, Import, and
  Export actions.
- Custom color editor covering all 41 semantic tokens, grouped by purpose,
  with color buttons, hex values, per-token reset, reset-all, and live preview.
- TOML theme files with validated hex colors and token names, stored under
  the config directory and exported with every token filled in.
- Selected theme persisted in `ui.toml`; custom themes use
  `custom:<slug>` IDs.
- Opt-in developer D-Bus actions for scripted UI verification.

### Changed

- GTK chrome, tables, watchlists, charts, equity views, drawings defaults, and
  series colors now resolve through semantic theme tokens; structural CSS is
  generated from the active palette.
- Light themes switch GTK's preferred appearance so menus, dialogs, and file
  choosers match the canvas.
- Text-size changes reinstall the active theme instead of falling back to a
  built-in palette.

### Fixed

- Cancel, Escape, and closing the theme editor restore the previous palette;
  saving keeps the new one.
- Theme export uses the selected built-in or preset palette rather than a
  dark fallback.

## 0.21.0 — 2026-12-01

### Added

- Remappable keyboard shortcuts through a central action registry.
- **Settings → Keybinds** editor with key capture, conflict detection,
  per-action reset, and reset-all.
- Focus-aware dispatch: global actions work while typing, while app, chart,
  and equity actions stay out of editable widgets.
- Custom bindings persisted in the `[keybinds]` table in `ui.toml`.

### Changed

- Existing shortcuts now resolve through the registry with their original
  defaults, including search, settings, refresh, view switching, the developer
  panel, alerts, drawing tools, undo/redo, fit, timeframes, and equity ranges.
- Chart and equity shortcuts may share a key because only one view is active.
- Customizing an action replaces all of its default bindings; reset restores
  the complete default set.
- Watchlist row deletion, dialog Escape, and scroll-to-zoom remain fixed
  local behaviors.

## 0.20.0 — 2026-12-01

### Fixed

- Watchlist percentages no longer flip between the daily move and a stale
  chart-timeframe change. Chart bars now only provide a price fallback; the
  percentage always uses the daily session basis.
- Intraday background grid lines snap to round clock intervals such as 10:00,
  11:00, or 10:30 instead of arbitrary labels like 10:25.
- With **Auto** off, dragging the chart pans both time and price. Dragging the
  right-hand price axis still scales the range.

### Changed

- Watchlist rows show `(extended) daily` during pre-market and after-hours,
  for example `(-2.11%) +4.45%`, with each number colored by its own sign.
  During regular hours the row shows the live daily change.
- Daily and extended percentages come from cached regular-session closes read
  from the final minute of each session. After-hours waits for the current
  close before showing the bracket; pre-market compares the live price with
  the previous close.
- Crypto rows show a 24/7 daily change and never use extended brackets.

### Notes

- Session close data is cached by New York trading date and feed. Switching
  IEX/SIP clears the cache and reloads it.
- Holidays and half-days fall back to the last available session close.

## 0.19.0 — 2026-12-01

### Added

- Extended-hours charting for intraday timeframes:
  - pre-market (04:00–09:30 ET) and after-hours (16:00–20:00 ET) background
    bands,
  - dimmed extended-hours candles and volume,
  - session separators with `PRE`, `OPEN`, `POST`, and trading-day labels.
- Chart-toolbar **Ext** toggle, enabled by default, with the preference stored
  in `ui.toml`.
- Session classification uses New York local time, weekdays, and DST; crypto
  charts remain session-free and hourly-or-longer timeframes are unchanged.

### Changed

- Turning **Ext** off filters the display series without discarding the loaded
  bars, so toggling back is instant.
- Bar spacing stays index-based; overnight and weekend gaps are represented by
  session markers rather than stretched whitespace.

### Notes

- Holidays and early-close half-days still use the regular weekday windows.
- The chart preference is independent from the equity-history extended-hours
  option.
- The developer panel, mock fixtures, and documentation were updated for
  extended-hours data.

## 0.18.0 — 2026-11-30

### Added

- Developer network panel, opened with `Ctrl+Shift+D` or the title-bar
  terminal button. `ALPA_DEVTOOLS=1` opens it at startup.
- Always-on bounded capture of HTTP and WebSocket traffic:
  - REST requests, retries, responses, status, latency, and bytes,
  - WebSocket connect/auth/subscribe, incoming frames, ping/pong, reconnects,
    and errors,
  - sanitized payload previews capped at 32 KB.
- Live Overview metrics for requests, errors, retries, average/p95 latency,
  WebSocket traffic, bytes in/out, and dropped events.
- Requests and WebSocket tabs with text/error filters, detail panes, pause,
  clear, and JSONL export.
- Auth headers and auth-frame secrets are redacted; sensitive query values are
  masked.

### Changed

- `AlpacaClient` and `MarketStream` accept an optional network tap. CLI
  commands keep the no-op tap.
- The GUI engine passes the monitor to REST, asset refresh, and stream clients.
- Added `docs/developer-panel.md`.

## 0.17.0 — 2026-11-30

### Changed

- Split the largest modules into focused units:
  - `gui/mod.rs` is now a thin shell around dedicated build, topbar, layout,
    watchlist, table, update, settings, search, and rendering modules.
  - `gui/engine` is split into types, session, bars, account, quotes, streams,
    helpers, and run modules.
  - `chart_widget` and `equity_widget` are split into geometry, render, and
    overlay modules with shared paint primitives.
  - `crates/alpaca/rest` is split into trading, market-data, portfolio, and
    tests modules.
  - `crates/domain/portfolio` is split into range, history, and tests modules.
  - `apps/alpaca/commands` is split into read, watch, and verify modules.
- Added `docs/architecture.md` with the module map and ownership rules.
- Added `scripts/check.sh` and `scripts/check-file-size.sh` to run the full
  local quality gate.
- CI now checks headless Clippy, all-target tests, rustdoc warnings, and file
  sizes.
- Production modules target at most 800 lines. One temporary allowlist entry
  remains for the engine session orchestrator.

## 0.16.0 — 2026-11-30

### Added

- Manual chart price scaling. The **Auto** button disables automatic Y scaling;
  drag the right-hand price axis to stretch or compress the Y range. The Auto
  preference is persisted, while the manual range stays session-only.
- Separate configurable polling delays for chart bars, account/positions data,
  and watchlist quote fallback.
- The header connection indicator now names the transport:
  `● live · WebSocket` or `● polling · <interval>s`. Its tooltip shows the
  selected market and account refresh cadence.
- Held-position symbols join the WebSocket trade subscription. Position rows
  update current price and P&L from live trades between authoritative REST
  refreshes.

### Changed

- Account, positions, orders, and clock refresh independently from chart bars
  and run in parallel. Default cadence is 10 seconds while the market is open.
- Watchlist label updates are coalesced at roughly 6 Hz instead of updating
  every row on every trade.
- Chart bar REST reconciliation and watchlist snapshot fallback are now
  separate settings.
- The selected bar subscription reserves a slot under Alpaca's 30-symbol
  connection cap, so a full watchlist cannot crowd it out.

### Fixed

- Clicking a position row no longer switches the chart and then jumps back when
  the positions table refreshes. Tables activate on single click via
  `row-activated`, and the selected row is preserved across rebuilds.
- REST bar reconciliation no longer overwrites a newer live candle when the
  timestamps are equal; the live close and intrabar high/low are retained.
- The polling label no longer hardcodes 20 seconds or says "offline" while
  REST polling is still active.

## 0.15.1 — 2026-11-29

### Fixed

- Crypto bars no longer fail with `could not decode response: invalid type:
  floating point`. Alpaca reports crypto volume as a fractional number; volume
  and trade-count parsing now accepts both fractional and whole values for
  REST bars and live stream bars.

## 0.15.0 — 2026-11-29

### Added

- Crypto support for Alpaca pairs such as `BTC/USD`. Equity and crypto assets
  are cached together for search and ticker validation; bars, snapshots, and
  market streams route to the matching Alpaca endpoint.
- Legacy `BTC-USD` watchlist entries migrate to the slash form on load.
- A dedicated `Ticker not found` chart placeholder and status message when a
  symbol is not tradable. Invalid symbols are remembered briefly so repeated
  selections do not hit the API.
- A shared quote store keeps every watchlist row current, including lists that
  are not currently selected.
- Batched Alpaca snapshot requests provide initial watchlist prices and
  coalesced refreshes, with batched bars and per-symbol fallbacks.
- Separate stock and crypto market streams, each with its own subscription cap.
- `alpa watch` splits stock and crypto symbols across the correct stream.

### Changed

- The right rail no longer has a separate Watchlists toggle. Color-coded list
  entries open the pane, and clicking the selected entry closes it.
- The active asset cache and historical bar cache now include crypto data.
  Bar cache keys include the market, and both cache versions were bumped.
- Watchlist quotes use per-market freshness: 5 seconds while that market is
  open and 30 seconds while closed.
- Selecting a list requests a quote refresh immediately, so rows are populated
  before switching back to them.

### Fixed

- Watchlist rows no longer wait for a list switch to show a price.
- Unknown tickers no longer appear as a disconnected stream.

## 0.14.2 — 2026-11-29

### Fixed

- Side-pane resizing uses native Paned dividers. Pane widths now follow the
  pointer exactly instead of drifting from the handle coordinate space.
- Panes use exact allocated widths rather than natural widget widths. The
  positions/orders tables fill the pane when wide and scroll horizontally when
  narrow, removing the fixed gap and border margin.
- Pane minimum widths come from the pane content, and there is no fixed maximum.
- Opening and closing a pane is one continuous width tween. The revealer
  two-step animation is gone.
- The chart uses all remaining width when panes are collapsed.

### Changed

- Watchlist pane header shows `Watchlists - <name>` for the selected list.
- Color-coded watchlist entries in the right rail select a list. Right-click an
  entry to rename or delete it.
- Removed the per-watchlist header row (name, **+**, options menu).
- The watchlist header **+** appends the current chart symbol to the selected
  list. The always-visible rail **+** creates a new watchlist.

## 0.14.1 — 2026-11-29

### Fixed

- Collapsed side panes now leave the layout after the slide animation, so the
  chart uses all remaining width instead of keeping a fixed reserved gap.
- Pane dragging now follows the pointer one-to-one and uses the stored pane
  width rather than a stale widget width.
- Pane minimum widths are measured from their content instead of hardcoded
  values. The table can scroll horizontally and watchlist labels ellipsize.
- Removed the hardcoded pane maximum widths. A pane can grow until the chart
  reaches its minimum width.
- The chart expands to fill the window when both panes are collapsed and when
  only one pane is open.

## 0.14.0 — 2026-11-29

### Added

- Collapsible positions/orders and watchlist panes with fixed vertical rails
  on the left and right window sides. Both panes start collapsed.
- Vertical rail selectors for Positions, Orders, and Watchlists. The left rail
  switches tabs without a horizontal tab header.
- Draggable pane dividers with minimum widths and chart-first shrinking.
- A slim left-panel header with the active table name, row count, and the
  **Full** reference button.
- Shared borderless chrome for every secondary window, including Settings,
  About, price alerts, sign-in, custom range, the full positions/orders window,
  and watchlist prompts.

### Changed

- The chart viewport now absorbs window resizing before side panes are
  affected. Side panes keep their width and the window minimum grows instead
  of clipping them.
- The chart toolbar uses shorter timeframe labels and compact controls so the
  chart can shrink cleanly.
- Sign-in uses the shared custom titlebar instead of a native header.
- `ALPA_NATIVE_DECORATIONS=1` now applies to dialogs and secondary windows as
  well as the main window.
- Pane widths and open/collapsed state are session-only; every launch starts
  with both panes collapsed.

## 0.13.0 — 2026-11-29

### Added

- Multiple named watchlists in a right-hand panel of sections, each with its
  own **+** button, rename/delete menu, drag reordering, and empty state.
- A new-list action and name validation, with the last remaining list
  replaced by a fresh **Main** list when deleted.
- A full positions and orders window with every column, opened from the compact
  left-panel table.

### Changed

- Moved the watchlist panel to the right and the positions/orders panel to the
  left, with compact columns in the sidebar.
- Symbol search now loads a chart without adding the symbol to a watchlist;
  adding is explicit through a list's **+** button.
- Watchlist quotes subscribe to the union of all lists, still capped at 30
  streaming symbols with REST fallback.
- `ui.toml` stores `[[watchlists]]` entries. Legacy `watchlist = [...]`
  files migrate to a single **Main** list.
- Autocomplete is now a custom result popup whose width follows the widest row
  in the visible result set instead of the longest asset name in the catalog.

## 0.12.0 — 2026-11-29

### Added

- Toggleable position entry and open stop/limit order levels on the price
  chart.
- About panel next to Settings with version, credits, license, and Elbstream
  logo attribution.
- Dropdown and popover restyling for a less native appearance.
- Account icon for sign-in and a properly sized close control on the sign-in
  window.

### Fixed

- Search suggestions hide when the field loses focus; Esc clears the field and
  returns focus to the watchlist.
- Added bottom spacing below the chart utility row.
- Moved Elbstream attribution out of the watchlist sidebar and into About.

## 0.11.0 — 2026-11-29

### Added

- Autocomplete backed by Alpaca's official active US-equity asset list, with
  full company names and a 24-hour local cache.
- Ticker logos from Elbstream in the watchlist, positions, and orders, with a
  disk cache and visible attribution.
- Live watchlist quotes over the market stream for up to 30 symbols.
- Text-size scaling in Settings, applied immediately.
- Restyled positions and orders tables with striped rows, headers, hover
  states, and ticker logos.

### Fixed

- Drawing drag no longer accumulates pointer deltas. Body drags move the whole
  shape; endpoints and rectangle corners resize only the grabbed handle.
- Watchlist quotes populate without selecting a ticker and survive session
  reconnects.
- Search autocomplete no longer steals focus while typing.

## 0.10.0 — 2026-11-29

### Added

- Ticker autocomplete in the symbol search, with watchlist symbols first and
  a built-in catalog of common stocks, ETFs, and crypto pairs.
- Per-drawing color, width, and dashed-line styles, applied from the Draw menu.
- **Test alert** button in the price-alert dialog.
- Refresh spinner animation on the refresh button and `Ctrl+R` / `F5`.
- `D` opens the Draw menu; `Esc` returns an active drawing tool to Select.
- Unified button and dropdown styling, improved login action spacing, and
  automatic contrast for chart price tags on bright backgrounds.

## 0.9.0 — 2026-11-29

### Added

- Local one-shot price alerts for watchlist symbols, with above/below
  conditions.
- Alert dialog with active and triggered lists, desktop notifications,
  status-bar feedback, and history clearing.
- Alerts and the last 50 triggers persist in `alerts.toml`.
- `A` opens the alert dialog.

## 0.8.0 — 2026-11-29

### Added

- Persistent price-chart drawings: horizontal lines, trendlines, rectangles,
  and Fibonacci retracements.
- Select, move, delete, clear-all, undo, and redo for drawings.
- Keyboard tools: `V` select, `H` horizontal, `T` trendline, `R` rectangle,
  `B` Fibonacci. Shift-click snaps to the nearest OHLC value.
- Drawings are stored per symbol and timeframe in `drawings.toml`.

## 0.7.0 — 2026-11-29

### Added

- Shift-click measure tool for the price and equity charts. It shows the
  dollar and percentage difference, start and end values, bar count, and
  elapsed time, with a live preview before the second click.
- `F` fits all loaded price bars and returns the view to the latest bars.

### Fixed

- Scroll zoom no longer accumulates a window larger than the loaded series,
  so zooming back in responds immediately at the maximum zoom-out level.

## 0.6.0 — 2026-11-29

### Added

- SPY benchmark overlay for the equity chart, normalized to the first
  displayed account value with SPY and relative returns in the performance
  panel.
- Percent-return labels for the equity axis, baseline, last point, and
  crosshair.
- Equity display options for Stats, SPY benchmark, and percent return now
  persist in `ui.toml`.

## 0.5.0 — 2026-11-28

### Added

- Equity performance panel with period return, max drawdown, best and worst
  day, daily volatility, win rate, and monthly returns. The panel follows the
  selected raw or cashflow-adjusted curve.

## 0.4.0 — 2026-11-28

### Added

- Custom equity ranges with a start/end calendar and automatic resolution.
- Cashflow-adjusted equity performance that excludes external transfers
  (`JNLC`, `CSD`, `CSW`) while keeping dividends and fees.
- Optional extended-hours reporting for intraday equity ranges.
- An equity options menu for custom dates, cashflow adjustment, and extended
  hours; the choices persist in `ui.toml`.

## 0.3.0 — 2026-11-28

### Added

- Account equity view with 1D, 1W, 1M, 3M, 1Y, and ALL ranges, a hover
  crosshair, range P&L, and a dashed baseline. Toggle it with `Ctrl+E`; the
  view and range persist in `ui.toml`.
- Account-scoped equity-history disk cache with `0600` files, instant startup,
  and `alpa cache equity path|stats|clear`.
- Equity history check in `alpa verify`.

### Changed

- The settings dialog shows and can clear both the bar cache and the account
  equity cache.

## 0.2.4 — 2026-11-28

### Added

- Keyboard shortcuts for symbol search, timeframes, refresh, and settings.
- A settings dialog for the market-data feed, refresh cadence, cache size and
  clearing, and a shortcut reference. Feed and cadence persist in `ui.toml`.


## 0.2.3 — 2026-11-28

### Added

- Remove watchlist symbols with Delete or the right-click menu, and drag rows
  to reorder them. The new order is persisted immediately.


## 0.2.2 — 2026-11-28

### Added

- Persist the watchlist order, selected symbol, and timeframe in
  `~/.config/alpa/ui.toml`, and start the engine on the saved symbol/timeframe.


## 0.2.1 — 2026-11-28

### Changed

- Reuse cached chart series when switching back to a symbol/timeframe, with timeframe-aware freshness.
- Reconcile with the latest bars instead of refetching full history every cycle; full history refreshes every five minutes.
- Slow polling when the market is closed and pause periodic polling while the window is inactive.
- Batch watchlist quotes into one multi-symbol request instead of one request per symbol.
- Cache historical bars on disk with atomic writes, TTLs, and a 50 MB / 256-file
  limit; load cached charts immediately at startup. Add
  `alpa cache path|stats|clear|prune`.

## 0.2.0 — 2026-11-28

### Changed

- Borderless desktop window with a custom title bar, window controls, drag-to-move, and edge resizing. Set `ALPA_NATIVE_DECORATIONS=1` for the native title bar.
- Trading-terminal theme: dark layered panels, custom typography, denser tables, and a restyled chart.
- Watchlist rows now show last price and daily change, refreshed periodically.
- Positions and orders use compact tab controls instead of the native notebook.

## 0.1.1 — 2026-11-27

### Fixed

- Historical bar requests now include an explicit recent `start`/`end` window.
  Alpaca defaults `start` to the beginning of the current day, which made daily
  charts, `alpa bars`, and `alpa verify` return only one bar.
- Bars are now fetched newest-first with `sort=desc` and reversed into
  chronological order. With `sort=asc` and a limit, Alpaca returned the oldest
  bars in the lookback window, leaving the chart months behind.
- `alpa verify` now requires more than one daily bar, reports the count
  correctly, and fails if the newest daily bar is more than a week old.
- `alpa bars` accepts `--start` and `--end` (RFC3339 or YYYY-MM-DD).
- The mock server now honors `start`, `end`, `limit`, and `sort`, and returns a
  single bar when no range is supplied, matching Alpaca's default.

## 0.1.0 — 2026-11-27

First public release. AlpaCanvas is a native, read-only Alpaca dashboard for
Linux.

### Added

- GTK4 candlestick chart with volume, crosshair, zoom, and pan
- Watchlist, symbol search, positions, and open-order tables
- Account equity, day P&L, buying power, and market clock
- Live trades and one-minute bars over WebSocket, aggregated into 5m, 15m,
  1h, and 1D candles
- REST reconciliation every 20 seconds
- API-key sign-in and paper OAuth sign-in from the desktop or CLI
- `alpa verify` end-to-end access check
- OS keyring storage with a 0600 file fallback
- Local installer and optional Flatpak manifest
- Single `alpa` command: bare invocation opens the dashboard on a desktop and
  prints help on a headless machine

### Security

- Read-only by construction; no order-submission code exists
- Profile names are validated to prevent path traversal
- OAuth uses a loopback callback, random state, and a two-minute timeout
- Tokens and API secrets are never logged

### Notes

- OAuth is paper-only and REST-only because Alpaca does not accept OAuth on
  market-data WebSockets. API keys are required for live trades.
- Flathub publishing is not planned; GitHub Releases are the supported
  distribution.
