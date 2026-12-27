#!/usr/bin/env bash
# Offline checks for the Webull screener panel. The guest routes are answered by
# tools/mock_webull.py through ALPA_WEBULL_BASE, so the real scan, histogram, and
# failure paths run without a network.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"

PORT="${WEBULL_MOCK_PORT:-8773}"
# Earnings also drives the watchlist calendar the Calendar tab mirrors.
export ALPA_WEBULL=screener,movers,earnings
export ALPA_WEBULL_BASE="http://127.0.0.1:${PORT}"

mock_pid=""
# The watchlist removal check mutates saved state, so the config is snapshotted
# and put back once the app is gone.
watchlist_backup=""
cleanup() {
  code=$?
  "$here/stop.sh" >/dev/null 2>&1 || true
  if [ -n "$watchlist_backup" ] && [ -d "$watchlist_backup" ]; then
    rm -rf "$UI_CONFIG/alpa"
    cp -a "$watchlist_backup" "$UI_CONFIG/alpa"
  fi
  if [ -n "$mock_pid" ]; then
    kill "$mock_pid" >/dev/null 2>&1 || true
  fi
  if [ "$code" -ne 0 ]; then
    echo "--- status ---" >&2
    "$here/status.sh" >&2 || true
    tail -30 "$UI_RUN_DIR/app.log" >&2 || true
  fi
  exit "$code"
}
trap cleanup EXIT

mode() {
  curl -fsS "http://127.0.0.1:${PORT}/__mode/$1" >/dev/null
}
# Rows and buckets are cached for a minute per request payload, so a fixture
# switch has to clear the cache rather than wait it out.
clear_cache() {
  rm -rf "$UI_CACHE/alpacanvas/webull"
}
assert_status() {
  "$here/status.sh" "$UI_RUN_DIR/screener-webull.json" >/dev/null
  python3 - "$UI_RUN_DIR/screener-webull.json" "$1" <<'PY'
import json
import sys

screener = json.load(open(sys.argv[1]))["screener"]
check = sys.argv[2]
if check == "rows":
    assert screener["rows"] == 2, screener
    assert screener["total"] == 2, screener
    assert screener["error"] is None, screener
    assert screener["first_row"]["symbol"] == "AAPL", screener
    # The row names its exact listing, not a symbol to be resolved again.
    assert screener["first_row"]["provider_id"] == 913256135, screener
    assert screener["first_row"]["provider_exchange"] == "NASDAQ", screener
    distribution = screener["distribution"]
    assert distribution["filter"] == "market capitalization", distribution
    assert distribution["total"] == 12, distribution
    assert distribution["buckets"] == 3, distribution
    assert distribution["error"] is None, distribution
elif check == "empty":
    assert screener["rows"] == 0, screener
    assert screener["total"] == 0, screener
    assert screener["error"] is None, screener
elif check == "error":
    assert screener["error"] and "500" in screener["error"], screener
elif check == "histogram":
    # A failed histogram never removes the rows that already arrived.
    assert screener["rows"] == 2, screener
    assert screener["error"] is None, screener
    distribution = screener["distribution"]
    assert distribution["error"] and "500" in distribution["error"], distribution
else:
    raise SystemExit(f"unknown check {check}")
print(f"screener {check} ok")
PY
}


assert_listing() {
  "$here/status.sh" "$UI_RUN_DIR/screener-listing.json" >/dev/null
  python3 - "$UI_RUN_DIR/screener-listing.json" <<'PY'
import json
import sys

selected = json.load(open(sys.argv[1]))["webull_listing"]["selected"]
assert selected is not None, "no listing selected"
assert selected["ticker_id"] == 916040668, selected
assert selected["exchange"] == "NYSE", selected
assert selected["symbol"] == "BRK.B", selected
print("screener activation selected the exact listing")
PY
}

