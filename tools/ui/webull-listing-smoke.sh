#!/usr/bin/env bash
# Two Webull listings that share one ticker, proven through real HTTP.
#
# The screener fixture serves the same symbol on two venues with different
# ticker ids, the history route answers a different series per id, and both the
# history and quote routes can be held open on purpose. So a venue switch, a
# late answer for the venue that was left, a timeframe switch after one, the
# primary provider replacing a fallback series, and the 25-listing quote batch
# are all checked against what the app actually requested.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
PORT="${UI_WEBULL_PORT:-8774}"
BASE="http://127.0.0.1:${PORT}"
export ALPA_WEBULL="screener,history,quotes,earnings"
export ALPA_WEBULL_BASE="$BASE"
ALPACA_MOCK="http://127.0.0.1:8765"
# The mock starts before the harness creates its run directory.
mkdir -p "$UI_RUN_DIR"

mock_pid=""
cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
  if [ -n "$mock_pid" ]; then
    kill "$mock_pid" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

# The app writes its configuration asynchronously on shutdown, so a rewrite
# has to wait for the process rather than for the stop script.
stop_and_wait() {
  sleep 1.2
  "$here/stop.sh" >/dev/null 2>&1 || true
  for _ in $(seq 1 80); do
    if ! pgrep -f "^$UI_BIN gui$" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "GUI did not exit before the config rewrite" >&2
  return 1
}

mode() { curl -fsS "${BASE}/__mode/$1" >/dev/null; }
clear_cache() { rm -rf "$UI_CACHE/alpacanvas/webull"; }
# Hold one listing's history, or every listing's, until release. The answers are
# then late by decision instead of by timing.
hold() { curl -fsS "${BASE}/__hold/$1" >/dev/null; }
release() { curl -fsS "${BASE}/__release" >/dev/null; }
hold_quotes() { curl -fsS "${BASE}/__holdquotes" >/dev/null; }

python3 "$here/../../tools/mock_webull.py" --port "$PORT" >"$UI_RUN_DIR/webull-listing-mock.log" 2>&1 &
mock_pid=$!
for _ in $(seq 1 50); do
  if curl -fsS "${BASE}/__mode/ok" >/dev/null 2>&1; then
    break
  fi
  sleep 0.1
done

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
mkdir -p "$UI_CONFIG/alpa"
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
# Periodic refreshes would add requests of their own to the fixture log.
"$here/action.sh" dev-set-refresh 300 >/dev/null

assert_chart() {
  "$here/status.sh" "$UI_RUN_DIR/listing.json" >/dev/null
  python3 - "$UI_RUN_DIR/listing.json" "$@" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))
check = sys.argv[2]
bars = int(sys.argv[3])
listing = int(sys.argv[4])
chart = state["chart"]
selected = state["webull_listing"]["selected"]
assert chart["symbol"] == "DUAL", chart
assert chart["listing"] == listing, chart
assert selected is not None, "activation did not select a listing"
assert selected["ticker_id"] == listing, selected
assert selected["symbol"] == "DUAL", selected
assert chart["fallback"] is True, chart
assert chart["bars"] == bars, (check, chart["bars"], bars)
print(f"chart venue {check} ok")
PY
}

assert_batch_sizes() {
  python3 - "$1" <<'PY'
import json
import sys

batches = json.load(open(sys.argv[1]))
sizes = [len(batch) for batch in batches]
assert sizes == [25, 1], sizes
ids = [int(value) for batch in batches for value in batch]
assert len(ids) == len(set(ids)) == 26, ids
print("quote batches are 25 then 1")
PY
}

snapshot_report() {
  "$here/status.sh" "$UI_RUN_DIR/snapshots.json" >/dev/null
  python3 - "$UI_RUN_DIR/snapshots.json" "$@" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))
