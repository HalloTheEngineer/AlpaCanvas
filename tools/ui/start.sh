#!/usr/bin/env bash
# Start Xvfb, a session bus, the mock Alpaca server, the local feed server, and
# the GUI with an isolated config. Usage: tools/ui/start.sh [--reset]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

if [ "${1:-}" = "--reset" ]; then
  "$here/stop.sh" || true
  rm -rf "$UI_CONFIG" "$UI_CACHE" "$UI_RUN_DIR/research"
fi

mkdir -p "$UI_RUN_DIR" "$UI_CONFIG" "$UI_CACHE"

if ! xdpyinfo -display "$DISPLAY" >/dev/null 2>&1; then
  Xvfb "$DISPLAY" -screen 0 "$UI_SCREEN" -nolisten tcp >"$UI_RUN_DIR/xvfb.log" 2>&1 &
  echo $! > "$UI_RUN_DIR/xvfb.pid"
  for _ in $(seq 1 50); do
    xdpyinfo -display "$DISPLAY" >/dev/null 2>&1 && break
    sleep 0.1
  done
fi

if [ ! -S "${UI_BUS}" ]; then
  dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork \
    --print-address >"$UI_RUN_DIR/dbus.log"
fi

mock_ready() {
  curl -fsS "http://127.0.0.1:8765/oauth/authorize?redirect_uri=http://localhost:1/callback&state=x" >/dev/null 2>&1
}
if ! mock_ready; then
  (cd "$UI_ROOT" && exec python3 tools/mock_alpaca.py >"$UI_RUN_DIR/mock.log" 2>&1) &
  echo $! > "$UI_RUN_DIR/mock.pid"
  ready=0
  for _ in $(seq 1 50); do
    if mock_ready; then
      ready=1
      break
    fi
    sleep 0.2
  done
  if [ "$ready" -ne 1 ]; then
    echo "mock Alpaca server did not start" >&2
    tail -20 "$UI_RUN_DIR/mock.log" >&2 || true
    exit 1
  fi
fi

if ! curl -fsS "http://127.0.0.1:$UI_FEED_PORT/feed.xml" >/dev/null 2>&1; then
  python3 -m http.server "$UI_FEED_PORT" --directory "$UI_ROOT/tools/fixtures/news" \
    >"$UI_RUN_DIR/feed.log" 2>&1 &
  echo $! > "$UI_RUN_DIR/feed.pid"
  ready=0
  for _ in $(seq 1 50); do
    if curl -fsS "http://127.0.0.1:$UI_FEED_PORT/feed.xml" >/dev/null 2>&1; then
      ready=1
      break
    fi
    sleep 0.1
  done
  if [ "$ready" -ne 1 ]; then
    echo "fixture server did not start on port $UI_FEED_PORT" >&2
    tail -20 "$UI_RUN_DIR/feed.log" >&2 || true
    exit 1
  fi
fi

if [ ! -f "$UI_CONFIG/alpa/ui.toml" ]; then
  mkdir -p "$UI_CONFIG/alpa"
  if [ "${UI_NEWS_SOURCES:-all}" = "local" ]; then
    alpaca=false
    tradingview=false
    rss=true
  else
    alpaca=true
    tradingview=true
    rss=true
  fi
  cat > "$UI_CONFIG/alpa/ui.toml" <<EOF
[[news.feeds]]
id = "local"
title = "Local feed"
url = "http://127.0.0.1:$UI_FEED_PORT/feed.xml"
enabled = true

[news.sources]
alpaca = $alpaca
tradingview = $tradingview
rss = $rss
EOF
fi

if [ ! -x "$UI_BIN" ]; then
  echo "missing $UI_BIN; run: cargo build -p alpa" >&2
  exit 1
fi

if ! pgrep -f "$UI_BIN gui" >/dev/null 2>&1; then
  cd "$UI_ROOT"
  nohup "$UI_BIN" gui >"$UI_RUN_DIR/app.log" 2>&1 &
  echo $! > "$UI_RUN_DIR/app.pid"
  cd - >/dev/null
fi

for _ in $(seq 1 150); do
  if gdbus call --session --dest org.freedesktop.DBus \
    --object-path /org/freedesktop/DBus \
    --method org.freedesktop.DBus.NameHasOwner "$UI_ACTION_DEST" 2>/dev/null | grep -q true; then
    echo "AlpaCanvas UI ready on $DISPLAY (run dir: $UI_RUN_DIR)"
    exit 0
  fi
  sleep 0.2
done

echo "app did not register on D-Bus; see $UI_RUN_DIR/app.log" >&2
tail -20 "$UI_RUN_DIR/app.log" >&2 || true
exit 1