assert_movers() {
  "$here/status.sh" "$UI_RUN_DIR/movers.json" >/dev/null
  python3 - "$UI_RUN_DIR/movers.json" "$1" <<'PY'
import json
import sys

movers = json.load(open(sys.argv[1]))["movers"]
check = sys.argv[2]
if check == "gainers":
    assert movers["side"] == "rise", movers
    assert movers["rows"] == 1, movers
    assert movers["error"] is None, movers
    first = movers["first_row"]
    assert first["symbol"] == "SGLY", first
    assert first["listing"] == 913254241, first
    assert first["change_ratio"] > 0, first
elif check == "losers":
    assert movers["side"] == "fall", movers
    assert movers["rows"] == 1, movers
    first = movers["first_row"]
    assert first["symbol"] == "RETO", first
    assert first["change_ratio"] < 0, first
elif check == "empty":
    assert movers["rows"] == 0, movers
    assert movers["error"] is None, movers
elif check == "error":
    assert movers["error"] and "500" in movers["error"], movers
else:
    raise SystemExit(f"unknown check {check}")
print(f"movers {check} ok")
PY
}
if ! curl -fsS "http://127.0.0.1:${PORT}/__mode/ok" >/dev/null 2>&1; then
  python3 "$here/../../tools/mock_webull.py" --port "$PORT" >"$UI_RUN_DIR/webull-mock.log" 2>&1 &
  mock_pid=$!
  for _ in $(seq 1 50); do
    if curl -fsS "http://127.0.0.1:${PORT}/__mode/ok" >/dev/null 2>&1; then
      break
    fi
    sleep 0.1
  done
fi

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
mkdir -p "$UI_CONFIG/alpa"
mode ok
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null

# Rows, match count, exact listing, and a histogram from its own request.
"$here/action.sh" dev-screener-provider webull
"$here/action.sh" dev-open-screener
"$here/wait.sh" 's["screener"]["provider"] == "webull" and s["screener"]["rows"] == 2 and not s["screener"]["loading"]' 30 >/dev/null
"$here/wait.sh" 's["screener"]["distribution"]' 15 >/dev/null
assert_status rows

# The symbol filter narrows the loaded rows and never the scan.
"$here/action.sh" dev-screener-filter BRK
"$here/wait.sh" 's["screener"]["filtered"] == [1, 2]' 10 >/dev/null
"$here/action.sh" dev-screener-filter NOPE
"$here/wait.sh" 's["screener"]["filtered"] == [0, 2]' 10 >/dev/null
"$here/action.sh" dev-screener-filter ""
"$here/wait.sh" 's["screener"]["filtered"] == [2, 2]' 10 >/dev/null
echo "screener symbol filter ok"

# Activating a result goes through the same path a click takes, and the exact
# listing the row named is what the app selected.
"$here/action.sh" dev-screener-activate 1
"$here/wait.sh" '"BRK" in s["chart"]["symbol"]' 20 >/dev/null
assert_listing

# A scan that is still running cannot replace the result of the provider chosen
# after it.
mode slow
clear_cache
"$here/action.sh" dev-screener-run
sleep 0.3
"$here/action.sh" dev-screener-provider local
"$here/action.sh" dev-screener-run
"$here/wait.sh" 's["screener"]["provider"] == "local" and not s["screener"]["loading"]' 60 >/dev/null
# The Webull answer lands after this point; it must be dropped.
sleep 2.5
"$here/status.sh" "$UI_RUN_DIR/screener-switch.json" >/dev/null
python3 - "$UI_RUN_DIR/screener-switch.json" <<'PY'
import json
import sys

screener = json.load(open(sys.argv[1]))["screener"]
assert screener["provider"] == "local", screener
assert screener["total"] != 2, screener
print("late Webull rows cannot replace the chosen provider")
PY

# Back to the fixture provider for the remaining checks.
mode ok
clear_cache
"$here/action.sh" dev-screener-provider webull
"$here/action.sh" dev-screener-run
"$here/wait.sh" 's["screener"]["provider"] == "webull" and s["screener"]["rows"] == 2 and not s["screener"]["loading"]' 30 >/dev/null

