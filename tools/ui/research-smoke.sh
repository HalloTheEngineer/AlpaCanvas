#!/usr/bin/env bash
# Offline end-to-end Research flow: symbol, run choice, execution, result.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
if [[ ${1:-} == --quick ]]; then
  # Run without a stream so the cached-alert check sees only old prices.
  export ALPACA_STREAM_URL=ws://127.0.0.1:9
fi
export UI_NEWS_SOURCES=local
# Route non-loopback HTTP requests to a closed port; SEC and FRED failures
# are deterministic while the cloud path still uses the local mocks.
export HTTPS_PROXY=http://127.0.0.1:9 HTTP_PROXY=http://127.0.0.1:9
export NO_PROXY=127.0.0.1,localhost
export ALPA_RESEARCH_DIR="$UI_RUN_DIR/research"
mkdir -p "$UI_RUN_DIR"

# Every research run uses the real cloud path. These loopback servers stand in
# for the configured provider and Finnhub so the suite stays offline.
FINNHUB_MOCK_PORT=8771
LLM_MOCK_PORT=8772
python3 "$here/../../tools/mock_finnhub.py" --port "$FINNHUB_MOCK_PORT" \
  >"$UI_RUN_DIR/mock-finnhub.log" 2>&1 &
FINNHUB_MOCK_PID=$!
python3 "$here/../../tools/mock_llm.py" --port "$LLM_MOCK_PORT" \
  >"$UI_RUN_DIR/mock-llm.log" 2>&1 &
LLM_MOCK_PID=$!
export FINNHUB_API_KEY="mock-finnhub-key"
export FINNHUB_BASE_URL="http://127.0.0.1:$FINNHUB_MOCK_PORT/api/v1"
export ALPA_LLM_BASE_URL="http://127.0.0.1:$LLM_MOCK_PORT/v1"
export ALPA_LLM_MODEL="mock-research"
export ALPA_LLM_API_KEY="mock-llm-key"

cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
  kill "$FINNHUB_MOCK_PID" "$LLM_MOCK_PID" 2>/dev/null || true
}
trap cleanup EXIT

for port in "$FINNHUB_MOCK_PORT" "$LLM_MOCK_PORT"; do
  for _ in $(seq 1 50); do
    if curl -fsS "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
      break
    fi
    sleep 0.1
  done
done

copy_screenshot() {
  if [[ ${UI_CAPTURE_DOCS:-1} == 1 ]]; then
    cp "$UI_RUN_DIR/$1" "$here/../../docs/${2:-$1}"
  fi
}
snapshot() {
  "$here/status.sh" >/dev/null
  cp "$UI_RUN_DIR/status.json" "$1"
}

"$here/start.sh" --reset >/dev/null
if [[ ${1:-} == --quick ]]; then
  workspace="$UI_CONFIG/alpa/workspace.toml"
  "$here/action.sh" dev-open-tab chart:AAPL
  "$here/wait.sh" 's["active_title"].startswith("AAPL") and not s["workspace_save_pending"] and not s["workspace_save_error"]' 15

  # A failed write is visible. Once the path is usable again, closing flushes
  # the latest chart instead of restoring the last successful save.
  mv "$workspace" "$workspace.previous"
  mkdir "$workspace"
  "$here/action.sh" dev-open-tab chart:MSFT
  "$here/wait.sh" 's["active_title"].startswith("MSFT") and s["workspace_save_error"] and s["chart"]["raw_bars"] >= 240' 20
  rmdir "$workspace"
  mv "$workspace.previous" "$workspace"

  python3 - "$UI_CONFIG/alpa/alerts.toml" <<'PYALERT'
from datetime import datetime, timezone
from pathlib import Path
import sys

