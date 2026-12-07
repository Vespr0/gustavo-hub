#!/usr/bin/env bash
set -euo pipefail

RUN_SERVER=false
FIX_FMT=false

for arg in "$@"; do
  case "$arg" in
    --run) RUN_SERVER=true ;;
    --fix) FIX_FMT=true ;;
    -h|--help)
      echo "Usage: $0 [--fix] [--run]"
      echo "  --fix   Run 'cargo fmt' before checks"
      echo "  --run   Start local dev server ('cargo run') after checks pass"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

if [ "$FIX_FMT" = true ]; then
  echo "==> Formatting code (cargo fmt)..."
  cargo fmt
fi

echo "==> Checking formatting..."
cargo fmt --check

echo "==> Running clippy..."
cargo clippy --all-targets -- -D warnings

echo "==> Running tests..."
cargo test

echo "==> All local checks passed."

if [ "$RUN_SERVER" = true ]; then
  echo "==> Starting gustavo-hub..."
  exec cargo run
fi