# An empty answer is a result, not an error.
mode empty
clear_cache
"$here/action.sh" dev-screener-run
"$here/wait.sh" 's["screener"]["rows"] == 0 and not s["screener"]["loading"]' 20 >/dev/null
assert_status empty

# A provider failure is reported and the panel stays usable.
mode error
clear_cache
"$here/action.sh" dev-screener-run
"$here/wait.sh" 's["screener"]["error"] and not s["screener"]["loading"]' 20 >/dev/null
assert_status error

# A failed histogram leaves rows on screen and names the failure.
mode distr_error
clear_cache
"$here/action.sh" dev-screener-run
"$here/wait.sh" 's["screener"]["rows"] == 2 and s["screener"]["distribution"] and not s["screener"]["loading"]' 20 >/dev/null
assert_status histogram



# The Movers tab reads the daily ranking from the same fixture server.
mode ok
clear_cache
"$here/action.sh" dev-open-movers
"$here/wait.sh" 's["movers"]["rows"] == 1 and not s["movers"]["loading"]' 30 >/dev/null
assert_movers gainers

"$here/action.sh" dev-movers-side losers
"$here/wait.sh" 's["movers"]["side"] == "fall" and s["movers"]["rows"] == 1 and not s["movers"]["loading"]' 30 >/dev/null
assert_movers losers

# A ranking answer that arrives after the side changed is dropped.
mode slow_rise
clear_cache
"$here/action.sh" dev-movers-side gainers
sleep 0.3
"$here/action.sh" dev-movers-side losers
"$here/wait.sh" 's["movers"]["side"] == "fall" and s["movers"]["rows"] == 1 and not s["movers"]["loading"]' 25 >/dev/null
sleep 2.2
assert_movers losers

# An empty ranking is a view with no rows, not an error.
mode empty
clear_cache
"$here/action.sh" dev-movers-refresh
"$here/wait.sh" 's["movers"]["rows"] == 0 and not s["movers"]["loading"]' 20 >/dev/null
assert_movers empty

# A failed ranking is reported, and the previous rows are kept.
mode error
clear_cache
"$here/action.sh" dev-movers-refresh
"$here/wait.sh" 's["movers"]["error"] and not s["movers"]["loading"]' 20 >/dev/null
assert_movers error

assert_watchlist() {
  "$here/status.sh" "$UI_RUN_DIR/calendar.json" >/dev/null
  python3 - "$UI_RUN_DIR/calendar.json" "$1" <<'PY'
import json
import sys

calendar = json.load(open(sys.argv[1]))["calendar"]
watch = calendar["watchlist"]
painted = calendar["painted"]["watchlist"]
check = sys.argv[2]
if check == "empty":
    assert calendar["rows"] == 0, calendar
    assert painted == 0, calendar
elif check == "arrived":
    assert calendar["rows"] >= 1, calendar
    # The tab itself drew the rows, which only a repaint can do.
    assert painted == calendar["rows"], calendar
    first = calendar["first"]
    assert first["kind"] == "Earnings", first
    assert first["stale"] is False, first
    assert watch["earnings_error"] is None, watch
elif check == "removed":
    # The symbol removed while the request was in flight is filtered out of
    # what the tab renders.
    assert watch["dividends"] == 7, watch
    assert calendar["first"]["symbol"] != "AAPL", calendar["first"]
elif check == "split":
    # A failed split pass costs splits only: dividends keep working, and they
    # are what the reminder path reads.
    assert watch["split_error"] is not None, watch
    assert watch["dividends"] >= 1, watch
    assert watch["splits"] == 0, watch
    assert watch["dividends_error"] is None, watch
else:
    raise SystemExit(f"unknown check {check}")
print(f"watchlist calendar {check} ok")
PY
}