check = sys.argv[2]
expected = set(sys.argv[3].split(",")) if sys.argv[3] else set()
absent = set(sys.argv[4].split(",")) if len(sys.argv) > 4 and sys.argv[4] else set()
snapshots = state["watch_snapshots"]
rows = snapshots["rows"]
symbols = {row["symbol"] for row in rows}
assert snapshots["loading"] is False, snapshots
assert snapshots["error"] is None, snapshots["error"]
assert symbols == expected, (check, sorted(symbols), sorted(expected))
assert not (symbols & absent), (check, sorted(symbols & absent))
assert all(row["price"] is not None for row in rows), rows[:3]
print(f"watch snapshots {check} ok")
PY
}

# One symbol, two venues: each row names its own ticker id and exchange.
mode dual
clear_cache
"$here/action.sh" dev-open-screener >/dev/null
"$here/action.sh" dev-screener-provider webull >/dev/null
"$here/action.sh" dev-screener-run >/dev/null
"$here/wait.sh" 's["screener"]["rows"] == 2 and not s["screener"]["loading"]' 40 >/dev/null

# Row 0 is the ARCA listing, row 1 the NYSE one.
"$here/action.sh" dev-screener-activate 0 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500001 and s["chart"]["fallback"] and s["chart"]["bars"] == 40' 40 >/dev/null
assert_chart first_venue 40 913500001

# Load the first venue's weekly series too, so the cache holds both intervals.
"$here/action.sh" dev-set-timeframe 1Week >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Week" and s["chart"]["bars"] == 20' 40 >/dev/null
"$here/action.sh" dev-set-timeframe 1Day >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["bars"] == 40' 40 >/dev/null

# The same symbol on the other venue is a different series, not a no-op.
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500002 and s["chart"]["fallback"] and s["chart"]["bars"] == 26' 40 >/dev/null
assert_chart second_venue 26 913500002

# Weekly on this venue has its own series, and daily comes back unchanged.
"$here/action.sh" dev-set-timeframe 1Week >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Week" and s["chart"]["listing"] == 913500002 and s["chart"]["bars"] == 13' 40 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/listing-week.json" >/dev/null
python3 - "$UI_RUN_DIR/listing-week.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["timeframe"] == "1Week", chart
assert chart["listing"] == 913500002, chart
assert chart["bars"] == 13, chart
print("chart venue weekly ok")
PY
"$here/action.sh" dev-set-timeframe 1Day >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["bars"] == 26 and s["chart"]["listing"] == 913500002' 40 >/dev/null

# Back to the first venue: its own series returns, not the second one's.
"$here/action.sh" dev-screener-activate 0 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500001 and s["chart"]["bars"] == 40' 40 >/dev/null
assert_chart first_venue_again 40 913500001

# A late answer for the venue that was left cannot repaint the chart.
clear_cache
curl -fsS "${BASE}/__history/" >/dev/null
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500002 and s["chart"]["bars"] == 26' 40 >/dev/null
hold 913500001
"$here/action.sh" dev-screener-activate 0 >/dev/null
sleep 0.6
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500002 and s["chart"]["bars"] == 26' 40 >/dev/null
release
sleep 1.5
assert_chart late_first_venue 26 913500002
curl -fsS "${BASE}/__history/" >"$UI_RUN_DIR/history-requests.json"
python3 - "$UI_RUN_DIR/history-requests.json" <<'PY'
import json
import sys

requests = [tuple(item) for item in json.load(open(sys.argv[1]))]
# The abandoned venue's daily series was fetched and answered, so the drop is a
# decision about the answer rather than a request that never happened.
assert (913500001, "d1") in requests, requests
assert (913500002, "d1") in requests, requests
print("the abandoned venue answered and was dropped")
PY

