# Authentication design

This note records what we took from Alpaca's official CLI
(`alpacahq/cli`) and where AlpaCanvas deliberately differs.

## What the official CLI does

**Atomic credential bundles, never mixed** (`internal/config/config.go`):

1. `ALPACA_API_KEY` + `ALPACA_SECRET_KEY` (both required)
2. `profile.access_token` (OAuth)
3. `profile.api_key` + `profile.secret_key`
4. nothing → authentication error

The winning source is recorded in an enum and surfaced by `alpaca doctor`.
Environment keys always shadow a saved profile, and login warns when that
happens.

**Header rule** (`internal/client/client.go`): API keys send
`APCA-API-KEY-ID` / `APCA-API-SECRET-KEY`; OAuth sends
`Authorization: Bearer <token>`. The two schemes are mutually exclusive.

**Safe-polarity live flag:** `Profile.LiveTrade` is a `*bool` (unset = paper),
and `ALPACA_LIVE_TRADE` only accepts case-insensitive `"true"`. `"1"`,
`"yes"`, and typos all fall back to paper.

**Storage:** plaintext YAML under `~/.config/alpaca`, directory `0700`, files
`0600`. No keyring.

**OAuth:** RFC 8252 loopback flow on ports 41920–41924, random `state`,
2-minute timeout, embedded public client ID/secret, no PKCE, no refresh token.
OAuth is paper-only and **cannot open websockets**.

**Validation:** post-login `GET /v2/account`; `401/403` means bad credentials,
with an explicit hint about paper/live mismatches. `--no-validate` skips it.
The desktop dialog always validates before writing anything, and
`alpa verify` additionally checks the clock, positions, orders, bars, and the
market-data WebSocket.

**Transport hardening:** 3 attempts on `429/5xx` with exponential backoff plus
jitter, honoring `Retry-After`; secrets scrubbed from URLs, headers, bodies, and
error strings; `401` maps to exit code 2.

## Where AlpaCanvas diverges

| Area | Official CLI | AlpaCanvas |
|---|---|---|
| Secret storage | Plaintext YAML | OS keyring, with a 0600 file fallback |
| Backend selection | n/a | Recorded per profile so `auto` reopens the same store |
| OAuth | Supported for paper REST | Not implemented; API keys are the primary path |
| Sign-in UX | Interactive CLI | GTK dialog or CLI, same profiles |
| Streaming | Not implemented | Market-data WS with auth, resubscribe, backoff |
| Token refresh | None | None yet (API keys avoid the problem) |
| Errors | Exit code 2 on 401 | Typed errors with hints; exit code 2 on auth |

## Consequences for the product

- **API keys are required for live data.** Alpaca does not accept OAuth tokens
  on market-data websockets, so a "Sign in with Alpaca" button would produce a
  dashboard that can only poll REST.
- **Keyring first, file second.** Headless machines without a Secret Service
  get a warning and a 0600 file rather than a hard failure.
- **Paper is the default in three places:** missing profile flag, missing
  `live` field, and any `ALPACA_LIVE_TRADE` value other than `"true"`.
- **The desktop dialog and `alpa login` share one writer.** Profiles, secret
  backend selection, and the default-profile pointer cannot drift between the
  two shells.
- **No order code exists yet.** Read-only is structural, not a runtime flag.

## Environment variables

| Variable | Purpose |
|---|---|
| `ALPACA_API_KEY` / `ALPACA_SECRET_KEY` | Credentials; both required to win |
| `ALPACA_PROFILE` | Default profile name |
| `ALPACA_LIVE_TRADE` | Only `true` selects live |
| `ALPACA_BASE_URL` / `ALPACA_DATA_URL` | Override REST endpoints (tests, proxies) |
| `ALPACA_STREAM_URL` / `ALPA_STREAM_URL` | Override the market-data WebSocket base |
| `ALPA_CONFIG_DIR` / `ALPACA_CONFIG_DIR` | Config root |
| `ALPA_SECRET_BACKEND` | `auto`, `keyring`, or `file` |