assert_us() {
  "$here/status.sh" "$UI_RUN_DIR/calendar.json" >/dev/null
  python3 - "$UI_RUN_DIR/calendar.json" "$1" <<'PY'
import json
import sys

calendar = json.load(open(sys.argv[1]))["calendar"]
us = calendar["us"]
check = sys.argv[2]
if check == "first_window":
    assert us["rows"] == 3, us
    # Two pages of rows plus the empty page that ended the read.
    assert us["pages"] == 3, us
    assert us["complete"] is True, us
    assert us["stop"] is None, us
    assert us["loading"] is False, us
    assert us["error"] is None, us
    # The U.S. list drew the window it read.
    assert calendar["painted"]["us"] == 3, calendar["painted"]
    # The pressed button is the view on screen, read from the widgets.
    toggles = calendar["toggles"]
    assert toggles["us"] is True, toggles
    assert toggles["watchlist"] is False, toggles
    assert toggles["splits"] is False, toggles
    first = us["first"]
    assert first["symbol"] == "AAPL", first
    assert first["exchange"] == "NASDAQ", first
    assert first["quarter"] == "FY2027 Q1", first
    assert first["listing"] > 0, first
    assert first["source"] == "Webull guest calendar", first
elif check == "full_pages":
    assert us["rows"] == 4, us
    assert us["pages"] == 3, us
    assert us["complete"] is True, us
elif check == "duplicates":
    assert us["rows"] == 2, us
    assert us["pages"] == 2, us
    # A repeated page is not an end: the window is short and says why.
    assert us["complete"] is False, us
    assert "repeated" in us["stop"], us
elif check == "capped":
    # Two fresh rows per page, a full page every time, so only the cap can end
    # this read.
    assert us["rows"] == 120, us
    assert us["pages"] == 60, us
    assert us["complete"] is False, us
    assert "cap" in us["stop"], us
elif check == "partial":
    # Page one is kept, the window says a later page failed, and the read did
    # not turn into a whole-window error.
    assert us["rows"] == 2, us
    assert us["pages"] == 2, us
    assert us["complete"] is False, us
    assert "failed" in us["stop"], us
    assert us["error"] is None, us
    assert us["loading"] is False, us
elif check == "failed":
    # A first page that fails is an error, and the previous window stays.
    assert us["error"] is not None, us
    assert us["rows"] == 2, us
    assert us["loading"] is False, us
elif check == "range":
    assert us["rows"] == 1, us
    assert us["complete"] is True, us
    first = us["first"]
    assert first["tentative"] is True, first
    assert first["range_end"] is not None, first
elif check == "wide_window":
    assert us["range_days"] == 30, us
    assert us["rows"] == 4, us
    assert us["error"] is None, us
elif check == "unreadable":
    # Rows arrived and none could be attributed: that is not the end of the feed.
    assert us["rows"] == 2, us
    assert us["complete"] is False, us
    assert "could not be read" in us["stop"], us
elif check == "skipped":
    # Usable rows are kept, and the unusable one is counted, not hidden.
    assert us["rows"] == 2, us
    assert us["skipped"] == 1, us
    assert us["complete"] is True, us
elif check == "watchlist_kept":
    # The answer landed, but the tab is still the view chosen while it read.
    assert us["rows"] == 4, us
    assert us["view"] == "watchlist", us
    assert calendar["painted"]["view"] == "watchlist", calendar["painted"]
    toggles = calendar["toggles"]
    assert toggles["watchlist"] is True, toggles
    assert toggles["us"] is False, toggles
else:
    raise SystemExit(f"unknown check {check}")
print(f"u.s. calendar {check} ok")
PY
}

