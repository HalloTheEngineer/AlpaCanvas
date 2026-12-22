#!/usr/bin/env bash
# Verify that fast dropdown gestures coalesce selection and network side effects.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
# Count scanner attempts without allowing external HTTPS traffic.
export HTTPS_PROXY=http://127.0.0.1:9
export https_proxy=http://127.0.0.1:9
export NO_PROXY=127.0.0.1,localhost
export no_proxy=127.0.0.1,localhost
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

network_requests() {
  python3 - "$1" "$2" "$3" <<'PY'
import json
import sys

before_path, after_path, url = sys.argv[1:]
def events(path):
    with open(path) as stream:
        return [json.loads(line) for line in stream if line.strip()]
before = events(before_path)
seq = max((event["seq"] for event in before), default=0)
count = sum(
    event["seq"] > seq
    and event["kind"] == "request"
    and event.get("url") == url
    for event in events(after_path)
)
print(count)
PY
}

wait_network_requests() {
  local before="$1" after="$2" url="$3" expected="$4" count=0
  for _ in $(seq 1 50); do
    "$here/action.sh" dev-export-network "$after"
    count="$(network_requests "$before" "$after" "$url")"
    if [[ "$count" == "$expected" ]]; then
      return 0
    fi
    sleep 0.1
  done
  echo "expected $expected requests for $url, got $count" >&2
  return 1
}

mock_has_overview_requests() {
  python3 - "$1" "$2" "$UI_RUN_DIR/mock.log" <<'PY'
import sys
marker, symbol, path = int(sys.argv[1]), sys.argv[2], sys.argv[3]
with open(path) as stream:
    lines = stream.readlines()[marker:]
bars = any(
    f"/v2/stocks/{symbol}/bars?" in line and "limit=260" in line
    for line in lines
)
snapshot = any(
    "/snapshots?" in line and f"symbols={symbol}&" in line
    for line in lines
)
raise SystemExit(0 if bars and snapshot else 1)
PY
}

wait_mock_overview_requests() {
  local marker="$1" symbol="$2"
  for _ in $(seq 1 50); do
    if mock_has_overview_requests "$marker" "$symbol"; then
      return 0
    fi
    sleep 0.1
  done
  tail -n +$((marker + 1)) "$UI_RUN_DIR/mock.log" >&2
  return 1
}

"$here/start.sh" --reset
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null

# Start on Local. Seven rapid notches end on TradingView, but only the final
# provider may run a scan and emit a scanner request.
"$here/action.sh" dev-open-screener
"$here/wait.sh" 's["screener"]["generation"] >= 1' 10 >/dev/null
"$here/scroll.sh" 140 270 down 1
"$here/wait.sh" 's["screener"]["provider"] == "local" and s["screener"]["generation"] >= 2 and not s["screener"]["loading"]' 30 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/scroll-screener-before-status.json" >/dev/null
"$here/action.sh" dev-export-network "$UI_RUN_DIR/scroll-screener-before.jsonl"
before_generation="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["screener"]["generation"])' "$UI_RUN_DIR/scroll-screener-before-status.json")"
"$here/scroll-probe.sh" 140 270 down 7 "$UI_RUN_DIR/scroll-screener-preview-status.json"
python3 - "$UI_RUN_DIR/scroll-screener-before-status.json" "$UI_RUN_DIR/scroll-screener-preview-status.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))
preview = json.load(open(sys.argv[2]))
assert preview["dropdowns"]["screener-provider"]["selected"] == 0, preview
assert preview["screener"]["provider"] == before["screener"]["provider"] == "local"
assert preview["screener"]["generation"] == before["screener"]["generation"]
print("screener live preview: visible TradingView, committed Local passed")
PY
"$here/wait.sh" 's["screener"]["provider"] == "tradingview" and s["screener"]["generation"] == '"$((before_generation + 1))" 10 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/scroll-screener-after-status.json" >/dev/null
wait_network_requests   "$UI_RUN_DIR/scroll-screener-before.jsonl"   "$UI_RUN_DIR/scroll-screener-after.jsonl"   "https://scanner.tradingview.com/america/scan" 1
python3 - "$UI_RUN_DIR/scroll-screener-before-status.json" "$UI_RUN_DIR/scroll-screener-after-status.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))["screener"]
after = json.load(open(sys.argv[2]))["screener"]
assert after["generation"] == before["generation"] + 1, (before, after)
assert after["provider"] == "tradingview", after
print("screener burst: one generation and one scanner request passed")
PY

# An immediate click cancels the preview before GTK opens the menu. Neither the
# click nor the old timer may commit the previewed Local provider.
"$here/action.sh" dev-export-network "$UI_RUN_DIR/scroll-screener-cancel-before.jsonl"
"$here/scroll-probe.sh" 140 270 down 1 "$UI_RUN_DIR/scroll-screener-cancel-click.json" click
sleep 0.35
"$here/status.sh" "$UI_RUN_DIR/scroll-screener-cancel-after.json" >/dev/null
"$here/action.sh" dev-export-network "$UI_RUN_DIR/scroll-screener-cancel-after.jsonl"
python3 - "$UI_RUN_DIR/scroll-screener-after-status.json" "$UI_RUN_DIR/scroll-screener-cancel-click.json" "$UI_RUN_DIR/scroll-screener-cancel-after.json" <<'PY'
import json
import sys
committed = json.load(open(sys.argv[1]))["screener"]
for path in sys.argv[2:]:
    state = json.load(open(path))
    assert state["dropdowns"]["screener-provider"]["selected"] == 0, state
    assert state["screener"]["provider"] == "tradingview", state
    assert state["screener"]["generation"] == committed["generation"], state
