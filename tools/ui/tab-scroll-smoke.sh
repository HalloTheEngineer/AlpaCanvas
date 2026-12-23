#!/usr/bin/env bash
# Verify wheel cycling and burst cancellation for workspace and overview tabs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local
unset FINNHUB_API_KEY FINNHUB_BASE_URL

cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
}
trap cleanup EXIT

"$here/start.sh" --reset >/dev/null
sleep 1
"$here/action.sh" dev-open-news >/dev/null
"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview" and s["overview"]["loaded"]' 20 >/dev/null

# Workspace tabs wrap in both directions and coalesce a multi-notch burst.
"$here/scroll.sh" 250 145 down 1 >/dev/null
"$here/wait.sh" 's["active_index"] == 0' 10 >/dev/null
"$here/scroll.sh" 250 145 up 1 >/dev/null
"$here/wait.sh" 's["active_index"] == 2' 10 >/dev/null
"$here/scroll.sh" 250 145 down 2 >/dev/null
"$here/wait.sh" 's["active_index"] == 1' 10 >/dev/null

"$here/action.sh" dev-activate-tab 2 >/dev/null
"$here/wait.sh" 's["active_index"] == 2' 10 >/dev/null
"$here/scroll-probe.sh" 250 145 down 2 "$UI_RUN_DIR/workspace-cancel-immediate.json" click >/dev/null
sleep 0.4
"$here/status.sh" "$UI_RUN_DIR/workspace-cancel-later.json" >/dev/null
python3 - "$UI_RUN_DIR" <<'PY'
import json
from pathlib import Path
import sys
run = Path(sys.argv[1])
for name in ("workspace-cancel-immediate.json", "workspace-cancel-later.json"):
    state = json.loads((run / name).read_text())
    assert state["active_index"] == 2, (name, state["active_title"])
PY

# A direct five-notch jump loads only Earnings, not intermediate lazy pages.
"$here/action.sh" dev-overview-tab overview >/dev/null
"$here/wait.sh" 's["overview"]["tab"] == "overview" and s["overview"]["loaded"]' 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-before-burst.json" >/dev/null
"$here/scroll.sh" 325 313 down 5 >/dev/null
"$here/wait.sh" 's["overview"]["tab"] == "earnings"' 10 >/dev/null
sleep 0.6
"$here/status.sh" "$UI_RUN_DIR/overview-after-burst.json" >/dev/null
python3 - "$UI_RUN_DIR" <<'PY'
import json
from pathlib import Path
import sys
run = Path(sys.argv[1])
before = json.loads((run / "overview-before-burst.json").read_text())["overview"]
after = json.loads((run / "overview-after-burst.json").read_text())["overview"]
assert after["tab"] == "earnings", after
assert after["revision"] == before["revision"] + 1, (before, after)
PY

# Earnings wraps forward to Overview; a click cancels a pending wheel jump.
"$here/scroll.sh" 325 313 down 1 >/dev/null
"$here/wait.sh" 's["overview"]["tab"] == "overview"' 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/overview-before-cancel.json" >/dev/null
"$here/scroll-probe.sh" 325 313 down 5 "$UI_RUN_DIR/overview-cancel-immediate.json" click >/dev/null
sleep 0.4
"$here/status.sh" "$UI_RUN_DIR/overview-cancel-later.json" >/dev/null
python3 - "$UI_RUN_DIR" <<'PY'
import json
from pathlib import Path
import sys
run = Path(sys.argv[1])
before = json.loads((run / "overview-before-cancel.json").read_text())["overview"]
for name in ("overview-cancel-immediate.json", "overview-cancel-later.json"):
    state = json.loads((run / name).read_text())["overview"]
    assert state["tab"] == "fundamentals", (name, state)
    assert state["revision"] == before["revision"], (name, before, state)
PY

echo "workspace and overview wheel cycling, burst, wrapping, and cancellation checks passed"
