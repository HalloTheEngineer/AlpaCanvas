# Paper-account verification runbook

This is the one path the test suite cannot cover: a real Alpaca paper account.
Do this before trusting the dashboard with anything.

**Never paste keys into a chat, issue, or commit.** Run the commands locally and
share only their output.

## 1. Create a paper account and keys

1. Sign in at <https://app.alpaca.markets/> and switch to **Paper**.
2. Open **Home → API Keys** (or **Paper → API Keys**).
3. Generate a key pair. Copy the secret immediately; Alpaca shows it once.
4. Treat the pair as paper-only. Do not reuse live keys here.

## 2. Store the keys

Desktop (recommended, no terminal needed):

```bash
alpa-canvas gui --sign-in
```

Choose **API keys** for full live streaming, or **Browser OAuth** for a
paper-only REST profile. OAuth does not tick: Alpaca does not accept OAuth on
market-data WebSockets. See [`oauth.md`](oauth.md).

Or CLI:

```bash
alpa login --name paper          # API keys, full features
alpa login --oauth --name paper  # browser OAuth, paper REST only
```

The dialog and the CLI both validate with `GET /v2/account` before saving. If
validation fails, nothing is written. Secrets go to the OS keyring; on a
headless box the tool falls back to a `0600` file and warns.

## 3. Verify every read path

```bash
alpa verify
```

Expected shape:

```text
Alpaca read-only verification · paper · profile "paper"
  profile "paper" (API keys)

  [ok]   account    ****1234  ACTIVE  USD
  [ok]   clock      open · next close 2026-11-27 21:00 UTC
  [ok]   positions  0 open
  [ok]   orders     0 open
  [ok]   bars       SPY 1Day · 5 bars · last 2026-11-26 close 601.23
  [ok]   stream     authenticated · subscribed trades+bars (iex)

6 passed in 0.8s
```

Empty positions or orders still count as success. The stream check only needs
authentication and a subscription confirmation; it does **not** need trades, so
it works while the market is closed. For an OAuth profile the stream check is
reported as `[skip]` and the summary is `5 passed, 1 skipped`; add
`--require-stream` if live capability must be guaranteed.

Use `--json` for machine-readable output and `--symbol` / `--feed` to probe
another symbol or feed:

```bash
alpa verify --symbol AAPL --feed iex --json
```

## 4. Open the dashboard

```bash
alpa-canvas gui
```

Confirm:

- Header shows **PAPER** and `profile "paper" (API keys)`.
- Equity, day P&L, buying power, and market clock populate.
- The chart draws candles for SPY (or your symbol) and the volume panel fills.
- The connection indicator reaches **● live** during market hours.
- Positions and open orders match the Alpaca web dashboard.
- Crosshair, zoom, and pan work; switching timeframes reloads the chart.

If you deliberately want a smoke test outside market hours, the chart still
loads historical bars and `alpa verify` still passes the stream check.

## Interpreting failures

| Symptom | Likely cause |
|---|---|
| `HTTP 401` on account | Wrong key/secret, or a paper key against the live URL |
| `HTTP 403` on account | Key lacks the required scope; regenerate it |
| `HTTP 403` on bars | Feed not permitted; keep `--feed iex` on the free plan |
| `stream: no subscription confirmation` | WebSocket blocked by a proxy/firewall, or credentials are OAuth (not supported for streams) |
| `stream: auth failed` | Key pair is valid for REST but rejected by the data stream; regenerate the pair |
| GUI stuck on **connecting** | Check the firewall; run `alpa verify` to isolate REST from WebSocket |
| Live badge but paper data | `ALPACA_LIVE_TRADE=true` is set and overrides the profile |

## Cleanup

```bash
alpa logout paper          # removes the profile and its secrets
```

If you tested with environment variables, unset `ALPACA_API_KEY`,
`ALPACA_SECRET_KEY`, and `ALPACA_LIVE_TRADE` afterwards.

## What success proves

A clean run proves API-key authentication, REST account/positions/orders/clock
reads, historical bars, WebSocket authentication and subscription, and the
GUI's reconnection path. It does not prove order entry, because no order code
exists in this workspace.
