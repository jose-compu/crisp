#!/usr/bin/env bash
# Select workspace crates touched between BASE and HEAD (default: origin/main..HEAD).
# Forces full workspace on global paths (lockfile, toolchain, CI, examples, fixtures).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

MODE=shell
GITHUB_OUTPUT_PATH=""
CLI_FORCE_FULL=false
while [[ $# -gt 0 ]]; do
  case "$1" in
    --shell) MODE=shell; shift ;;
    --json) MODE=json; shift ;;
    --github-output) GITHUB_OUTPUT_PATH="$2"; MODE=github; shift 2 ;;
    --force-full) CLI_FORCE_FULL=true; shift ;;
    -h|--help)
      head -n 14 "$0"
      exit 0
      ;;
    *) break ;;
  esac
done

BASE_REF="${1:-origin/main}"
HEAD_REF="${2:-HEAD}"

if ! git rev-parse --verify "$HEAD_REF" >/dev/null 2>&1; then
  HEAD_REF="HEAD"
fi

resolve_base() {
  local base="$1"
  if [[ "$base" == "0000000000000000000000000000000000000000" ]] || ! git rev-parse --verify "$base" >/dev/null 2>&1; then
    git rev-parse origin/main 2>/dev/null || git rev-parse main 2>/dev/null || git rev-parse HEAD~1
  else
    echo "$base"
  fi
}

BASE_SHA="$(resolve_base "$BASE_REF")"
HEAD_SHA="$(git rev-parse "$HEAD_REF")"

mapfile -t CHANGED < <(git diff --name-only "$BASE_SHA" "$HEAD_SHA" 2>/dev/null || true)

FORCE_FULL=$CLI_FORCE_FULL
global_re='^(Cargo\.toml|Cargo\.lock|rust-toolchain|\.github/|examples/|scripts/affected-crates\.sh|scripts/publish-crates\.sh)'
fixture_re='^crates/[^/]+/tests/fixtures/'

for f in "${CHANGED[@]}"; do
  [[ -z "$f" ]] && continue
  if [[ "$f" =~ $global_re ]] || [[ "$f" =~ $fixture_re ]]; then
    FORCE_FULL=true
    break
  fi
done

declare -a CRATES=()
SUITE_MODE=affected
SKIP_REASON=""

if $FORCE_FULL; then
  SUITE_MODE=full
  SKIP_REASON=force_full
elif [[ ${#CHANGED[@]} -eq 0 ]]; then
  SUITE_MODE=skip
  SKIP_REASON=no_diff
else
  for f in "${CHANGED[@]}"; do
    if [[ "$f" =~ ^crates/([^/]+)/ ]]; then
      CRATES+=("${BASH_REMATCH[1]}")
    fi
  done
  if [[ ${#CRATES[@]} -eq 0 ]]; then
    SUITE_MODE=full
    SKIP_REASON=non_crate_paths
  else
    mapfile -t CRATES < <(printf '%s\n' "${CRATES[@]}" | sort -u)
    SUITE_MODE=affected
  fi
fi

PKG_ARGS_STR=""
for c in "${CRATES[@]}"; do
  PKG_ARGS_STR+=" -p ${c}"
done
PKG_ARGS_STR="${PKG_ARGS_STR# }"
CRATE_CSV="$(IFS=,; echo "${CRATES[*]:-}")"

emit_shell() {
  printf 'SUITE_MODE=%q\n' "$SUITE_MODE"
  printf 'SKIP_REASON=%q\n' "$SKIP_REASON"
  printf 'FORCE_FULL=%q\n' "$($FORCE_FULL && echo true || echo false)"
  printf 'CRATE_CSV=%q\n' "$CRATE_CSV"
  printf 'PKG_ARGS_STR=%q\n' "$PKG_ARGS_STR"
  printf 'BASE_SHA=%q\n' "$BASE_SHA"
  printf 'HEAD_SHA=%q\n' "$HEAD_SHA"
}

emit_json() {
  python3 -c '
import json, os
crates = [c for c in os.environ.get("CRATE_CSV", "").split(",") if c]
print(json.dumps({
  "suite_mode": os.environ["SUITE_MODE"],
  "skip_reason": os.environ.get("SKIP_REASON", ""),
  "force_full": os.environ.get("FORCE_FULL") == "true",
  "crates": crates,
  "pkg_args": os.environ.get("PKG_ARGS_STR", ""),
}))
' 
}

emit_github() {
  {
    echo "suite_mode=$SUITE_MODE"
    echo "skip_reason=$SKIP_REASON"
    echo "force_full=$($FORCE_FULL && echo true || echo false)"
    echo "crate_csv=$CRATE_CSV"
    echo "pkg_args=$PKG_ARGS_STR"
    echo "base_sha=$BASE_SHA"
    echo "head_sha=$HEAD_SHA"
  } >>"$GITHUB_OUTPUT_PATH"
}

export SUITE_MODE SKIP_REASON CRATE_CSV PKG_ARGS_STR FORCE_FULL
export FORCE_FULL="$($FORCE_FULL && echo true || echo false)"

case "$MODE" in
  shell) emit_shell ;;
  json)
    CRATE_CSV="$CRATE_CSV" SUITE_MODE="$SUITE_MODE" SKIP_REASON="$SKIP_REASON" \
      FORCE_FULL="$FORCE_FULL" PKG_ARGS_STR="$PKG_ARGS_STR" emit_json
    ;;
  github) emit_github ;;
esac