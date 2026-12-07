#!/usr/bin/env bash
set -euo pipefail

TAG=""
SKIP_CHECKS=false

while [ "$#" -gt 0 ]; do
  case "$1" in
    --tag)
      TAG="${2:-}"
      if [ -z "$TAG" ]; then
        echo "Error: --tag requires a value (e.g. v0.1.1)" >&2
        exit 1
      fi
      shift 2
      ;;
    --skip-checks)
      SKIP_CHECKS=true
      shift
      ;;
    -h|--help)
      echo "Usage: $0 [--tag vX.Y.Z] [--skip-checks]"
      echo "  Runs local checks, pushes main to origin (triggering CI musl build),"
      echo "  and optionally creates & pushes a release tag."
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if [ "$SKIP_CHECKS" = false ]; then
  "$SCRIPT_DIR/develop.sh" --check-only
fi

if [ -n "$(git status --porcelain)" ]; then
  echo "Error: working tree has uncommitted changes. Commit or stash them before deploying." >&2
  exit 1
fi

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
if [ "$BRANCH" != "main" ]; then
  echo "Error: deploy must run from 'main' (currently on '$BRANCH')." >&2
  exit 1
fi

echo "==> Pushing main to origin (GitHub Actions will build gustavo-hub-linux-amd64)..."
git push origin main

if [ -n "$TAG" ]; then
  echo "==> Creating and pushing release tag $TAG..."
  git tag "$TAG"
  git push origin "$TAG"
fi

echo "==> Push complete. Track the musl build & release in GitHub Actions."
