#!/usr/bin/env bash
set -euo pipefail

RUN_SERVER=true
FIX_FMT=false

for arg in "$@"; do
  case "$arg" in
    --check-only) RUN_SERVER=false ;;
    --fix) FIX_FMT=true ;;
    -h|--help)
      echo "Usage: $0 [--fix] [--check-only]"
      echo "  --fix         Run 'cargo fmt' before checks"
      echo "  --check-only  Run checks/tests only without starting 'cargo run'"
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