assert_dividends() {
  "$here/status.sh" "$UI_RUN_DIR/calendar.json" >/dev/null
  python3 - "$UI_RUN_DIR/calendar.json" "$1" "${2:-}" <<'PY'
import datetime
import json
import sys

calendar = json.load(open(sys.argv[1]))["calendar"]
dividends = calendar["dividends"]
check = sys.argv[2]
previous = sys.argv[3]
date = datetime.date.fromisoformat(dividends["date"]) if dividends["date"] else None
# The fixture gives consecutive days different row counts, so the count proves
# which date's answer is on screen.
expected = None if date is None else (4 if date.day % 2 == 0 else 3)
if check == "first_window":
    assert dividends["rows"] == expected, dividends
    assert dividends["pages"] == 2, dividends
    assert dividends["complete"] is True, dividends
    assert dividends["stop"] is None, dividends
    assert dividends["error"] is None, dividends
    first = dividends["first"]
    assert first["symbol"] == "GE", first
    assert first["exchange"] == "NYSE", first
    assert first["amount"] == "0.47 USD", first
    assert first["pay_date"] == "2027-01-25", first
    assert first["id"], first
    assert calendar["painted"]["dividends"] == dividends["rows"], calendar["painted"]
    toggles = calendar["toggles"]
    assert toggles["dividends"] is True, toggles
    assert toggles["watchlist"] is False, toggles
elif check == "empty":
    assert dividends["rows"] == 0, dividends
    assert dividends["complete"] is True, dividends
    assert calendar["painted"]["dividends"] == 0, calendar["painted"]
elif check == "duplicates":
    assert dividends["rows"] == expected, dividends
    assert dividends["complete"] is False, dividends
    assert "repeated" in dividends["stop"], dividends
elif check == "partial":
    # Page one is kept and the failed page is named.
    assert dividends["rows"] == expected, dividends
    assert dividends["error"] is None, dividends
    assert "failed" in dividends["stop"], dividends
elif check == "skipped":
    assert dividends["rows"] == expected, dividends
    assert dividends["skipped"] == 1, dividends
    assert dividends["complete"] is True, dividends
elif check == "unreadable":
    # Page one stands, the unreadable page's rows are counted, and the read
    # does not pretend the feed ended.
    assert dividends["rows"] == expected, dividends
    assert dividends["skipped"] == 2, dividends
    assert dividends["complete"] is False, dividends
    assert "could not be read" in dividends["stop"], dividends
elif check == "failed":
    assert dividends["error"] is not None, dividends
    assert dividends["loading"] is False, dividends
elif check == "late":
    # The newer day's answer is the one shown, and the old date is gone.
    assert dividends["offset"] == 1, dividends
    assert date.isoformat() != previous, (date, previous)
    assert dividends["rows"] == expected, dividends
    assert dividends["error"] is None, dividends
else:
    raise SystemExit(f"unknown check {check}")
print(f"u.s. dividends {check} ok")
PY
}

assert_splits() {
  "$here/status.sh" "$UI_RUN_DIR/calendar.json" >/dev/null
  python3 - "$UI_RUN_DIR/calendar.json" "$1" <<'PY'
import json
import sys

calendar = json.load(open(sys.argv[1]))["calendar"]
splits = calendar["splits"]
check = sys.argv[2]
if check == "first_window":
    assert splits["rows"] == 2, splits
    assert splits["pages"] == 2, splits
    assert splits["complete"] is True, splits
    assert splits["stop"] is None, splits
    assert splits["error"] is None, splits
    first = splits["first"]
    assert first["symbol"] == "ADBT", first
    assert first["exchange"] == "NASDAQ", first
    assert first["ratio"] == "1 for 100", first
    assert first["listing"] > 0, first
    assert first["source"] == "Webull guest calendar", first
    # The split list drew the window it read, and its button is pressed.
    assert calendar["painted"]["splits"] == 2, calendar["painted"]
    toggles = calendar["toggles"]
    assert toggles["splits"] is True, toggles
    assert toggles["us"] is False, toggles
elif check == "duplicates":
    assert splits["rows"] == 2, splits
    assert splits["pages"] == 2, splits
    assert splits["complete"] is False, splits
    assert "repeated" in splits["stop"], splits
elif check == "partial":
    # Page one is kept; the failed page is named, not turned into an error.
    assert splits["rows"] == 2, splits
    assert splits["error"] is None, splits
    assert "failed" in splits["stop"], splits
elif check == "no_ratio":
    assert splits["rows"] == 1, splits
    assert splits["first"]["ratio"] == "ratio n/a", splits
elif check == "wide":
    assert splits["range_days"] == 14, splits
    assert splits["rows"] == 3, splits
    assert splits["error"] is None, splits
else:
    raise SystemExit(f"unknown check {check}")
print(f"u.s. splits {check} ok")
PY
}