print("screener immediate-click cancellation passed")
PY
test "$(network_requests "$UI_RUN_DIR/scroll-screener-cancel-before.jsonl" "$UI_RUN_DIR/scroll-screener-cancel-after.jsonl" "https://scanner.tradingview.com/america/scan")" == 0
"$here/key.sh" Escape
"$here/action.sh" dev-close-tab

# The two-scope news selector has the same burst requirement. Local-only RSS
# makes the request deterministic and keeps the suite offline.
"$here/action.sh" dev-open-news
"$here/wait.sh" 's["news"]["present"] and s["news"]["generation"] >= 1 and not s["news"]["loading"]' 20 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/scroll-news-before-status.json" >/dev/null
"$here/action.sh" dev-export-network "$UI_RUN_DIR/scroll-news-before.jsonl"
before_generation="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["news"]["generation"])' "$UI_RUN_DIR/scroll-news-before-status.json")"
"$here/scroll-probe.sh" 100 272 down 7 "$UI_RUN_DIR/scroll-news-preview-status.json"
python3 - "$UI_RUN_DIR/scroll-news-before-status.json" "$UI_RUN_DIR/scroll-news-preview-status.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))
preview = json.load(open(sys.argv[2]))
assert preview["dropdowns"]["news-scope"]["selected"] == 1, preview
assert preview["news"]["generation"] == before["news"]["generation"]
print("news live preview: visible Watchlist, commit still pending passed")
PY
"$here/wait.sh" 's["news"]["scope"] == "watchlist" and s["news"]["generation"] == '"$((before_generation + 1))"' and not s["news"]["loading"]' 20 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/scroll-news-after-status.json" >/dev/null
wait_network_requests   "$UI_RUN_DIR/scroll-news-before.jsonl"   "$UI_RUN_DIR/scroll-news-after.jsonl"   "http://127.0.0.1:$UI_FEED_PORT/feed.xml" 1
python3 - "$UI_RUN_DIR/scroll-news-before-status.json" "$UI_RUN_DIR/scroll-news-after-status.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))["news"]
after = json.load(open(sys.argv[2]))["news"]
assert after["generation"] == before["generation"] + 1, (before, after)
assert after["scope"] == "watchlist", after
print("news burst: one generation and one feed request passed")
PY
"$here/action.sh" dev-close-tab

# Six notches from SPY end on AMD. Only AMD may load; intermediate symbols must
# not produce overview bar requests.
marker="$(wc -l < "$UI_RUN_DIR/mock.log")"
"$here/action.sh" dev-open-overview SPY
"$here/wait.sh" 's["active_title"] == "SPY overview"' 10 >/dev/null
wait_mock_overview_requests "$marker" SPY
marker="$(wc -l < "$UI_RUN_DIR/mock.log")"
"$here/scroll-probe.sh" 125 198 down 6 "$UI_RUN_DIR/scroll-overview-preview-status.json"
python3 - "$UI_RUN_DIR/scroll-overview-preview-status.json" "$marker" "$UI_RUN_DIR/mock.log" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
marker = int(sys.argv[2])
assert state["active_title"] == "SPY overview", state
assert state["dropdowns"]["overview-symbol-picker"]["labels"][0] == "AMD", state
lines = open(sys.argv[3]).readlines()[marker:]
assert not any("/bars?" in line or "/snapshots?" in line for line in lines), lines
print("overview live preview: visible AMD, committed SPY and no requests passed")
PY
"$here/wait.sh" 's["active_title"] == "AMD overview"' 10 >/dev/null
wait_mock_overview_requests "$marker" AMD
sleep 0.3
tail -n +$((marker + 1)) "$UI_RUN_DIR/mock.log" > "$UI_RUN_DIR/scroll-overview-requests.log"
python3 - "$UI_RUN_DIR/scroll-overview-requests.log" <<'PY'
import sys
lines = open(sys.argv[1]).readlines()
bars = [line for line in lines if "/bars?" in line and "limit=260" in line]
snapshots = [
    line for line in lines
    if "/snapshots?" in line and "symbols=AMD&" in line
]
assert len(bars) == 1 and "/v2/stocks/AMD/bars?" in bars[0], lines
assert len(snapshots) == 1, lines
for symbol in ("SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "META"):
    assert not any(f"/v2/stocks/{symbol}/bars?" in line for line in lines), (symbol, lines)
print("overview burst: final symbol only, one bar and one snapshot request passed")
PY

# The custom picker has the same immediate-click cancellation guarantee.
cancel_marker="$(wc -l < "$UI_RUN_DIR/mock.log")"
"$here/scroll-probe.sh" 125 198 down 1 "$UI_RUN_DIR/scroll-overview-cancel-click.json" click
sleep 0.35
"$here/status.sh" "$UI_RUN_DIR/scroll-overview-cancel-after.json" >/dev/null
python3 - "$UI_RUN_DIR/scroll-overview-cancel-click.json" "$UI_RUN_DIR/scroll-overview-cancel-after.json" "$cancel_marker" "$UI_RUN_DIR/mock.log" <<'PY'
import json
import sys
for path in sys.argv[1:3]:
    state = json.load(open(path))
    assert state["active_title"] == "AMD overview", state
    assert state["dropdowns"]["overview-symbol-picker"]["labels"][0] == "AMD", state
lines = open(sys.argv[4]).readlines()[int(sys.argv[3]):]
assert not any("/v2/stocks/META/bars?" in line for line in lines), lines
assert not any("/snapshots?" in line and "symbols=META&" in line for line in lines), lines
print("overview immediate-click cancellation passed")
PY
"$here/key.sh" Escape
"$here/action.sh" dev-close-overview

echo "Dropdown scroll burst smoke test passed."
