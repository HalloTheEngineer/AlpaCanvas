# Developer network panel

Open the developer panel with **Ctrl+Shift+D** or the terminal icon in the title
bar. Set `ALPA_DEVTOOLS=1` to open it automatically at startup.

## What it records

The monitor is always on and keeps a bounded ring of the last **2,000**
HTTP and WebSocket events:

- Alpaca REST requests and responses, plus TradingView symbol-search
  requests, including retries, status, duration, and bytes.
- Alpaca and TradingView guest WebSocket connect/subscribe frames, incoming
  market-data frames, ping/pong, reconnects, and errors.
- Sanitized payload previews capped at **32 KB** per event.
- Aggregate counters across both providers for requests, errors, retries,
  latency, WebSocket traffic, bytes in/out, and dropped events.

Auth headers and auth-frame secrets are never recorded. Sensitive query values
such as `secret`, `token`, `key`, and `password` are redacted.

## Tabs

- **Overview** — request/stream counters, average and p95 latency, bytes, and
  buffer occupancy.
- **Requests** — HTTP rows with filters and an **Errors only** toggle. Select a
  row to inspect the sanitized URL and response preview.
- **WebSocket** — frame direction, type, symbol, size, and filters. Select a
  row to inspect the parsed/raw preview.

## Controls

- **Pause / Resume** stops or restarts recording. Existing events remain.
- **Clear** empties the ring and resets counters.
- **Export JSONL** writes the current sanitized event log to a file you choose.

Nothing is persisted automatically. Recording is in-memory only.

## Performance

The ring drops the oldest event when full and increments the dropped counter.
The panel refreshes four times per second from a snapshot instead of doing GTK
work for every WebSocket frame.

## Limits

- 2,000 retained events.
- 32 KB preview per event.
- The panel displays the newest 300 matching rows per tab.
- Recording is process-local; exports are the only way to retain a log.