path = Path(sys.argv[1])
path.write_text(f'''version = 1
next_id = 2
[[active]]
id = 1
symbol = "MSFT"
condition = "above"
price = 1.0
created_at = "{datetime.now(timezone.utc).isoformat()}"
''')
PYALERT
  pid="$(cat "$UI_RUN_DIR/app.pid")"
  "$here/action.sh" dev-close-window
  for _ in $(seq 1 50); do
    state="$(ps -o stat= -p "$pid" || true)"
    [[ -z "$state" || "$state" == Z* ]] && break
    sleep 0.1
  done
  if [[ -n "$state" && "$state" != Z* ]]; then
    echo "App did not close after restoring the workspace path" >&2
    exit 1
  fi
  "$here/start.sh" >/dev/null
  "$here/wait.sh" 's["active_title"].startswith("MSFT") and len(s["tabs"]) == 3 and s["chart"]["raw_bars"] >= 240' 20

  "$here/action.sh" dev-open-research
  "$here/wait.sh" 's["research"]["open"] and s["research"]["step"] == "Symbol"' 15
  "$here/action.sh" dev-research-start AAPL
  "$here/wait.sh" 's["research"]["step"] == "Result" and s["research"]["report_status"] == "Completed" and s["research"]["price_model"]["target_visible"]' 30

  "$here/wait.sh" 's["research"]["decision_brief"]["outlook"].startswith("Outlook · 63 trading days") and s["research"]["decision_brief"]["readiness"] == "Review required"' 5

  sleep 0.5
  "$here/shot.sh" "$UI_RUN_DIR/research-decision.png" 1200x760+0+0 >/dev/null
  python3 - "$UI_CONFIG/alpa/alerts.toml" <<'PYALERT'
from pathlib import Path
import sys
import tomllib

alerts = tomllib.loads(Path(sys.argv[1]).read_text())
assert [row["id"] for row in alerts["active"]] == [1], alerts
assert not alerts.get("history"), alerts
PYALERT
  echo "Workspace save recovery, chart restore, cached alerts, and Research passed"
  exit 0
fi
"$here/action.sh" dev-open-research
"$here/wait.sh" 's["research"]["open"] and s["research"]["step"] == "Symbol"' 15 >/dev/null
sleep 0.6
"$here/shot.sh" "$UI_RUN_DIR/research-symbol.png" 1200x760+0+0 >/dev/null
copy_screenshot research-symbol.png

# A field takes focus on click and releases it on Escape or an outside click.
"$here/click.sh" 300 375
"$here/wait.sh" 's["research"]["focus_widget"] == "GtkText"' 5 >/dev/null
"$here/key.sh" Escape
"$here/wait.sh" 's["research"]["focus_widget"] is None' 5 >/dev/null
"$here/click.sh" 300 375
"$here/wait.sh" 's["research"]["focus_widget"] == "GtkText"' 5 >/dev/null
"$here/click.sh" 300 300
"$here/wait.sh" 's["research"]["focus_widget"] is None' 5 >/dev/null
"$here/action.sh" dev-research-config max-minutes=7
"$here/wait.sh" 's["research"]["max_minutes"] == 7' 5 >/dev/null
"$here/action.sh" dev-research-start AAPL
"$here/wait.sh" 's["research"]["step"] == "Result" and s["research"]["report_status"] == "Completed" and s["research"]["score"] == 35 and s["research"]["runs"] == 1' 30 >/dev/null

snapshot "$UI_RUN_DIR/research-first.json"
python3 - "$UI_RUN_DIR/research-first.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
assert status["step"] == "Result"
model = status["price_model"]
assert model["target_visible"] and not model["unavailable_visible"]
assert model["target"].startswith("$") and model["upside"].startswith("+")
assert model["horizon"] == "63 trading days"
assert "grinold" in model["method"].lower()
assert "z " in model["method"].lower()
print("first run reaches the result with a price model ok")
PY

# Earnings evidence is injected deterministically. Webull is off by default, so
# the smoke never reaches the live guest calendar.
"$here/action.sh" dev-research-earnings
"$here/wait.sh" 's["research"]["decision_brief"]["earnings"].startswith("Earnings") and "2027-02-24" in s["research"]["decision_brief"]["earnings"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/research-earnings.json" >/dev/null
python3 - "$UI_RUN_DIR/research-earnings.json" <<'PY'
import json
import sys

brief = json.load(open(sys.argv[1]))["research"]["decision_brief"]
line = brief["earnings"]
# The guest calendar does not label its EPS basis, so no percentage is shown.
assert "surprise withheld" in line, line
assert "%" not in line, line
rows = brief["earnings_table"].splitlines()
assert len(rows) == 5, rows
assert rows[0].startswith("FY2026 Q4 · next"), rows
assert "withheld" in rows[1], rows
assert rows[2].startswith("FY2026 Q2"), rows
# The cross-source check sits under the quarters and names every figure.
assert rows[3].startswith("FY2026 Q3 · sources agree"), rows
assert "Webull +0.07" in rows[3] and "Finnhub +0.07" in rows[3], rows
assert "SEC 10-Q +0.07" in rows[3] and "GAAP diluted" not in rows[3], rows
assert "surprise" not in rows[3], rows
# A filing reference adds its period and filing date, not a percentage.
assert rows[4] == "period end 2026-09-30 · filed 2026-11-06", rows
print("earnings table rows, withheld surprise, source check, and citation ok")
PY
sleep 0.5
"$here/shot.sh" "$UI_RUN_DIR/research-earnings.png" 1200x760+0+0 >/dev/null
cp "$UI_RUN_DIR/research-earnings.png" "$here/../../docs/research-earnings.png"

