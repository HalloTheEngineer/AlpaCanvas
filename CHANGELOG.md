# Changelog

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
