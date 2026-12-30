#!/usr/bin/env bash
# Ratchet on parent-module glob imports in the GUI crate: no new ones, and the allowlist
# must not go stale. Test modules are exempt: importing the parent harness is
# the point there.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
allow="$root/scripts/glob-import-allowlist.txt"
current="$(mktemp)"
listed="$(mktemp)"
trap 'rm -f "$current" "$listed"' EXIT

grep -rl --include='*.rs' -E '^use (super|crate|self)::[^;]*\*;' "$root/apps/alpaca/src/gui" \
    | grep -v -e '/tests/' -e '/tests\.rs$' \
    | sed "s|^$root/||" | sort > "$current" || true
grep -v '^#' "$allow" | grep -v '^$' | sort > "$listed" || true

if ! diff -q "$listed" "$current" > /dev/null; then
    echo 'Glob-import allowlist is out of date:' >&2
    diff -u "$listed" "$current" | tail -n +3 >&2 || true
    echo 'Import the names the file uses, or update scripts/glob-import-allowlist.txt.' >&2
    exit 1
fi
count="$(wc -l < "$current")"
echo "Glob-import check passed ($count files still to clean)."
