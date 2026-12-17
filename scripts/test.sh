#!/usr/bin/env bash
# Run tests through nextest when it is installed, otherwise cargo test.
# Usage: scripts/test.sh [-p crate] [filter]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [ "$#" -eq 0 ]; then
  echo "usage: scripts/test.sh [-p crate] [filter]" >&2
  exit 2
fi

nextest="${CARGO_NEXTEST:-}"
if [ -z "$nextest" ]; then
  if command -v cargo-nextest >/dev/null 2>&1; then
    nextest="$(command -v cargo-nextest)"
  elif [ -x "$HOME/.cargo/bin/cargo-nextest" ]; then
    nextest="$HOME/.cargo/bin/cargo-nextest"
  fi
fi
if [ -n "$nextest" ]; then
  "$nextest" ntr --locked "$@"
else
  cargo test --locked "$@"
fi
