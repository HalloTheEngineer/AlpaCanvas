#!/usr/bin/env bash
# Offline checks that the Movers and Calendar features work with Webull off.
#
# Alpaca's top movers, its corporate actions, and Finnhub's earnings calendar
# answer through the same fixture servers the other smokes use, so this proves
# the documented path without a network and without ALPA_WEBULL.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
trap '"$here/stop.sh" >/dev/null 2>&1 || true; [ -n "${finnhub_pid:-}" ] && kill "$finnhub_pid" >/dev/null 2>&1 || true' EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"

# The guest capability stays off for the whole run; the documented providers
# answer instead.
export ALPA_WEBULL=off
unset ALPA_WEBULL_BASE || true

FINNHUB_PORT="${FINNHUB_MOCK_PORT:-8771}"
python3 "$here/../../tools/mock_finnhub.py" --port "$FINNHUB_PORT" \
  >"$UI_RUN_DIR/mock-finnhub.log" 2>&1 &
finnhub_pid=$!
export FINNHUB_API_KEY="mock-finnhub-key"
export FINNHUB_BASE_URL="http://127.0.0.1:${FINNHUB_PORT}/api/v1"

for _ in $(seq 1 40); do
  curl -fsS "http://127.0.0.1:${FINNHUB_PORT}/health" >/dev/null 2>&1 && break
  sleep 0.25
done

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25

"$here/action.sh" dev-open-movers
"$here/wait.sh" 's["movers"]["rows"] >= 2 and s["movers"]["source"] == "Alpaca"' 20
"$here/status.sh" "$UI_RUN_DIR/alt-movers.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-movers.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))
movers = state["movers"]
assert movers["source"] == "Alpaca", movers
assert movers["error"] is None, movers
assert movers["rows_side"] == "rise", movers
first = movers["first_row"]
# Alpaca ranks symbols, not venues, so no listing is invented for a row.
assert first["listing"] is None, first
assert first["symbol"], first
print("movers came from Alpaca:", movers["rows"], "rows")
PY

# The other side of the ranking is a separate request, not a relabel.
"$here/action.sh" dev-movers-side losers
"$here/wait.sh" 's["movers"]["rows_side"] == "fall" and s["movers"]["rows"] >= 1' 20
"$here/action.sh" dev-movers-side gainers
"$here/wait.sh" 's["movers"]["rows_side"] == "rise"' 20

# U.S. earnings: Finnhub with no guest capability.
"$here/action.sh" dev-open-calendar
"$here/action.sh" dev-calendar-view us
"$here/wait.sh" 's["calendar"]["us"]["rows"] >= 1' 25
"$here/status.sh" "$UI_RUN_DIR/alt-us.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-us.json" <<'PY'
import json
import sys

us = json.load(open(sys.argv[1]))["calendar"]["us"]
assert us["error"] is None, us
first = us["first"]
assert first["source"] == "Finnhub earnings calendar", first
assert first["listing"] is None, first
assert first["symbol"], first
print("U.S. earnings came from Finnhub:", us["rows"], "rows")
PY

# The watchlist column reads the same calendar, and keeps only a report still
# ahead of the viewer: the fixture answers with a past report and one from
# this morning too.
"$here/wait.sh" 'len(s["watch_earnings"]["next"]) >= 3' 25
"$here/status.sh" "$UI_RUN_DIR/alt-watch-earnings.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-watch-earnings.json" <<'PY'
import datetime as dt
import json
import sys

state = json.load(open(sys.argv[1]))["watch_earnings"]
# The app runs on Eastern dates, so the check does too.
today = dt.datetime.now(dt.timezone.utc).astimezone(dt.timezone(dt.timedelta(hours=-5))).date()
next_by_symbol = state["next"]
assert next_by_symbol, state
for symbol, info in next_by_symbol.items():
    date = dt.date.fromisoformat(info["release_date"])
    assert date >= today, (symbol, date, today)
# AAPL has a reported row five days ago and a scheduled one in two days; the
# column must name the scheduled one.
assert next_by_symbol["AAPL"]["release_date"] > today.isoformat(), next_by_symbol["AAPL"]
# MSFT reported this morning, so its next report is the later fixture row.
assert next_by_symbol["MSFT"]["release_date"] > today.isoformat(), next_by_symbol["MSFT"]
# NVDA's nearest row carries a placeholder actual and a quarter is a year out;
# the nearer date wins, because the date is the fact this rests on.
near = (today + dt.timedelta(days=7)).isoformat()
assert next_by_symbol["NVDA"]["release_date"] <= near, next_by_symbol["NVDA"]
labels = state["labels"]
assert labels["AAPL"] != "—", labels
print("watchlist column kept only upcoming reports:", len(next_by_symbol))
PY

# U.S. splits: Alpaca corporate actions, no guest capability.
"$here/action.sh" dev-calendar-view splits
"$here/wait.sh" 's["calendar"]["splits"]["rows"] >= 1' 25
"$here/status.sh" "$UI_RUN_DIR/alt-splits.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-splits.json" <<'PY'
import json
import sys

splits = json.load(open(sys.argv[1]))["calendar"]["splits"]
assert splits["error"] is None, splits
first = splits["first"]
assert first["source"] == "Alpaca corporate actions", first
assert first["ratio"], first
print("U.S. splits came from Alpaca:", splits["rows"], "rows")
PY

# U.S. dividends: one exchange-local ex-date, two days out in the fixture.
"$here/action.sh" dev-calendar-view dividends
"$here/action.sh" dev-calendar-day 2
"$here/wait.sh" 's["calendar"]["dividends"]["rows"] >= 1' 25
"$here/status.sh" "$UI_RUN_DIR/alt-dividends.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-dividends.json" <<'PY'
import json
import sys

dividends = json.load(open(sys.argv[1]))["calendar"]["dividends"]
assert dividends["error"] is None, dividends
first = dividends["first"]
assert first["source"] == "Alpaca corporate actions", first
assert first["amount"] != "amount n/a", first
print("U.S. dividends came from Alpaca:", dividends["rows"], "rows")
PY

# Nothing anywhere reported a disabled Webull feature.
"$here/status.sh" "$UI_RUN_DIR/alt-all.json" >/dev/null
python3 - "$UI_RUN_DIR/alt-all.json" <<'PY'
import json
import sys

status = json.load(open(sys.argv[1]))
text = json.dumps(status)
assert "Webull is off" not in text, text
for panel, key in [("movers", "movers"), ("calendar", "calendar")]:
    assert status.get(key) is not None, panel
print("no feature reported a disabled Webull capability")
PY

echo "Webull-free Movers and Calendar check passed."