# Fair value and the red-team review are injected deterministically so every
# card and the chart band render offline, with no SEC, FRED, or network access.
"$here/action.sh" dev-research-fair-value
"$here/wait.sh" 's["research"]["fair_value"]["headline"].startswith("Base USD")' 5 >/dev/null
"$here/action.sh" dev-research-debate
"$here/wait.sh" 's["research"]["debate"] == "Mixed review"' 5 >/dev/null

# The forecast tab renders the saved fan, optional analyst consensus, and
# a deterministic dev-only history so the screenshot stays offline.
"$here/action.sh" dev-research-tab forecast
"$here/wait.sh" 's["research"]["result_tab"] == "forecast" and s["research"]["forecast"]["available"]' 5 >/dev/null
"$here/action.sh" dev-research-forecast-history
"$here/wait.sh" 's["research"]["forecast"]["history_points"] == 730' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-forecast.json"
python3 - "$UI_RUN_DIR/research-forecast.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
forecast = status["forecast"]
assert forecast["available"]
assert forecast["forecast_points"] == 73
assert forecast["history_points"] == 730
assert forecast["analyst"]
assert not forecast["wide"]
assert forecast["target"] > 0 and forecast["low"] < forecast["high"]
print("forecast tab, fan, history, and analyst overlay ok")
PY
sleep 0.8
"$here/shot.sh" "$UI_RUN_DIR/research-forecast.png" 1200x760+0+0 >/dev/null
copy_screenshot research-forecast.png

# The overview card states the value, models, macro, and rating basis, and the
# forecast chart carries the same band.
"$here/action.sh" dev-research-tab overview
"$here/wait.sh" 's["research"]["result_tab"] == "overview"' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-fair-value.json"
python3 - "$UI_RUN_DIR/research-fair-value.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
fair = status["fair_value"]
assert status["rating_source"] == "Expected return to fair value"
assert fair["headline"].startswith("Base USD")
assert "range USD" in fair["headline"]
assert "WACC" in fair["detail"]
assert "Macro:" in fair["macro"]
assert not fair["unavailable_visible"]
forecast = status["forecast"]
assert forecast["fair_value"] > 0 and forecast["fair_value_low"] < forecast["fair_value_high"]
print("fair value card, expected-return rating, and chart band ok")
PY
"$here/scroll.sh" 600 520 down 4
sleep 0.8
"$here/shot.sh" "$UI_RUN_DIR/research-fair-value.png" 1200x760+0+0 >/dev/null
copy_screenshot research-fair-value.png
"$here/scroll.sh" 600 520 up 8
sleep 0.4
"$here/action.sh" dev-research-tab thesis
"$here/wait.sh" 's["research"]["result_tab"] == "thesis"' 5 >/dev/null
sleep 0.5
"$here/shot.sh" "$UI_RUN_DIR/research-debate.png" 1200x760+0+0 >/dev/null
copy_screenshot research-debate.png
"$here/action.sh" dev-research-tab overview
"$here/wait.sh" 's["research"]["result_tab"] == "overview"' 5 >/dev/null

"$here/action.sh" dev-research-start AAPL
"$here/wait.sh" 's["research"]["report_status"] == "Completed" and s["research"]["score"] == 35 and s["research"]["runs"] == 2 and not s["research"]["busy"]' 30 >/dev/null

# Step 1 shows the newest runs across symbols and counts saved runs per chip.
"$here/action.sh" dev-research-step symbol
"$here/wait.sh" 's["research"]["step"] == "Symbol" and s["research"]["recent_runs"] == 2' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-symbol-recent.json"
python3 - "$UI_RUN_DIR/research-symbol-recent.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
picks = {entry["symbol"]: entry["runs"] for entry in status["picks"]}
assert picks.get("AAPL") == 2, picks
print("quick-pick run counts and recent runs ok")
PY
"$here/action.sh" dev-research-open AAPL
"$here/wait.sh" 's["research"]["step"] == "Result"' 10 >/dev/null