# Both watchlist feeds are slow here: an open tab starts empty and fills when
# the answers land, without a second refresh and without polling.
mode slow_watch
clear_cache
"$here/action.sh" dev-open-calendar
# Both feeds start over from empty, so what fills the tab is this answer.
"$here/action.sh" dev-calendar-clear
sleep 0.4
assert_watchlist empty
"$here/wait.sh" 's["calendar"]["rows"] >= 1 and not s["calendar"]["watchlist"]["loading"]' 40 >/dev/null
assert_watchlist arrived

# A symbol removed while the request is in flight never reaches the tab.
watchlist_backup="$UI_RUN_DIR/config-backup"
rm -rf "$watchlist_backup"
cp -a "$UI_CONFIG/alpa" "$watchlist_backup"
mode slow_watch
clear_cache
"$here/action.sh" dev-calendar-refresh
sleep 0.3
"$here/action.sh" dev-watch-remove AAPL
"$here/wait.sh" 's["calendar"]["rows"] > 0 and not s["calendar"]["watchlist"]["loading"]' 40 >/dev/null
assert_watchlist removed

# A failed split pass must not cost the dividend dates.
mode split_error
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["watchlist"]["split_error"] and not s["calendar"]["watchlist"]["loading"]' 40 >/dev/null
assert_watchlist split

# The U.S. window is read on demand, one page short of the first one.
mode ok
clear_cache
"$here/action.sh" dev-calendar-view us
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 3 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us first_window

# The same filter narrows the U.S. earnings rows, without re-reading them.
"$here/action.sh" dev-calendar-filter BRK
sleep 0.4
"$here/status.sh" "$UI_RUN_DIR/calendar-filter.json" >/dev/null
python3 - "$UI_RUN_DIR/calendar-filter.json" <<'PY'
import json
import sys

calendar = json.load(open(sys.argv[1]))["calendar"]
us = calendar["us"]
assert us["filter"] == "BRK", us
assert us["rows"] == 3, us
assert calendar["painted"]["us"] == 1, calendar["painted"]
print("u.s. earnings symbol filter ok")
PY
"$here/action.sh" dev-calendar-filter ""
"$here/wait.sh" 's["calendar"]["painted"]["us"] == 3' 10 >/dev/null

# A full second page is read until an empty page ends the window.
mode us_full
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 4 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us full_pages

# A repeated page ends the read and never duplicates a listing.
mode us_dup
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["pages"] == 2 and s["calendar"]["us"]["rows"] == 2 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us duplicates

# Hitting the page cap is reported as incomplete, not as a complete window.
mode us_capped
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["pages"] == 60 and not s["calendar"]["us"]["loading"]' 150 >/dev/null
assert_us capped

# A provider window reads as a tentative range, never as one confirmed day.
mode us_range
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 1 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us range

# A failed later page keeps what page one read and says so.
mode us_partial
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["stop"] and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us partial

# A failed first page is an error, and the window already held stays visible.
mode us_error
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["error"] and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us failed

# A slow answer for the old window cannot replace the window chosen after it.
mode slow_wide
clear_cache
"$here/action.sh" dev-calendar-range 7
sleep 0.2
mode ok
"$here/action.sh" dev-calendar-range 30
"$here/wait.sh" 's["calendar"]["us"]["range_days"] == 30 and s["calendar"]["us"]["rows"] == 4 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
# Past the slow answer's arrival: the newer window is still the one shown.
sleep 3
assert_us wide_window

# A page the provider fills with unusable rows is not the end of the feed.
mode us_unreadable
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 2 and s["calendar"]["us"]["stop"] and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us unreadable

# Usable rows are kept and the unusable one is counted.
mode us_skipped
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 2 and s["calendar"]["us"]["complete"] and not s["calendar"]["us"]["loading"]' 40 >/dev/null
assert_us skipped

