#!/usr/bin/env bash
# Offline checks for watchlist column configuration: hiding and showing
# columns, reordering, the header menu, the metric columns, and persistence
# across a restart.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

stop_and_wait() {
  # Avoid terminating the app during its delayed, non-atomic config write.
  sleep 1.2
  "$here/stop.sh" >/dev/null 2>&1 || true
}

status_field() {
  "$here/status.sh" "$UI_RUN_DIR/columns.json" >/dev/null
  python3 - "$UI_RUN_DIR/columns.json" "$1" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_columns"]
print(json.dumps(state[sys.argv[2]]))
PY
}

assert_columns() {
  local header="$1" row="$2" label="$3"
  local actual_header actual_row
  actual_header="$(status_field header)"
  actual_row="$(status_field row)"
  python3 - "$actual_header" "$actual_row" "$header" "$row" "$label" <<'PY'
import json
import sys

header, row, want_header, want_row, label = sys.argv[1:]
header = json.loads(header)
row = json.loads(row)
assert header == want_header.split("|"), (label, "header", header)
assert row == want_row.split("|"), (label, "row", row)
print(f"{label}: {', '.join(header)}")
PY
}

DEFAULT_HEADER="Symbol|Last|Chg%|Ext|Next"
DEFAULT_ROW="symbol|last|change|extended|earnings"

# Press on one heading and drag to a point, using the geometry the app reports
# for the header cells. The reported issue was a pointer gesture, so it is
# replayed with real XTEST input rather than the developer reorder path.
drag_heading() {
  local from="$1" to="$2" offset="$3"
  read -r sx sy ex ey < <(python3 - "$UI_RUN_DIR/columns.json" "$from" "$to" "$offset" <<'PY'
import json
import sys

geometry = json.load(open(sys.argv[1]))["watch_columns"]["geometry"]
source, target, offset = sys.argv[2], sys.argv[3], float(sys.argv[4])
bar = geometry["bar"]
cells = {cell["key"]: cell for cell in geometry["cells"]}
start = cells[source]
end = cells.get(target, start)
print(
    round(bar["x"] + start["x"]),
    round(bar["y"] + start["y"]),
    round(bar["x"] + end["x"] + offset),
    round(bar["y"] + start["y"]),
)
PY
)
  "$here/drag.sh" "$sx" "$sy" "$ex" "$ey"
}

stop_and_wait
"$here/start.sh" --reset >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
stop_and_wait
# The drawer opens so the header and its rows are laid out.
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
text = path.read_text()
assert text.strip(), "GUI config was empty after shutdown"
assert "watch_open = false" in text, text
path.write_text(text.replace("watch_open = false", "watch_open = true", 1))
PY

"$here/start.sh" >/dev/null
"$here/wait.sh" 's["watch_drawer"]["open"] and s["watch_drawer"]["width"] > 100' 20 >/dev/null
assert_columns "$DEFAULT_HEADER" "$DEFAULT_ROW" "the built-in columns are unchanged"

# A short drag left of a middle heading keeps it where it is. It used to jump
# to the far right, because the drop target was resolved after the column had
# been removed and the column itself was therefore never found.
"$here/status.sh" "$UI_RUN_DIR/columns.json" >/dev/null
drag_heading extended extended -6
assert_columns "$DEFAULT_HEADER" "$DEFAULT_ROW" "a short drag left left the order alone"

# Dragging past the previous heading's midpoint moves exactly one place left.
"$here/status.sh" "$UI_RUN_DIR/columns.json" >/dev/null
drag_heading extended change -4
assert_columns "Symbol|Last|Ext|Chg%|Next" \
  "symbol|last|extended|change|earnings" "a real pointer drag moved the column left"

# Put the header back for the checks that follow.
"$here/action.sh" dev-watch-columns 'move=extended:earnings' >/dev/null
assert_columns "$DEFAULT_HEADER" "$DEFAULT_ROW" "the built-in order was restored"

# Hidden metric columns stay out of the table until they are asked for.
python3 - "$UI_RUN_DIR/columns.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_columns"]
assert state["hidden"] == ["volume", "average_volume", "relative_volume", "market_cap"], state
assert not state["needs_metrics"], state
PY

# Showing two columns and hiding one narrows the table to exactly that.
"$here/action.sh" dev-watch-columns 'show=volume,market_cap;hide=change' >/dev/null
assert_columns "Symbol|Last|Ext|Next|Vol|Cap" \
  "symbol|last|extended|earnings|volume|market_cap" "two columns added, one hidden"

# The metric worker fills the new cells instead of leaving em dashes.
"$here/wait.sh" 's["watch_columns"]["volume_rows"] > 0' 25 >/dev/null
echo "the volume column received values"

# A column moves to the front, and the rows follow the header.
"$here/action.sh" dev-watch-columns 'move=volume:first' >/dev/null
assert_columns "Symbol|Vol|Last|Ext|Next|Cap" \
  "symbol|volume|last|extended|earnings|market_cap" "a column moved to the front"

# Dragging left moves one place left, not to the far right.
"$here/action.sh" dev-watch-columns 'move=earnings:extended' >/dev/null
assert_columns "Symbol|Vol|Last|Next|Ext|Cap" \
  "symbol|volume|last|earnings|extended|market_cap" "a column moved left one place"

# Dropping a column on itself changes nothing.
"$here/action.sh" dev-watch-columns 'move=earnings:earnings' >/dev/null
assert_columns "Symbol|Vol|Last|Next|Ext|Cap" \
  "symbol|volume|last|earnings|extended|market_cap" "dropping a column on itself did nothing"

# A change with one unknown operation is refused as a whole: the valid part
# before it must not be applied.
"$here/action.sh" dev-watch-columns 'hide=change;bogus=1' >/dev/null
assert_columns "Symbol|Vol|Last|Next|Ext|Cap" \
  "symbol|volume|last|earnings|extended|market_cap" "a refused change left the table alone"

# The order and the hidden set are saved, not just applied.
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import sys
import tomllib

with open(sys.argv[1], "rb") as stream:
    columns = tomllib.load(stream)["watch_columns"]
assert columns["order"][0] == "volume", columns
assert "change" in columns["hidden"], columns
assert "volume" not in columns["hidden"], columns
PY
echo "column order and visibility were saved"

# A restart restores the configured table.
stop_and_wait
"$here/start.sh" >/dev/null
"$here/wait.sh" 's["watch_drawer"]["open"] and s["watch_drawer"]["width"] > 100' 20 >/dev/null
assert_columns "Symbol|Vol|Last|Next|Ext|Cap" \
  "symbol|volume|last|earnings|extended|market_cap" "the table survived a restart"

# The header menu opens on the header and closes again.
"$here/action.sh" dev-watch-columns-menu volume >/dev/null
"$here/wait.sh" 's["watch_columns"]["menu"]' 5 >/dev/null
echo "the header menu opened"
"$here/action.sh" dev-watch-columns-menu-close >/dev/null
"$here/wait.sh" 'not s["watch_columns"]["menu"]' 5 >/dev/null
echo "the header menu closed"

# Reset restores the built-in five columns.
"$here/action.sh" dev-watch-columns reset >/dev/null
assert_columns "$DEFAULT_HEADER" "$DEFAULT_ROW" "reset restored the built-in columns"

echo "Watchlist column smoke test passed."