# Reopening never resumes cloud work. The flow either resumes an active run or
# opens the last displayed result; a fresh panel starts at symbol selection.
"$here/action.sh" dev-close-tab
"$here/action.sh" dev-open-research
sleep 0.5
"$here/action.sh" dev-research-open AAPL
"$here/wait.sh" 's["research"]["step"] == "Result" and s["research"]["report_status"] == "Completed" and s["research"]["runs"] == 2' 20 >/dev/null
sleep 0.5
snapshot "$UI_RUN_DIR/research-reloaded.json"
python3 - "$UI_RUN_DIR/research-reloaded.json" "$ALPA_RESEARCH_DIR" <<'PY'
import json
from pathlib import Path
from datetime import datetime
import sys
status = json.load(open(sys.argv[1]))["research"]
assert status["step"] == "Result"
assert status["ai"]["provider"] == "custom"
assert status["rating"] == "Buy" and status["score"] == 35
assert status["runs"] == 2 and status["events"] > 0
assert status["report_model"] == "mock-research"
assert status["factor_count"] == 7 and status["evidence_items"] >= 9
assert status["scoring_version"] == "research-score-v2"
assert status["evidence_explorer"]["loaded"] == status["evidence_items"]
assert status["history"]["timeline_events"] == status["events"]
assert status["synthetic_events"] == 0 and not status["busy"]
history = status["history"]
assert history["auto_scroll"] and history["new_events"] == 0
runs = [path for path in (Path(sys.argv[2]) / "AAPL").iterdir() if path.is_dir()]
assert len(runs) == 2
required = {"context.json", "events.jsonl", "forecast.json", "history.json", "market.json", "report.json", "snapshot.json"}
for run in runs:
    assert required <= {path.name for path in run.iterdir()}
    context = json.loads((run / "context.json").read_text())
    report = json.loads((run / "report.json").read_text())
    created = datetime.fromisoformat(context["created_at"].replace("Z", "+00:00"))
    deadline = datetime.fromisoformat(context["deadline_at"].replace("Z", "+00:00"))
    assert (deadline - created).total_seconds() in (7 * 60, 30 * 60)
    assert report["run_id"] == run.name and report["model_output"]
    assert report["usage"]["total_tokens"] is not None
    assert report["metrics"]["duration_ms"] >= 0
    assert report["price_model"]["status"] == "available"
    assert report["price_model"]["target"] > 0
print("reload, duration, report metadata, price model, and persistence ok")
PY

# Capture the clean result before the interaction checks, letting the tab
# crossfade settle first.
sleep 0.6
"$here/shot.sh" "$UI_RUN_DIR/research-doc.png" 1200x760+0+0 >/dev/null
copy_screenshot research-doc.png research.png

# Result tabs, score gauge, price-scenario bar, disclosures, and the overlay.
"$here/action.sh" dev-research-tab details
"$here/wait.sh" 's["research"]["result_tab"] == "details"' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-details.json"
python3 - "$UI_RUN_DIR/research-details.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
gauge = status["report_gauge"]
assert gauge["marker_visible"] and abs(gauge["fraction"] - (status["score"] + 100) / 200) < 0.001
assert status["report_disclosures"] == {"details": False, "output": False}
bar = status["price_model"]["bar"]
assert bar["visible"] and 0.0 < bar["target_fraction"] < 1.0
assert bar["low"] < bar["target"] < bar["high"]
print("result tabs, gauge, price bar, and collapsed disclosures ok")
PY
"$here/action.sh" dev-research-overlay details
"$here/wait.sh" 's["research"]["overlay"] == "Run details & telemetry"' 5 >/dev/null
"$here/key.sh" Escape
sleep 0.4

# The execution log opens the grouped action view.
"$here/action.sh" dev-research-overlay actions
"$here/wait.sh" 's["research"]["overlay"] == "Execution log"' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-actions.json"
python3 - "$UI_RUN_DIR/research-actions.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
actions = status["report_actions"]
assert actions["available"]
assert actions["model_responses"] >= 1 and actions["steps"] >= 1
assert actions["events"] > 0
print("execution-log action view ok")
PY
"$here/key.sh" Escape
sleep 0.4

