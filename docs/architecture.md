# Architecture

AlpaCanvas is a headless data core with a GTK4 shell and a CLI.

```
apps/alpaca
  main.rs        CLI entry and subcommand definitions
  commands/      CLI command implementations
  screen_service.rs  local screener workflow shared by the CLI and GTK
  gui/
    app.rs       shared GUI state and widget handles
    build/       window construction, split by region
    updates.rs   engine -> widget update handling
    engine/      background data engine
    chart*       chart rendering and interaction
    indicators_ui.rs  indicator manager and editor
    tables.rs    positions/orders tables
    watchlist.rs watchlist pane and rail
    keybinds.rs  remappable action registry and key dispatch
    settings/    settings dialog and categorized pages
    overview/    per-symbol overview window and lazy tab loaders
    search.rs    symbol search
    paint.rs     shared cairo/text primitives
crates/
  domain/        pure market/account models and calculations
  alpaca/        auth, REST, websockets, caches, network monitor
  chart/         pure chart geometry and formatting
  indicators/    pure technical-indicator math and configuration
  pine/          sandboxed Pine-like script compiler and evaluator
  tradingview/   experimental unofficial guest protocol probe
  finnhub/       keyed fundamentals client, cache, and sector mapping
  llm/           provider-independent LLM types and OpenAI-compatible transport
  agent/         bounded tool execution, cancellation, and partial history
  research/      evidence, scoring, curated web tools, and local run storage
```

## Data flow

1. `main.rs` parses the CLI. The GUI feature builds the GTK window.
2. `gui::build` creates widgets and a shared `AppState`.
3. `gui::engine` runs on its own thread, owns the Alpaca client, and sends
   immutable `Update` messages over an async channel.
4. `gui::updates` applies those messages to `AppState` and the widgets.
5. User actions send `Command` messages back to the engine.
6. `crates/chart` computes geometry only; `crates/indicators` computes
   native indicator series and `crates/pine` evaluates script series;
   `gui/chart_widget` paints both.
7. `crates/alpaca/network` records bounded, sanitized HTTP/WebSocket events;
   `gui/developer` renders them in the developer panel.
8. `gui/research` uses a separate bounded Tokio worker. `crates/agent` executes
   only registered tools, while `crates/research` persists events and reports;
   GTK widgets receive immutable events rather than token deltas or credentials.

## Ownership rules

- `crates/domain` performs no I/O and knows nothing about GTK. Chart sessions
  and forecast calibration share its NYSE calendar.
- `crates/alpaca` owns HTTP, WebSocket, auth, and cache-file concerns.
- `crates/chart` owns scale/layout/hit-testing math.
- `crates/indicators` owns indicator math and config validation, with no I/O
  or GTK.
- `crates/pine` owns the sandboxed script language. It has no I/O, network,
  or GTK access.
- `crates/tradingview` owns the experimental guest protocol probe; it is not
  the default market-data path.
- `crates/llm` owns model transport and credential redaction, with no finance
  or GTK logic. `crates/agent` owns tool allowlisting and execution bounds.
- `crates/research` owns evidence, deterministic scoring, the deterministic
  price model, curated source controls, the Brave Search adapter, retention
  scanning/pruning, and local run persistence. Search results are untrusted;
  source reading stays allowlisted. It never submits orders.
- `crates/finnhub` owns the keyed fundamentals HTTP client, its rate limiter,
  the on-disk snapshot cache, and Finnhub-to-screener sector mapping. It never
  logs or serializes the key.
- `apps/alpaca` owns terminal and GTK presentation, including the shared AI
  provider/model selector and Research controls. The Research tab is a guided
  symbol → run → execution → result flow; its configuration, run history,
  report/evidence/scoring views, price model, and execution timeline are
  separate GTK components that render structured results rather than parsing
  free-form model output.
- `gui/components` owns the shared presentation vocabulary: cards, metrics,
  notices, badges, section headings, form rows, tables, tabs, and responsive
  flows. Screens compose these primitives instead of re-implementing layout,
  and CSS keeps a single `ui-*` rule set with legacy `settings-*` aliases.
- `gui/finance.rs` owns market-specific presentation: signed value colouring,
  asset identity rows, and rating badges. It is the only presentation module
  that knows about money and rating semantics; `components` stays domain-free.
- The engine never touches widgets. GUI credential actions use the shared
  named-secret helpers; credentials never enter prompts, tool payloads, or
  Research history.

## GUI state

`AppState` is a composition of feature stores, not a bag of fields:

| Store | Owns |
|---|---|
| `core` | resolved options, network monitor, market clock |
| `settings` | theme, fonts, scales, keybinds, layout, refresh cadence, data sources, indicators |
| `watchlist` | saved lists, sort, column metrics, snapshot popover |
| `calendar` | watchlist earnings/dividends and the U.S.-wide views |
| `news` | feed, request generation, read store, notifications |
| `account` | assets, positions, orders, equity curve and benchmark |
| `markets` | screener, movers, saved screens |
| `chart_prefs`, `selection`, `series`, `viewport`, `replay`, `drawings` | chart state |
| `equity_view` | Account tab range, display preferences and stream |

`ui.toml` is written from a named `Snapshot`, so the file writer and its
caller share one shape instead of a forty-argument call.

Every desktop file — `ui.toml`, drawings, alerts, heatmaps, workspace, exported
themes — fails through `gui::storage::Error`, which says whether the directory,
the encoding or the write failed, and names the file. The UI converts it to text
only where it shows a message.

A new field belongs on the store that owns the behavior. Tests and helpers
should take that store, not the whole app. The shell runtime (`commands`,
`status`, `loading`) stays flat because those names are shared by several
stores and a receiver-based move would touch all of them.

On the data side, `summary::collect::Services` is built once by the caller.
The SEC filings read sits behind `FilingsSource` and the keyed fundamentals
(profile, ratings, price targets, earnings) behind `FundamentalsSource`, so a
test can answer without a network and the provider clients stay a detail of
the composition root. Market reads use `alpa_client::MarketData`, which the
client crate implements for `AlpacaClient` and which the summary and the local
screener both take as `&dyn MarketData`.

## Developer harness

`gui::dev_actions` is split by feature: `registry.rs` is the table of
features, their `register` functions and their `dev-status` contributors;
`status.rs` assembles the document; one module per feature holds the actions.
Adding a feature touches those two files and the new module, not a central
`match`.

## Build times

Measured here with the dependency graph warm and the crate artifacts removed:

| Edit | Command | Wall time |
|---|---|---|
| none (clean crate) | `cargo check -p alpa` | 14 s |
| none (clean crate) | `cargo build -p alpa` | 27 s |
| one leaf module | `cargo build -p alpa` | 3 s |
| `gui/app.rs` | `cargo check -p alpa` | 2 s |
| `gui/app.rs` | `cargo build -p alpa` | 17 s |

An `alpa-gui` library was considered and rejected on this evidence. The GUI
crate has no second consumer — the headless command is the same binary with the
`gui` feature off — so a lib/bin split would add a boundary without reducing
codegen. What actually costs time is touching a central file: `app.rs` drags
17 s of rebuild behind it, a leaf module 3 s. That is the argument for keeping
`AppState` a composition of stores and for the CLI and provider code living
outside the GUI modules, which is where the refactor series landed.

## Module size

Production modules target **at most 800 lines**. `scripts/check-file-size.sh`
enforces the limit and keeps a temporary allowlist while the restructure is in
progress.

## Verification

Run `scripts/check.sh` before committing. It covers formatting, Clippy for
both feature sets, all-target tests, the headless build, rustdoc warnings,
packaging metadata, and file sizes.
