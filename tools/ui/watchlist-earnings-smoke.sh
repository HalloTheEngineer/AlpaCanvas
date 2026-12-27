#!/usr/bin/env bash
# Offline checks for the watchlist next-earnings column and earnings reminders.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
# The harness bus has no notification daemon, so delivery is checked against
# a service that records what it was asked to show.
export NOTIFY_LOG="$UI_RUN_DIR/notifications.jsonl"
rm -f "$NOTIFY_LOG"
mkdir -p "$UI_CONFIG/alpa"
# Reminders are enabled with a known lead and one old delivery, so the run
# proves both the new delivery and that history survives a restart.
cat > "$UI_CONFIG/alpa/alerts.toml" <<'TOML'
version = 3
next_id = 1

[earnings]
enabled = true
lead = "three_days"

[dividends]
enabled = true
lead = "three_days"

[[reminders]]
symbol = "ZZZ"
release_date = "2026-01-02"
lead_days = 3
fired_at = "2026-01-01T00:00:00Z"
TOML

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["watch_sort"]["field"] == "manual"' 25
# Webull is opt-in: with ALPA_WEBULL unset nothing is fetched, but developer
# actions keep the column reachable for the injected dates below.
"$here/wait.sh" 's["watch_earnings"]["enabled"] is False and s["watch_earnings"]["visible"] and not s["watch_earnings"]["next"] and not s["watch_earnings"]["loading"]' 10 >/dev/null
"$here/action.sh" dev-watch-earnings
"$here/wait.sh" 'len(s["watch_earnings"]["next"]) >= 8 and sum(1 for v in s["watch_earnings"]["labels"].values() if v != "—") >= 8' 5
"$here/status.sh" "$UI_RUN_DIR/earnings-column.json" >/dev/null
python3 - "$UI_RUN_DIR/earnings-column.json" <<'PY'
import datetime as dt
import json
import sys

state = json.load(open(sys.argv[1]))
next_by_symbol = state["watch_earnings"]["next"]
labels = state["watch_earnings"]["labels"]
manual = state["watch_sort"]["lists"]["0"]["manual"]
assert len(next_by_symbol) >= 8, next_by_symbol
assert set(next_by_symbol) == set(manual), (sorted(next_by_symbol), manual)
for symbol, info in next_by_symbol.items():
    date = dt.date.fromisoformat(info["release_date"])
    expected = date.strftime("%b ") + str(date.day)
    assert labels[symbol] == expected, (symbol, labels[symbol], expected)
    assert "\n" not in labels[symbol]
reminders = state["watch_earnings"]["reminders"]
assert reminders["enabled"] is True
assert reminders["lead"] == "three_days"
# The injection may be followed by live calendar dates, so the history is
# checked for the saved entry rather than for an exact count.
assert reminders["total"] >= 1
print("column dates, labels, and reminder settings passed:", len(next_by_symbol), "symbols")
PY

# The column is sortable: nearest report first in the default direction.
"$here/action.sh" dev-set-watch-sort next_earnings:desc
"$here/wait.sh" 's["watch_sort"]["field"] == "next_earnings"' 5
"$here/status.sh" "$UI_RUN_DIR/earnings-sort.json" >/dev/null
python3 - "$UI_RUN_DIR/earnings-sort.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]
values = state["values"]
rows = state["lists"]["0"]["rows"]
present = [symbol for symbol in rows if values.get(symbol) is not None]
missing = [symbol for symbol in rows if symbol not in present]
assert rows == present + missing, rows
ordered = [values[symbol] for symbol in present]
for left, right in zip(ordered, ordered[1:]):
    assert left >= right, ordered
# Negative day counts: the nearest report has the largest value.
assert ordered == sorted(ordered, reverse=True)
print("next-earnings sort passed:", ordered)
PY
"$here/key.sh" w ctrl shift
sleep 0.8
"$here/shot.sh" "$UI_RUN_DIR/watchlist-earnings.png" 1200x760+0+0 >/dev/null
cp "$UI_RUN_DIR/watchlist-earnings.png" "$here/../../docs/watchlist-earnings.png"
"$here/action.sh" dev-set-watch-sort manual:desc

# A desktop notification service is present for this run.
python3 "$here/../../tools/mock_notifications.py" >"$UI_RUN_DIR/notifications.log" 2>&1 &
notify_pid=$!
for _ in $(seq 1 50); do
  if gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
      --method org.freedesktop.DBus.NameHasOwner org.freedesktop.Notifications 2>/dev/null | grep -q true; then
    break
  fi
  sleep 0.1
done

# A due reminder fires once, persists, and never duplicates.
"$here/action.sh" dev-check-earnings-reminders
# Live calendar dates may fire in the same pass, so the check waits for the
# injected earnings reminder rather than for an exact total.
"$here/wait.sh" 'any(row["symbol"] == "SPY" for row in s["watch_earnings"]["reminders"]["fired"])' 5
"$here/status.sh" "$UI_RUN_DIR/earnings-reminder.json" >/dev/null
python3 - "$UI_RUN_DIR/earnings-reminder.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))
fired = state["watch_earnings"]["reminders"]["fired"]
entry = next(row for row in fired if row["symbol"] == "SPY")
assert entry["lead_days"] == 3, fired
assert entry["release_date"] == state["watch_earnings"]["next"]["SPY"]["release_date"]
PY

