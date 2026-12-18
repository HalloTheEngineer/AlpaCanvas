# Architecture

AlpaCanvas is a headless data core with a GTK4 shell and a CLI.

```
apps/alpaca
  main.rs        CLI entry and subcommand definitions
  commands/      CLI command implementations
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

## Ownership rules

- `crates/domain` performs no I/O and knows nothing about GTK.
- `crates/alpaca` owns HTTP, WebSocket, auth, and cache-file concerns.
- `crates/chart` owns scale/layout/hit-testing math.
- `crates/indicators` owns indicator math and config validation, with no I/O
  or GTK.
- `crates/pine` owns the sandboxed script language. It has no I/O, network,
  or GTK access.
- `crates/tradingview` owns the experimental guest protocol probe; it is not
  the default market-data path.
- `crates/finnhub` owns the keyed fundamentals HTTP client, its rate limiter,
  the on-disk snapshot cache, and Finnhub-to-screener sector mapping. It never
  logs or serializes the key.
- `apps/alpaca` owns terminal and GTK presentation.
- The engine never touches widgets; the GUI never touches credentials.

## Module size

Production modules target **at most 800 lines**. `scripts/check-file-size.sh`
enforces the limit and keeps a temporary allowlist while the restructure is in
progress.

## Verification

Run `scripts/check.sh` before committing. It covers formatting, Clippy for
both feature sets, all-target tests, the headless build, rustdoc warnings,
packaging metadata, and file sizes.