# The sample shows provider thinking, a tool call, and search results.
"$here/action.sh" dev-research-overlay actions-sample
"$here/wait.sh" 's["research"]["overlay"] == "Execution log"' 5 >/dev/null
"$here/shot.sh" "$UI_RUN_DIR/research-actions.png" 1200x760+0+0 >/dev/null
copy_screenshot research-actions.png
"$here/key.sh" Escape
sleep 0.4
"$here/action.sh" dev-research-tab overview
"$here/wait.sh" 's["research"]["result_tab"] == "overview"' 5 >/dev/null

# Citations are numbered, open a source popover, and focus the Evidence tab.
"$here/action.sh" dev-research-tab thesis
"$here/wait.sh" 's["research"]["result_tab"] == "thesis"' 5 >/dev/null
"$here/action.sh" dev-research-citation finnhub:earnings:2026-09-30:0
"$here/wait.sh" 's["research"]["citation_popover"] == "finnhub:earnings:2026-09-30:0"' 5 >/dev/null
"$here/key.sh" Escape
sleep 0.3
"$here/action.sh" dev-research-citation-focus finnhub:earnings:2026-09-30:0
"$here/wait.sh" 's["research"]["evidence_explorer"]["focused"] == "finnhub:earnings:2026-09-30:0"' 5 >/dev/null
snapshot "$UI_RUN_DIR/research-citation.json"
python3 - "$UI_RUN_DIR/research-citation.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
citations = status["report_citations"]
assert citations["citations"] > 0 and citations["known"] > 0
assert status["result_tab"] == "evidence"
assert status["evidence_explorer"]["focused"] == "finnhub:earnings:2026-09-30:0"
assert status["evidence_explorer"]["visible"] == 1
print("citations, popover, and evidence focus ok")
PY
"$here/action.sh" dev-research-citation-focus ""
"$here/wait.sh" 's["research"]["evidence_explorer"]["focused"] is None and s["research"]["evidence_explorer"]["visible"] == s["research"]["evidence_explorer"]["loaded"]' 5 >/dev/null
"$here/action.sh" dev-research-tab overview
"$here/wait.sh" 's["research"]["result_tab"] == "overview"' 5 >/dev/null


# Step 2: saved runs and filters.
"$here/action.sh" dev-research-step run
"$here/wait.sh" 's["research"]["step"] == "Run"' 5 >/dev/null
"$here/action.sh" dev-research-config history-rating=4
"$here/wait.sh" 's["research"]["visible_runs"] == 0' 5 >/dev/null
"$here/action.sh" dev-research-config history-rating=1
"$here/wait.sh" 's["research"]["visible_runs"] == 2' 5 >/dev/null
"$here/action.sh" dev-research-config history-search=no-such-run
"$here/wait.sh" 's["research"]["visible_runs"] == 0' 5 >/dev/null
"$here/action.sh" dev-research-config history-search=
"$here/wait.sh" 's["research"]["visible_runs"] == 2' 5 >/dev/null
sleep 0.5
"$here/shot.sh" "$UI_RUN_DIR/research-run.png" 1200x760+0+0 >/dev/null
copy_screenshot research-run.png

# Step 3: the execution timeline and its scroll pause/resume behaviour.
"$here/action.sh" dev-research-step execution
"$here/wait.sh" 's["research"]["step"] == "Execution"' 5 >/dev/null
"$here/action.sh" dev-research-events 80
sleep 0.5
"$here/action.sh" dev-research-scroll older
sleep 0.3
snapshot "$UI_RUN_DIR/research-paused.json"
python3 - "$UI_RUN_DIR/research-paused.json" <<'PY'
import json
import sys
history = json.load(open(sys.argv[1]))["research"]["history"]
assert not history["auto_scroll"]
assert history["value"] + history["page_size"] < history["upper"] - 24
print("scroll pause ok")
PY

"$here/action.sh" dev-research-events 3
sleep 0.5
snapshot "$UI_RUN_DIR/research-new-events.json"
python3 - "$UI_RUN_DIR/research-paused.json" "$UI_RUN_DIR/research-new-events.json" <<'PY'
import json
import sys
paused = json.load(open(sys.argv[1]))["research"]["history"]
current = json.load(open(sys.argv[2]))["research"]["history"]
assert not current["auto_scroll"] and current["new_events"] == 3
assert current["value"] == paused["value"]
assert current["upper"] > paused["upper"]
print("new-event counter and reading position ok")
PY

