#!/usr/bin/env bash
# Verify Overview picker and peer-link middle-click navigation offline.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export UI_NEWS_SOURCES=local
export FINNHUB_API_KEY=fixture-key
export FINNHUB_BASE_URL=http://127.0.0.1:8770/api/v1
mkdir -p "$UI_RUN_DIR"

python3 "$here/overview-fixture.py" 8770 >"$UI_RUN_DIR/overview-middle-fixture.log" 2>&1 &
fixture_pid=$!
cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
  kill "$fixture_pid" >/dev/null 2>&1 || true
  wait "$fixture_pid" 2>/dev/null || true
}
trap cleanup EXIT

ready=0
for _ in $(seq 1 50); do
  if curl -fsS http://127.0.0.1:8770/health >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.1
done
if [[ "$ready" != 1 ]]; then
  echo "Overview fixture did not start" >&2
  cat "$UI_RUN_DIR/overview-middle-fixture.log" >&2
  exit 1
fi

"$here/start.sh" --reset >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
"$here/action.sh" dev-open-overview SPY >/dev/null
"$here/wait.sh" 's["active_title"] == "SPY overview" and s["overview"]["loaded"]' 30 >/dev/null
"$here/click.sh" 125 224
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/overview-middle-picker.png" 1200x760+0+0 >/dev/null
"$here/click.sh" 100 425 2
"$here/wait.sh" 'len(s["tabs"]) == 3 and s["active_title"] == "AAPL overview"' 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-middle-picker.json" >/dev/null
python3 - "$UI_RUN_DIR/overview-middle-picker.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert len(state["tabs"]) == 3, state["tabs"]
assert state["tabs"][1] == "SPY overview" and state["tabs"][2] == "AAPL overview", state["tabs"]
assert state["active_index"] == 2 and state["overview"]["symbol"] == "AAPL", state
PY
echo "Overview picker middle-click opened a separate AAPL Overview"

"$here/action.sh" dev-overview-tab company >/dev/null
"$here/wait.sh" 's["overview"]["tab"] == "company" and s["overview"]["loaded"] and s["overview"]["revision"] >= 2' 30 >/dev/null
"$here/scroll.sh" 600 500 down 6
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/overview-middle-peers.png" 1200x760+0+0 >/dev/null
"$here/click.sh" 80 500 2
"$here/wait.sh" 'len(s["tabs"]) == 4 and s["active_title"] == "MSFT overview"' 15 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-middle-peer.json" >/dev/null
python3 - "$UI_RUN_DIR/overview-middle-peer.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["tabs"] == ["SPY · 1D", "SPY overview", "AAPL overview", "MSFT overview"], state["tabs"]
assert state["active_index"] == 3 and state["overview"]["symbol"] == "MSFT", state
PY
echo "Overview peer-link middle-click opened a separate MSFT Overview"

# Existing per-symbol Overviews are focused, not duplicated.
sleep 0.3
"$here/click.sh" 125 224
sleep 0.3
"$here/click.sh" 100 425 2
"$here/wait.sh" 'len(s["tabs"]) == 4 and s["active_title"] == "AAPL overview" and s["active_id"] == s["tab_ids"][2]' 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-middle-existing.json" >/dev/null
python3 - "$UI_RUN_DIR/overview-middle-existing.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert len(state["tabs"]) == 4, state["tabs"]
assert state["tabs"].count("AAPL overview") == 1, state["tabs"]
assert state["active_index"] == 2 and state["active_id"] == state["tab_ids"][2], state
PY
echo "Existing Overview middle-click focused without duplication"

# Primary picker and peer clicks still rebind the current Overview rather than
# opening another tab. QQQ and NVDA avoid the existing per-symbol tabs.
"$here/click.sh" 125 224
sleep 0.3
"$here/click.sh" 100 386
"$here/wait.sh" 'len(s["tabs"]) == 4 and s["active_title"] == "QQQ overview" and s["active_id"] == s["tab_ids"][2]' 10 >/dev/null
"$here/action.sh" dev-overview-tab company >/dev/null
"$here/wait.sh" 's["overview"]["tab"] == "company" and s["overview"]["loaded"]' 30 >/dev/null
"$here/scroll.sh" 600 500 down 6 >/dev/null
sleep 0.3
"$here/click.sh" 145 500
"$here/wait.sh" 'len(s["tabs"]) == 4 and s["active_title"] == "NVDA overview" and s["active_id"] == s["tab_ids"][2]' 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-primary-rebind.json" >/dev/null
python3 - "$UI_RUN_DIR/overview-primary-rebind.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["tabs"] == ["SPY · 1D", "SPY overview", "NVDA overview", "MSFT overview"], state["tabs"]
assert state["active_index"] == 2 and state["active_id"] == state["tab_ids"][2], state
PY
echo "Primary Overview picker and peer clicks preserved current-tab rebinding"

echo "Overview middle-click UI smoke test passed."
