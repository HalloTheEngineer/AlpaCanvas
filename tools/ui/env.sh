#!/usr/bin/env bash
# Shared environment for the AlpaCanvas UI harness. Source this file.
UI_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
UI_RUN_DIR="${UI_RUN_DIR:-${TMPDIR:-/tmp}/opencode/alpacanvas-ui}"
UI_CONFIG="${UI_RUN_DIR}/config"
UI_CACHE="${UI_RUN_DIR}/cache"
UI_DISPLAY="${UI_DISPLAY:-:99}"
UI_SCREEN="${UI_SCREEN:-1600x1000x24}"
UI_BIN="${UI_BIN:-$UI_ROOT/target/debug/alpa}"
UI_BUS="${UI_RUN_DIR}/bus"
UI_FEED_PORT="${UI_FEED_PORT:-8899}"

export DISPLAY="$UI_DISPLAY"
export DBUS_SESSION_BUS_ADDRESS="unix:path=${UI_BUS}"
export XDG_CONFIG_HOME="$UI_CONFIG"
export XDG_CACHE_HOME="$UI_CACHE"
export ALPA_RESEARCH_DIR="${ALPA_RESEARCH_DIR:-$UI_RUN_DIR/research}"
export ALPA_RESEARCH_HISTORY="${ALPA_RESEARCH_HISTORY:-off}"
export ALPA_WEBULL="${ALPA_WEBULL:-off}"
export GSK_RENDERER="${GSK_RENDERER:-cairo}"
export GDK_BACKEND=x11
export ALPA_DEV_ACTIONS="${ALPA_DEV_ACTIONS:-1}"
export ALPACA_API_KEY=PKMOCK
export ALPACA_SECRET_KEY=SKMOCK
export ALPACA_BASE_URL=http://127.0.0.1:8765
export ALPACA_DATA_URL=http://127.0.0.1:8765
export ALPACA_STREAM_URL="${ALPACA_STREAM_URL:-ws://127.0.0.1:8766}"
export ALPA_SECRET_BACKEND=file

export UI_ACTION_DEST=markets.alphacanvas.AlpaCanvas
export UI_ACTION_PATH=/markets/alphacanvas/AlpaCanvas
