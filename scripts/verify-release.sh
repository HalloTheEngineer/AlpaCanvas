#!/usr/bin/env bash
# Download, verify, and test-install a published release.
# Usage: scripts/verify-release.sh X.Y.Z [--install]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="${1:?usage: verify-release.sh X.Y.Z [--install]}"
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cd "$tmp"
gh release download "v$version" --repo "$repo"
sha256sum -c "alpacanvas-$version-x86_64-linux.tar.gz.sha256"
tar -xzf "alpacanvas-$version-x86_64-linux.tar.gz"
PREFIX="$tmp/prefix" ./alpacanvas/install.sh >/dev/null
reported=$("$tmp/prefix/bin/alpa" --version)
if [ "$reported" != "alpa $version" ]; then
  echo "expected 'alpa $version', got '$reported'" >&2
  exit 1
fi

if [ "${2:-}" = "--install" ]; then
  ./alpacanvas/install.sh >/dev/null
  echo "installed $("$HOME/.local/bin/alpa" --version) to ~/.local"
else
  echo "$reported verified from a clean prefix"
fi
