#!/usr/bin/env bash
# Show target size and optionally wipe stale build artifacts.
# Usage: scripts/prune-target.sh [--apply]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
target="${CARGO_TARGET_DIR:-$root/target}"

if [ ! -d "$target" ]; then
  echo "no target directory at $target"
  exit 0
fi

echo "target: $target"
du -h --max-depth=1 "$target" 2>/dev/null | sort -h | tail -8

if [ "${1:-}" != "--apply" ]; then
  echo
  echo "dry run; pass --apply to run cargo clean and reclaim the space."
  exit 0
fi

cargo clean --manifest-path "$root/Cargo.toml"
echo "target cleaned."
