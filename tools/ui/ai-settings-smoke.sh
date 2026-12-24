#!/usr/bin/env bash
# Loopback-only Settings → AI and Research selector checks.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export UI_RUN_DIR="${UI_RUN_DIR:-${TMPDIR:-/tmp}/opencode/alpacanvas-ai-ui}"
export UI_DISPLAY="${UI_DISPLAY:-:100}"
export UI_FEED_PORT="${UI_FEED_PORT:-8901}"
source "$here/env.sh"
export ALPA_RESEARCH_DIR="$UI_RUN_DIR/research"
# Keep the test independent of any developer's real provider configuration.
unset ALPA_LLM_BASE_URL ALPA_LLM_MODEL ALPA_LLM_API_KEY ALPA_LLM_PROVIDER
unset OPENAI_BASE_URL OPENAI_MODEL OPENAI_API_KEY FINNHUB_API_KEY
mkdir -p "$UI_RUN_DIR"

model_pid=""
cleanup() {
  if [ -n "$model_pid" ]; then
    kill "$model_pid" >/dev/null 2>&1 || true
  fi
  "$here/stop.sh" >/dev/null 2>&1 || true
}
trap cleanup EXIT

rm -f "$UI_RUN_DIR/model-port" "$UI_RUN_DIR/model-auth.log"
python3 - "$UI_RUN_DIR" <<'PY' >"$UI_RUN_DIR/model-server.log" 2>&1 &
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

root = Path(sys.argv[1])
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/v1/models":
            self.send_error(404)
            return
        with (root / "model-auth.log").open("a") as stream:
            stream.write(self.headers.get("Authorization", "none") + "\n")
        time.sleep(0.8)
        body = json.dumps({"data": [
            {"id": "local-alpha", "owned_by": "fixture"},
            {"id": "local-beta", "owned_by": "fixture"},
        ]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass

server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
(root / "model-port").write_text(str(server.server_port))
server.serve_forever()
PY
model_pid=$!
for _ in $(seq 1 50); do
  [ -s "$UI_RUN_DIR/model-port" ] && break
  sleep 0.1
done
port="$(cat "$UI_RUN_DIR/model-port")"

"$here/start.sh" --reset >/dev/null
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page ai
"$here/wait.sh" 's["settings"]["ai"]["present"] == True' 15 >/dev/null
"$here/action.sh" dev-ai-provider custom
"$here/action.sh" dev-ai-base-url "http://127.0.0.1:$port/v1"
"$here/action.sh" dev-ai-refresh
"$here/wait.sh" 's["settings"]["ai"]["selector"]["models"] == 2 and not s["settings"]["ai"]["selector"]["refreshing"]' 15 >/dev/null
"$here/wait.sh" 's["settings"]["ai"]["selector"]["model"] == "local-alpha"' 5 >/dev/null

# Switching between catalog and custom models must not clear the selection.
"$here/action.sh" dev-ai-model local-beta
"$here/wait.sh" 's["settings"]["ai"]["selector"]["model"] == "local-beta"' 5 >/dev/null
"$here/action.sh" dev-ai-model custom-model
"$here/wait.sh" 's["settings"]["ai"]["selector"]["model"] == "custom-model"' 5 >/dev/null
"$here/action.sh" dev-ai-model local-alpha

# Close immediately, before the 350 ms save debounce, to verify the close flush.
# Reopening reloads the non-secret shared config.
"$here/action.sh" dev-close-settings
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page ai
"$here/wait.sh" 's["settings"]["ai"]["selector"]["provider"] == "custom" and s["settings"]["ai"]["selector"]["model"] == "local-alpha" and s["settings"]["ai"]["selector"]["models"] == 2' 15 >/dev/null
python3 - "$UI_CONFIG/alpa/config.toml" "$UI_RUN_DIR/model-auth.log" <<'PY'
from pathlib import Path
import sys
config = Path(sys.argv[1]).read_text()
assert '[ai]' in config
assert 'provider = "custom"' in config
assert 'model = "local-alpha"' in config
assert 'local-beta' in config
assert 'api_key' not in config and 'test-secret' not in config
auth = Path(sys.argv[2]).read_text().splitlines()
assert auth and all(value == 'none' for value in auth)
print('AI persistence and unauthenticated loopback discovery ok')
PY

# A newly opened Research panel uses the same saved selection and duration.
"$here/action.sh" dev-close-settings
"$here/action.sh" dev-open-research
"$here/wait.sh" 's["research"]["open"] and s["research"]["ai"]["provider"] == "custom" and s["research"]["ai"]["model"] == "local-alpha"' 15 >/dev/null
"$here/action.sh" dev-research-config max-minutes=9
"$here/wait.sh" 's["research"]["max_minutes"] == 9' 5 >/dev/null

# A late response from an old endpoint cannot leave Refresh stuck or replace
# the newly selected provider's catalog.
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page ai
"$here/wait.sh" 's["settings"]["ai"]["present"]' 10 >/dev/null
"$here/action.sh" dev-ai-refresh
"$here/action.sh" dev-ai-provider openrouter
sleep 1.2
"$here/status.sh" >/dev/null
python3 - "$UI_RUN_DIR/status.json" <<'PY'
import json
import sys
selector = json.load(open(sys.argv[1]))['settings']['ai']['selector']
assert selector['provider'] == 'openrouter'
assert selector['models'] == 0 and selector['model'] == ''
assert not selector['refreshing']
print('stale model refresh invalidation ok')
PY
"$here/shot.sh" "$UI_RUN_DIR/ai-settings.png" 1400x950+0+0 >/dev/null

# Start with no saved AI config. An untouched Research panel must resolve the
# environment in its worker; it should reach the Finnhub check, not report a
# missing AI model. No request is made because Finnhub is intentionally unset.
"$here/stop.sh" >/dev/null 2>&1 || true
export ALPA_LLM_BASE_URL="http://127.0.0.1:$port/v1"
export ALPA_LLM_MODEL="environment-model"
"$here/start.sh" --reset >/dev/null
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page ai
"$here/wait.sh" "s['settings']['ai']['selector']['base_url'] == 'http://127.0.0.1:$port/v1' and s['settings']['ai']['selector']['model'] == 'environment-model' and s['settings']['ai']['selector']['provider'] == 'custom' and not s['settings']['ai']['selector']['dirty']" 15 >/dev/null
"$here/action.sh" dev-close-settings
"$here/action.sh" dev-open-research
"$here/wait.sh" "s['research']['open'] and s['research']['ai']['model'] == 'environment-model' and not s['research']['ai']['dirty']" 15 >/dev/null
"$here/action.sh" dev-research-config mode=cloud
"$here/action.sh" dev-research-start AAPL
"$here/wait.sh" 'not s["research"]["busy"] and any("Finnhub API key" in notice for notice in s["research"]["notices"])' 15 >/dev/null

# Model discovery also uses the environment endpoint when the selector is
# clean, rather than falling back to the default OpenAI URL.
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page ai
"$here/action.sh" dev-ai-refresh
"$here/wait.sh" "s['settings']['ai']['selector']['models'] == 2 and s['settings']['ai']['selector']['base_url'] == 'http://127.0.0.1:$port/v1' and s['settings']['ai']['selector']['model'] == 'environment-model' and not s['settings']['ai']['selector']['refreshing']" 15 >/dev/null

echo "AI Settings UI smoke test passed."