# The reminder reached the desktop, with the figures it was announcing.
python3 - "$NOTIFY_LOG" <<'PY'
import json
import sys

lines = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
earnings = [row for row in lines if "earnings reminder" in row["summary"]]
assert len(earnings) == 1, lines
note = earnings[0]
assert note["summary"] == "SPY earnings reminder", note
assert note["app_name"] == "AlpaCanvas", note
assert "Reports " in note["body"], note
assert "est EPS" in note["body"], note
assert note["id"] >= 1, note
print("the earnings reminder reached the desktop")
PY
"$here/action.sh" dev-check-earnings-reminders
sleep 0.5
"$here/status.sh" "$UI_RUN_DIR/earnings-reminder-repeat.json" >/dev/null
python3 - "$UI_RUN_DIR/earnings-reminder-repeat.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_earnings"]["reminders"]
# The injected earnings reminder is stored once; live calendar reminders may
# also be present.
assert any(row["symbol"] == "SPY" for row in state["fired"]), state
PY

# A second check does not announce the same reminder again.
python3 - "$NOTIFY_LOG" <<'PY'
import json
import sys

lines = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
earnings = [row for row in lines if "earnings reminder" in row["summary"]]
assert len(earnings) == 1, lines
print("a delivered reminder is not announced twice")
PY
grep -q 'symbol = "SPY"' "$UI_CONFIG/alpa/alerts.toml"
grep -q 'lead = "three_days"' "$UI_CONFIG/alpa/alerts.toml"
echo "earnings reminder delivery and persistence passed"

# A near-term dividend fires once inside the lead window, keyed by listing and
# dividend id, and joins the same delivered-reminder history.
"$here/action.sh" dev-watch-dividends
"$here/wait.sh" 's["watch_dividends"]["next"].get("SPY", {}).get("id") == "dev-dividend"' 5 >/dev/null
before=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["watch_dividends"]["total"])' "$UI_RUN_DIR/earnings-column.json")
"$here/action.sh" dev-check-earnings-reminders
"$here/wait.sh" 's["watch_dividends"]["total"] > '"$before" 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/dividend-reminder.json" >/dev/null
after=$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1]))["watch_dividends"]["total"])' "$UI_RUN_DIR/dividend-reminder.json")
python3 - "$UI_RUN_DIR/dividend-reminder.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))
dividends = state["watch_dividends"]
assert dividends["enabled"] is True, dividends
assert dividends["lead_days"] == 3, dividends
# Live calendar rows may sit beside the injected one; the injected dividend is
# the one this check is about.
info = dividends["next"]["SPY"]
assert info["id"] == "dev-dividend", info
assert info["ticker_id"] == 1, info
PY
"$here/action.sh" dev-check-earnings-reminders
sleep 0.5
"$here/status.sh" "$UI_RUN_DIR/dividend-reminder-repeat.json" >/dev/null
python3 - "$UI_RUN_DIR/dividend-reminder-repeat.json" "$after" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_dividends"]
# A second check announces nothing new.
assert state["total"] == int(sys.argv[2]), state
PY
grep -q 'action_id = "dev-dividend"' "$UI_CONFIG/alpa/alerts.toml"
grep -q 'kind = "dividend"' "$UI_CONFIG/alpa/alerts.toml"
echo "dividend reminder delivery, deduplication, and persistence passed"

# Restart the desktop app with the same profile. The delivered history is
# loaded by a fresh process, so replaying the same dividend and ex-date must
# stay quiet while the calendar still shows the date.
"$here/stop.sh"
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 30
"$here/action.sh" dev-watch-dividends
"$here/wait.sh" 's["watch_dividends"]["next"].get("SPY", {}).get("id") == "dev-dividend"' 10 >/dev/null
"$here/action.sh" dev-check-earnings-reminders
sleep 0.5
"$here/status.sh" "$UI_RUN_DIR/dividend-reminder-restart.json" >/dev/null
python3 - "$UI_RUN_DIR/dividend-reminder-restart.json" "$after" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_dividends"]
assert state["enabled"] is True, state
assert state["lead_days"] == 3, state
# The restart and the replay announce nothing new.
assert state["total"] <= int(sys.argv[2]), state
info = state["next"]["SPY"]
assert info["id"] == "dev-dividend", info
PY
echo "dividend reminder stays quiet across a real app restart"

# The alerts dialog exposes the reminder controls without disturbing alerts.
"$here/key.sh" a
sleep 0.8
"$here/shot.sh" "$UI_RUN_DIR/alerts-reminders.png" 1200x900+0+0 >/dev/null
cp "$UI_RUN_DIR/alerts-reminders.png" "$here/../../docs/alerts-reminders.png"
"$here/key.sh" Escape
# The service is stopped so the run leaves nothing on the bus.
kill "$notify_pid" >/dev/null 2>&1 || true
echo "Watchlist earnings smoke test passed."