# After a venue change, the previous venue's candles are not in the cache for
# another interval either. The weekly request is held, so a stale weekly series
# would be the only thing on screen.
hold 913500002
"$here/action.sh" dev-set-timeframe 1Week >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Week" and s["chart"]["listing"] == 913500002' 40 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/listing-week-held.json" >/dev/null
python3 - "$UI_RUN_DIR/listing-week-held.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
# Nothing of the first venue's 20 weekly bars may stand in while this venue's
# weekly series is still being read.
assert chart["bars"] == 0, chart
assert chart["fallback"] is False, chart
print("no other venue's weekly series is shown while this one loads")
PY
release
"$here/wait.sh" 's["chart"]["bars"] == 13 and s["chart"]["fallback"]' 40 >/dev/null
"$here/action.sh" dev-set-timeframe 1Day >/dev/null
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["bars"] == 26' 40 >/dev/null

# Returning to the first venue before its first answer arrives settles on that
# venue's own series, and the abandoned venue's 26 bars never stick.
clear_cache
curl -fsS "${BASE}/__history/" >/dev/null
hold 913500001
"$here/action.sh" dev-screener-activate 0 >/dev/null
sleep 0.4
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500002 and s["chart"]["bars"] == 26' 40 >/dev/null
"$here/action.sh" dev-screener-activate 0 >/dev/null
release
"$here/wait.sh" 's["chart"]["listing"] == 913500001 and s["chart"]["bars"] == 40' 40 >/dev/null
assert_chart returned_before_answer 40 913500001
curl -fsS "${BASE}/__history/" >"$UI_RUN_DIR/history-return.json"
python3 - "$UI_RUN_DIR/history-return.json" <<'PY'
import json
import sys

requests = [tuple(item) for item in json.load(open(sys.argv[1]))]
# Two answers for the first venue were in flight, and neither left the second
# venue's series on screen.
assert requests.count((913500001, "d1")) >= 2, requests
print("both answers for the returned venue settled on its own series")
PY

# Markers belong to a listing too: each venue's calendar is its own date.
"$here/wait.sh" 's["chart"]["events"].get("ticker_id") == 913500001' 60 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/markers-first.json" >/dev/null
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" 's["chart"]["listing"] == 913500002 and s["chart"]["bars"] == 26' 40 >/dev/null
"$here/wait.sh" 's["chart"]["events"].get("ticker_id") == 913500002' 60 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/markers-second.json" >/dev/null
python3 - "$UI_RUN_DIR/markers-first.json" "$UI_RUN_DIR/markers-second.json" <<'PY'
import json
import sys

first = json.load(open(sys.argv[1]))["chart"]["events"]["markers"]
second = json.load(open(sys.argv[2]))["chart"]["events"]["markers"]
if not first or not second:
    raise SystemExit(f"markers missing: {first} {second}")
# The fixture dates an earnings row by ticker id, so the two venues cannot
# report the same marker.
assert {marker["date"] for marker in first} != {marker["date"] for marker in second}, (
    first,
    second,
)
print("each venue keeps its own calendar markers")
PY

# The primary provider replacing the fallback series in one step, through the
# provider path: the mock starts answering for this asset with its own series.
curl -fsS "${ALPACA_MOCK}/__mode/dualbars" >/dev/null
"$here/action.sh" dev-refresh-chart >/dev/null
"$here/wait.sh" 'not s["chart"]["fallback"] and s["chart"]["bars"] > 26' 60 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/listing-recovered.json" >/dev/null
python3 - "$UI_RUN_DIR/listing-recovered.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["fallback"] is False, chart
# The fallback held 26 bars. Merging it into a full primary answer would
# exceed the 260-bar limit; a replacement stays inside it.
assert 26 < chart["bars"] <= 260, chart
assert chart["listing"] == 913500002, chart
print("the primary provider replaced the fallback series whole")
PY
curl -fsS "${ALPACA_MOCK}/__mode/ok" >/dev/null
mode ok

# Quotes: a 26-symbol list, one of them the two-venue fixture, is read 25 at a
# time and the mock says so.
stop_and_wait
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import json
import re
import sys

