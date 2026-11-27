# OAuth sign-in

AlpaCanvas can sign in through Alpaca's browser OAuth flow, like
`alpaca profile login`. It is a convenient onboarding path, but it is
**paper-only and REST-only**. API keys remain the recommended default because
they are the only credential that can authenticate the market-data WebSocket.

## The limitation

Alpaca's market-data WebSockets do not accept OAuth tokens. This is a licensing
restriction, not a missing feature in AlpaCanvas.

| Capability | OAuth profile | API-key profile |
|---|---|---|
| Account, positions, orders, clock | yes | yes |
| Historical bars | yes (`data` scope) | yes |
| Chart refresh | REST every 20 seconds | REST every 20 seconds |
| Live trades / 1-minute bars | no | yes |
| Live account | no (paper only) | yes |

The dashboard shows `PAPER ⚠ ● REST 20s` for OAuth profiles and a tooltip
explaining how to add API keys. The chart still loads and updates; it just does
not tick.

## Register an OAuth app

AlpaCanvas does not ship OAuth client credentials in the repository. Register
an app once:

1. Sign in to <https://app.alpaca.markets/>.
2. Open **OAuth Apps** in the dashboard menu.
3. Create an app named **AlpaCanvas**.
4. Add these redirect URIs exactly:
   - `http://localhost:41920/callback`
   - `http://localhost:41921/callback`
   - `http://localhost:41922/callback`
   - `http://localhost:41923/callback`
   - `http://localhost:41924/callback`
5. Copy the client ID and client secret.

The secret is a public-client secret: it is embedded in native binaries and is
not a security boundary. User consent, the pre-registered redirect URIs, and
the `state` parameter are. Do not commit a real secret to a public repository
unless you accept that it is public, as Alpaca's own CLI does.

## Configure AlpaCanvas

Runtime (recommended for local builds):

```bash
export ALPA_OAUTH_CLIENT_ID=your-client-id
export ALPA_OAUTH_CLIENT_SECRET=your-client-secret
```

Build time (so a desktop launcher and Flatpak pick it up without shell env):

```bash
ALPA_OAUTH_CLIENT_ID=... ALPA_OAUTH_CLIENT_SECRET=... cargo build --release
```

Optional overrides:

| Variable | Purpose |
|---|---|
| `ALPA_OAUTH_AUTHORIZE_URL` | Authorize endpoint (staging/mock) |
| `ALPA_OAUTH_TOKEN_URL` | Token endpoint (staging/mock) |
| `ALPA_OAUTH_SCOPE` | Space-delimited scopes (default `data`) |
| `ALPA_OAUTH_PORT` | Force one callback port; `0` picks an ephemeral port |

The default scope is only `data`. Alpaca grants read-only endpoint access by
default, so AlpaCanvas does not request `trading` or `account:write`.

## Use it

CLI:

```bash
alpa login --oauth --name paper
alpa verify
alpa gui
```

GUI:

```bash
alpa-canvas gui --sign-in
```

Choose **Browser OAuth**, then **Continue in browser**. If no browser opens,
the dialog shows the authorization URL; copy it manually. The flow waits two
minutes for the callback.

Live OAuth is deliberately rejected:

```text
error: OAuth login is paper-only; use API keys for live trading
```

## What gets stored

- The access token goes to the OS keyring, or a `0600` file when no keyring is
  reachable.
- The profile records `kind = "oauth"`, the granted scopes, and the secret
  backend.
- Adding API keys to the same profile replaces the OAuth token. OAuth login
  also replaces existing API keys for that profile. Use two profile names if
  you want to keep both.
- There is no refresh token in Alpaca's code-flow response. If the token
  expires or is revoked, `alpa verify` and the GUI will report an auth error;
  run `alpa login --oauth` again.

## Verify

```bash
alpa verify
```

```text
[ok]   account    ****1234  ACTIVE  USD
[ok]   clock      open · next close ...
[ok]   positions  1 open
[ok]   orders     2 open
[ok]   bars       SPY 1Day · 5 bars · ...
[skip] stream     OAuth profile: add API keys for live trades

5 passed, 1 skipped
```

Use `--require-stream` to treat the skipped stream check as a failure, for
example in CI that must guarantee live-data capability.

## Headless and SSH

The callback is a loopback HTTP server on the machine running AlpaCanvas. On a
remote machine, either:

- forward `localhost:41920` (or the chosen port) over SSH and open the URL
  locally, or
- use API keys instead:

```bash
alpa login --name paper
```

`--no-browser` prints the authorization URL without trying to launch anything.

## Flatpak

The sandbox shares the host network, so the browser can reach the loopback
callback. Open the browser through the desktop portal; AlpaCanvas tries
`BROWSER`, `xdg-open`, and `gio open` in that order.

A Flatpak launched from the app grid does not inherit shell variables. Set the
client credentials at build time, or use:

```bash
flatpak override --user --env=ALPA_OAUTH_CLIENT_ID=... \
  --env=ALPA_OAUTH_CLIENT_SECRET=... markets.alphacanvas.AlpaCanvas
```

## Troubleshooting

| Symptom | Fix |
|---|---|
| `redirect_uri` mismatch | Whitelist `http://localhost:PORT/callback` for every port, including 41924 |
| Could not bind a callback port | Close other AlpaCanvas or `alpaca` logins, or set `ALPA_OAUTH_PORT` to a free registered port |
| `state mismatch` | The callback did not come from the flow you started; retry |
| `authorization denied` | Consent was declined, or the app requested an unsupported scope |
| `OAuth token exchange failed (HTTP 400)` | Client ID/secret or redirect URI do not match the registered app |
| `HTTP 401` after login | The token is for a different environment; AlpaCanvas requests `env=paper` |
| GUI says OAuth is not configured | Set the client ID/secret, or rebuild with them |
| Chart is not ticking | Expected: OAuth is REST-only. Add API keys for live trades |

## Testing without Alpaca

The bundled mock implements an authorization redirect and token endpoint:

```bash
python3 tools/mock_alpaca.py &
export ALPA_OAUTH_CLIENT_ID=test-client
export ALPA_OAUTH_CLIENT_SECRET=test-secret
export ALPA_OAUTH_AUTHORIZE_URL=http://127.0.0.1:8765/oauth/authorize
export ALPA_OAUTH_TOKEN_URL=http://127.0.0.1:8765/oauth/token
export ALPA_OAUTH_PORT=0
export BROWSER=/path/to/a/script/that/hits/the/callback
alpa login --oauth --name paper
```

The mock accepts `Authorization: Bearer MOCKOAUTH` for REST and still rejects
OAuth on the WebSocket, matching production behavior.
