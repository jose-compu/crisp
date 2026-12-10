#!/usr/bin/env bash
# Opt-in: core.hooksPath=.githooks (pre-commit fmt; pre-push affected clippy+tests).
set -euo pipefail

repo_root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo_root"

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit .githooks/pre-push scripts/affected-crates.sh

echo "Installed git hooks (core.hooksPath=.githooks)."
echo "  pre-commit: cargo fmt --all -- --check"
echo "  pre-push:   affected crates vs origin/main — clippy + nextest (see scripts/affected-crates.sh)"