# F01-F25 plus DUAL: one quote batch of 25 and one of 1, and a symbol whose
# listing can change while a request is in flight.
symbols = [f"F{index:02d}" for index in range(1, 26)] + ["DUAL"]
path = Path(sys.argv[1])
text = path.read_text()
text, count = re.subn(
    r'(?m)^symbols = \[.*\]$',
    "symbols = " + json.dumps(symbols),
    text,
    count=1,
)
assert count == 1, count
# A second list, so switching lists while a read is in flight can be checked.
text += '\n[[watchlists]]\nname = "Other"\nsymbols = ["SPY", "QQQ"]\n'
path.write_text(text)
PY
clear_cache
"$here/start.sh" >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
"$here/action.sh" dev-set-refresh 300 >/dev/null
"$here/action.sh" dev-open-watch-snapshots >/dev/null
"$here/wait.sh" 'len(s["watch_snapshots"]["rows"]) == 26 and not s["watch_snapshots"]["loading"]' 60 >/dev/null
snapshot_report all_symbols "F01,F02,F03,F04,F05,F06,F07,F08,F09,F10,F11,F12,F13,F14,F15,F16,F17,F18,F19,F20,F21,F22,F23,F24,F25,DUAL" ""
curl -fsS "${BASE}/__quotes/" >"$UI_RUN_DIR/quote-batches.json"
assert_batch_sizes "$UI_RUN_DIR/quote-batches.json"

# A symbol removed while its answer is in flight stays removed.
hold_quotes
"$here/action.sh" dev-watch-snapshots-refresh >/dev/null
# The read has to be in flight, or the removal proves nothing.
"$here/wait.sh" 's["watch_snapshots"]["loading"]' 10 >/dev/null
"$here/action.sh" dev-watch-remove F25 >/dev/null
sleep 0.3
release
"$here/wait.sh" 'not s["watch_snapshots"]["loading"]' 60 >/dev/null
snapshot_report removed_symbol "F01,F02,F03,F04,F05,F06,F07,F08,F09,F10,F11,F12,F13,F14,F15,F16,F17,F18,F19,F20,F21,F22,F23,F24,DUAL" "F25"

# The same ticker on another venue: the answer from the venue that was left
# cannot put its exchange and price in the popover.
mode dual
"$here/action.sh" dev-screener-run >/dev/null
"$here/wait.sh" 's["screener"]["rows"] == 2 and s["screener"]["first_row"]["symbol"] == "DUAL"' 40 >/dev/null
hold_quotes
"$here/action.sh" dev-screener-activate 0 >/dev/null
"$here/wait.sh" '(s["webull_listing"]["selected"] or {}).get("ticker_id") == 913500001' 20 >/dev/null
"$here/action.sh" dev-watch-snapshots-refresh >/dev/null
"$here/wait.sh" 's["watch_snapshots"]["loading"]' 10 >/dev/null
sleep 0.3
"$here/action.sh" dev-screener-activate 1 >/dev/null
"$here/wait.sh" '(s["webull_listing"]["selected"] or {}).get("ticker_id") == 913500002' 20 >/dev/null
release
"$here/wait.sh" 'not s["watch_snapshots"]["loading"]' 60 >/dev/null
snapshot_report listing_changed "F01,F02,F03,F04,F05,F06,F07,F08,F09,F10,F11,F12,F13,F14,F15,F16,F17,F18,F19,F20,F21,F22,F23,F24" "DUAL"

# Switching lists mid-read replaces the rows instead of blending two lists.
hold_quotes
"$here/action.sh" dev-watch-snapshots-refresh >/dev/null
"$here/wait.sh" 's["watch_snapshots"]["loading"]' 10 >/dev/null
"$here/action.sh" dev-select-watch-list Other >/dev/null
"$here/action.sh" dev-watch-snapshots-refresh >/dev/null
"$here/wait.sh" 's["watch_snapshots"]["loading"]' 10 >/dev/null
release
"$here/wait.sh" 'not s["watch_snapshots"]["loading"]' 60 >/dev/null
snapshot_report switched_list "SPY,QQQ" "F01,F02,DUAL"

echo "Webull listing and snapshot fixture check passed."