# The U.S. split window is read on demand from the corporate-action route.
mode ok
clear_cache
"$here/action.sh" dev-calendar-view splits
"$here/wait.sh" 's["calendar"]["splits"]["rows"] == 2 and not s["calendar"]["splits"]["loading"]' 40 >/dev/null
assert_splits first_window

# A repeated split page ends the read and never duplicates a listing.
mode split_dup
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["splits"]["pages"] == 2 and s["calendar"]["splits"]["rows"] == 2 and not s["calendar"]["splits"]["loading"]' 40 >/dev/null
assert_splits duplicates

# A failed later split page keeps page one and says which page failed.
mode split_partial
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["splits"]["stop"] and not s["calendar"]["splits"]["loading"]' 40 >/dev/null
assert_splits partial

# A split with no ratio says so instead of guessing one.
mode split_no_ratio
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["splits"]["rows"] == 1 and not s["calendar"]["splits"]["loading"]' 40 >/dev/null
assert_splits no_ratio

# A slow answer for the old split window cannot replace the wider one.
mode split_slow
clear_cache
"$here/action.sh" dev-calendar-range 7
sleep 0.2
mode ok
"$here/action.sh" dev-calendar-range 14
"$here/wait.sh" 's["calendar"]["splits"]["range_days"] == 14 and s["calendar"]["splits"]["rows"] == 3 and not s["calendar"]["splits"]["loading"]' 40 >/dev/null
sleep 2.5
assert_splits wide

# The U.S. dividend view reads one ex-date with a page budget of its own.
mode ok
clear_cache
"$here/action.sh" dev-calendar-view dividends
"$here/wait.sh" 's["calendar"]["dividends"]["rows"] > 0 and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends first_window
first_dividend_date=$(
  python3 -c "import json,sys;print(json.load(open(sys.argv[1]))['calendar']['dividends']['date'])" \
    "$UI_RUN_DIR/calendar.json"
)

# A date with no distributions is a view with no rows, not an error.
mode div_empty
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["complete"] and not s["calendar"]["dividends"]["loading"] and s["calendar"]["dividends"]["date"]' 40 >/dev/null
assert_dividends empty

# A repeated dividend page ends the read and never duplicates a distribution.
mode div_dup
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["stop"] and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends duplicates

# A failed later dividend page keeps page one and names the failure.
mode div_partial
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["stop"] and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends partial

# A row without a distribution id is counted, not silently dropped.
mode div_skipped
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["skipped"] == 1 and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends skipped

# A page with rows and no readable one keeps page one and counts them.
mode div_unreadable
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["stop"] and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends unreadable

# A first page that fails is an error, and the rows already held stay.
mode div_error
clear_cache
"$here/action.sh" dev-calendar-refresh
"$here/wait.sh" 's["calendar"]["dividends"]["error"] and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
assert_dividends failed

# A slow answer for the old date cannot replace the date chosen after it.
mode div_slow
clear_cache
"$here/action.sh" dev-calendar-day 0
sleep 0.3
mode ok
"$here/action.sh" dev-calendar-day 1
"$here/wait.sh" 's["calendar"]["dividends"]["offset"] == 1 and s["calendar"]["dividends"]["rows"] > 0 and not s["calendar"]["dividends"]["loading"]' 40 >/dev/null
sleep 2.5
assert_dividends late "$first_dividend_date"

# Switching back from a U.S. read to Watchlist stays on Watchlist.
mode slow_wide
clear_cache
"$here/action.sh" dev-calendar-view us
"$here/action.sh" dev-calendar-range 14
sleep 0.3
"$here/action.sh" dev-calendar-view watchlist
"$here/wait.sh" 's["calendar"]["us"]["rows"] == 4 and not s["calendar"]["us"]["loading"]' 40 >/dev/null
sleep 1
assert_us watchlist_kept

echo "Webull screener, movers, and calendar UI smoke test passed."
