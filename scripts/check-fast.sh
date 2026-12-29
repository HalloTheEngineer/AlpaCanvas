#!/usr/bin/env bash
# Quick local gate: formatting, type checking, feature gating, and tests.
# The full release gate lives in scripts/check.sh.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

echo "==> Format"
cargo fmt --all -- --check

echo "==> Check"
cargo check --workspace --all-targets --locked

echo "==> Headless check"
cargo check -p alpa --no-default-features --locked

echo "==> Tests"
nextest="${CARGO_NEXTEST:-}"
if [ -z "$nextest" ]; then
  if command -v cargo-nextest >/dev/null 2>&1; then
    nextest="$(command -v cargo-nextest)"
  elif [ -x "$HOME/.cargo/bin/cargo-nextest" ]; then
    nextest="$HOME/.cargo/bin/cargo-nextest"
  fi
fi
if [ -n "$nextest" ]; then
  "$nextest" ntr --workspace --all-targets --locked "$@"
else
  cargo test --workspace --all-targets --locked "$@"
fi

echo "==> File sizes"
scripts/check-file-size.sh 800

echo "==> Imports"
scripts/check-glob-imports.sh

echo "Fast checks passed."