"$here/action.sh" dev-research-scroll latest
sleep 0.5
snapshot "$UI_RUN_DIR/research-resumed.json"
python3 - "$UI_RUN_DIR/research-resumed.json" <<'PY'
import json
import sys
history = json.load(open(sys.argv[1]))["research"]["history"]
assert history["auto_scroll"] and history["new_events"] == 0
assert abs(history["value"] + history["page_size"] - history["upper"]) < 2
print("scroll resume ok")
PY

# The longest supported horizon is clamped to 252 trading days.
"$here/action.sh" dev-research-config horizon-days=3650
"$here/action.sh" dev-research-start AAPL
"$here/wait.sh" 's["research"]["step"] == "Result" and s["research"]["report_status"] == "Completed" and s["research"]["runs"] == 3' 30 >/dev/null
snapshot "$UI_RUN_DIR/research-capped.json"
python3 - "$UI_RUN_DIR/research-capped.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
model = status["price_model"]
assert model["target_visible"] and model["horizon"] == "252 trading days"
print("maximum price-model horizon ok")
PY
"$here/action.sh" dev-research-config horizon-days=365

# Restart at a real narrow size; shot.sh crops only and cannot resize.
"$here/stop.sh" >/dev/null 2>&1 || true
pkill -x alpa 2>/dev/null || true
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import pathlib
import re
import sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
text, width_count = re.subn(r"(?m)^window_width = \d+$", "window_width = 900", text, count=1)
text, height_count = re.subn(r"(?m)^window_height = \d+$", "window_height = 760", text, count=1)
assert width_count == height_count == 1
path.write_text(text)
PY
"$here/start.sh" >/dev/null
"$here/action.sh" dev-open-research
"$here/wait.sh" 's["research"]["open"]' 15 >/dev/null
"$here/action.sh" dev-research-open AAPL
"$here/wait.sh" 's["research"]["step"] == "Result" and s["research"]["report_status"] == "Completed" and s["research"]["runs"] == 3 and s["research"]["layout"]["narrow"]' 20 >/dev/null

"$here/action.sh" dev-research-config evidence-kind=2
"$here/wait.sh" 's["research"]["evidence_explorer"]["visible"] == 1 and s["research"]["evidence_explorer"]["loaded"] >= 9' 5 >/dev/null
"$here/action.sh" dev-research-config evidence-kind=0
"$here/wait.sh" 's["research"]["evidence_explorer"]["visible"] == s["research"]["evidence_explorer"]["loaded"]' 5 >/dev/null

snapshot "$UI_RUN_DIR/research-narrow.json"
python3 - "$UI_RUN_DIR/research-narrow.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
assert status["layout"]["narrow"]
assert status["layout"]["width"] <= 900 and status["layout"]["clamp_width"] <= 900
assert status["step"] == "Result"
assert status["report_model"] == "mock-research"
assert status["price_model"]["target_visible"]
assert status["factor_count"] == 7 and status["evidence_items"] >= 9
print("narrow layout, evidence filter, and price model ok")
PY
"$here/shot.sh" "$UI_RUN_DIR/research-narrow.png" 900x760+0+0 >/dev/null
copy_screenshot research-narrow.png

# Runs saved before the price model stay readable and show why it is absent.
python3 - "$ALPA_RESEARCH_DIR" <<'PY'
import json
from pathlib import Path
import sys
root = Path(sys.argv[1]) / "AAPL"
for run in root.iterdir():
    path = run / "report.json"
    report = json.loads(path.read_text())
    report.pop("price_model", None)
    path.write_text(json.dumps(report))
PY
"$here/action.sh" dev-research-open AAPL
"$here/wait.sh" 's["research"]["step"] == "Result" and not s["research"]["price_model"]["target_visible"] and s["research"]["price_model"]["unavailable_visible"]' 15 >/dev/null
snapshot "$UI_RUN_DIR/research-old-run.json"
python3 - "$UI_RUN_DIR/research-old-run.json" <<'PY'
import json
import sys
status = json.load(open(sys.argv[1]))["research"]
assert status["step"] == "Result"
assert status["price_model"]["unavailable_visible"]
print("runs without a saved price model degrade cleanly ok")
PY

echo "Research flow smoke test passed."
