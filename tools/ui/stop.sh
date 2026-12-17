#!/usr/bin/env bash
# Stop the processes started by tools/ui/start.sh.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

for name in app feed mock; do
  pid_file="$UI_RUN_DIR/$name.pid"
  if [ -f "$pid_file" ]; then
    kill "$(cat "$pid_file")" 2>/dev/null || true
    rm -f "$pid_file"
  fi
done

pkill -f "dbus-daemon --session --address=unix:path=$UI_BUS" 2>/dev/null || true
rm -f "$UI_BUS"

pid_file="$UI_RUN_DIR/xvfb.pid"
if [ -f "$pid_file" ]; then
  kill "$(cat "$pid_file")" 2>/dev/null || true
  rm -f "$pid_file"
  rm -f "/tmp/.X${DISPLAY#:}-lock"
fi
