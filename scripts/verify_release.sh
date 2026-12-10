#!/usr/bin/env bash
# Verify a Crisp release end-to-end (tag, GitHub Release, versions, site, crates.io).
# Usage: ./scripts/verify_release.sh vX.Y.Z [MERGE_SHA]
#
# Exit 0 when all required checks pass. crates.io may be PENDING (exit 0) when
# the publish workflow failed only due to a missing CARGO_REGISTRY_TOKEN secret.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

die() { echo "FAIL: $*" >&2; exit 1; }
ok() { echo "OK: $*"; }
warn() { echo "PENDING: $*" >&2; }
note() { echo "NOTE: $*"; }

RAW_TAG="${1:-}"
MERGE_SHA="${2:-}"
if [[ -z "$RAW_TAG" ]]; then
  echo "Usage: $0 vX.Y.Z [merge_sha]" >&2
  exit 2
fi
TAG="${RAW_TAG#v}"
TAG="v${TAG}"
VER="${TAG#v}"

http_code() {
  curl -sS -o /dev/null -w '%{http_code}' -A 'crisp-verify-release' "$1"
}

crate_version_on_registry() {
  local name="$1" ver="$2" code
  code="$(http_code "https://crates.io/api/v1/crates/${name}/${ver}")"
  [[ "$code" == "200" ]]
}

echo "=== verify_release ${TAG} ==="

# --- git tag ---
if ! git rev-parse "$TAG^{commit}" >/dev/null 2>&1; then
  die "annotated/lightweight tag $TAG not found locally (git fetch --tags origin?)"
fi
TAG_SHA="$(git rev-parse "$TAG^{commit}")"
ok "tag $TAG -> $TAG_SHA"

if [[ -n "$MERGE_SHA" && "$TAG_SHA" != "$MERGE_SHA" ]]; then
  die "tag SHA $TAG_SHA != expected merge SHA $MERGE_SHA"
fi
[[ -n "$MERGE_SHA" ]] && ok "tag matches recorded merge SHA"

# --- no floating vX / vX.Y tags (only full vX.Y.Z) ---
while IFS= read -r t; do
  [[ -z "$t" ]] && continue
  die "unexpected floating tag: $t (only vX.Y.Z release tags expected)"
done < <(git tag -l 'v[0-9]*' | grep -Ev '^v[0-9]+\.[0-9]+\.[0-9]+$' || true)
ok "no floating vX or vX.Y tags"

# --- workspace version (when run from a checkout) ---
if [[ -f Cargo.toml ]]; then
  WS="$(
    python3 - <<'PY'
import tomllib
with open("Cargo.toml", "rb") as f:
    print(tomllib.load(f)["workspace"]["package"]["version"])
PY
  )"
  if [[ "$WS" != "$VER" ]]; then
    die "Cargo.toml workspace version is $WS, expected $VER"
  fi
  ok "Cargo.toml workspace version $VER"
fi

# --- local crisp --version (optional if binary built) ---
if command -v crisp >/dev/null 2>&1; then
  CV="$(crisp --version 2>/dev/null | tr -d '\r' || true)"
  if [[ "$CV" != *"$VER"* ]]; then
    die "crisp --version '$CV' does not contain $VER"
  fi
  ok "crisp --version mentions $VER"
else
  note "crisp not on PATH; skip local --version"
fi

# --- GitHub Release ---
REPO_SLUG="${GITHUB_REPOSITORY:-}"
if [[ -z "$REPO_SLUG" ]] && command -v gh >/dev/null 2>&1; then
  REPO_SLUG="$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null || true)"
fi
if [[ -z "$REPO_SLUG" ]]; then
  REPO_SLUG="jose-compu/crisp"
fi

RELEASE_JSON=""
if command -v gh >/dev/null 2>&1; then
  RELEASE_JSON="$(gh release view "$TAG" --repo "$REPO_SLUG" --json name,tagName,body,assets 2>/dev/null || true)"
fi
if [[ -z "$RELEASE_JSON" ]]; then
  die "GitHub Release $TAG not found (gh release view)"
fi
echo "$RELEASE_JSON" | python3 -c '
import json, sys
r = json.load(sys.stdin)
tag = r.get("tagName", "")
body = r.get("body") or ""
name = r.get("name") or ""
ver = sys.argv[1]
if tag != sys.argv[2]:
    raise SystemExit(f"release tagName {tag!r} != {sys.argv[2]!r}")
if ver not in body and ver not in name:
    raise SystemExit(f"release title/body does not mention {ver}")
assets = r.get("assets") or []
print(json.dumps({"asset_count": len(assets), "names": [a["name"] for a in assets]}))
' "$VER" "$TAG" >/tmp/crisp_verify_assets.json
ASSET_COUNT="$(python3 -c 'import json; print(json.load(open("/tmp/crisp_verify_assets.json"))["asset_count"])')"
ASSET_NAMES="$(python3 -c 'import json; print(json.load(open("/tmp/crisp_verify_assets.json"))["names"])')"
ok "GitHub Release $TAG exists and names $VER ($ASSET_COUNT assets)"
BANNER_NAME="linkedin-${TAG}.png"
if echo "$ASSET_NAMES" | grep -q "$BANNER_NAME"; then
  ok "release asset $BANNER_NAME present"
else
  die "expected exactly one release asset $BANNER_NAME, got: $ASSET_NAMES"
fi
if [[ "$ASSET_COUNT" -ne 1 ]]; then
  die "expected exactly 1 release asset, got $ASSET_COUNT"
fi

# --- publish workflow + crates.io ---
CRATES_IO_OK=0
CRATES_IO_PENDING=0
if crate_version_on_registry "crisp-lang" "$VER"; then
  ok "crates.io crisp-lang@${VER}"
  CRATES_IO_OK=1
else
  note "crates.io crisp-lang@${VER} not indexed yet"
fi

PUBLISH_WF_OK=0
PUBLISH_WF_PENDING=0
if command -v gh >/dev/null 2>&1; then
  WF_ID="$(gh api "repos/${REPO_SLUG}/actions/workflows/publish-crates.yml" -q .id 2>/dev/null || true)"
  if [[ -n "$WF_ID" ]]; then
    RUNS="$(gh run list --repo "$REPO_SLUG" --workflow=publish-crates.yml --limit 30 \
      --json databaseId,conclusion,status,headSha \
      -q ".[] | select(.headSha==\"$TAG_SHA\") | \"\(.databaseId)\t\(.conclusion)\t\(.status)\"" 2>/dev/null || true)"
    if [[ -n "$RUNS" ]]; then
      RUN_ID="$(echo "$RUNS" | head -1 | cut -f1)"
      CONCLUSION="$(echo "$RUNS" | head -1 | cut -f2)"
      STATUS="$(echo "$RUNS" | head -1 | cut -f3)"
      case "$CONCLUSION" in
        success)
          ok "publish-crates workflow run $RUN_ID succeeded for $TAG_SHA"
          PUBLISH_WF_OK=1
          ;;
        failure|cancelled)
          LOG_SNIP="$(gh run view "$RUN_ID" --repo "$REPO_SLUG" --log-failed 2>/dev/null | tail -40 || true)"
          if echo "$LOG_SNIP" | grep -q "CARGO_REGISTRY_TOKEN repository secret is not configured"; then
            warn "publish-crates run $RUN_ID failed: CARGO_REGISTRY_TOKEN missing (rerun workflow_dispatch after secret is set)"
            PUBLISH_WF_PENDING=1
          else
            die "publish-crates workflow run $RUN_ID conclusion=$CONCLUSION (see Actions logs)"
          fi
          ;;
        *)
          if [[ "$STATUS" == "in_progress" || "$STATUS" == "queued" ]]; then
            warn "publish-crates workflow run $RUN_ID still $STATUS"
            PUBLISH_WF_PENDING=1
          else
            die "publish-crates workflow run $RUN_ID unexpected status=$STATUS conclusion=$CONCLUSION"
          fi
          ;;
      esac
    else
      note "no publish-crates workflow run found for tag commit $TAG_SHA"
    fi
  else
    note "workflow publish-crates.yml not found on remote (merge may not include it yet)"
  fi
else
  note "gh CLI not available; skip publish workflow status"
fi

if [[ "$CRATES_IO_OK" -eq 0 ]]; then
  if [[ "$PUBLISH_WF_OK" -eq 1 ]]; then
    warn "publish workflow succeeded but crisp-lang@${VER} not on crates.io yet (indexing delay?)"
    CRATES_IO_PENDING=1
  elif [[ "$PUBLISH_WF_PENDING" -eq 1 ]]; then
    CRATES_IO_PENDING=1
  else
    die "crisp-lang@${VER} not on crates.io and publish workflow not confirmed successful"
  fi
fi

# --- live site + llms.txt ---
SITE_CODE="$(http_code "https://crisp-lang.org/")"
[[ "$SITE_CODE" == "200" ]] || die "https://crisp-lang.org/ HTTP $SITE_CODE"
SITE_HTML="$(curl -sS -A 'crisp-verify-release' "https://crisp-lang.org/")"
if ! echo "$SITE_HTML" | grep -q "$VER"; then
  die "https://crisp-lang.org/ does not show version $VER"
fi
ok "live site index mentions $VER"

LLMS_CODE="$(http_code "https://crisp-lang.org/llms.txt")"
[[ "$LLMS_CODE" == "200" ]] || die "https://crisp-lang.org/llms.txt HTTP $LLMS_CODE"
LLMS="$(curl -sS -A 'crisp-verify-release' "https://crisp-lang.org/llms.txt")"
echo "$LLMS" | grep -q "$VER" || die "llms.txt does not mention $VER"
ok "llms.txt mentions $VER"

echo "=== verify_release ${TAG}: all required checks passed ==="
if [[ "$CRATES_IO_PENDING" -eq 1 ]]; then
  echo "=== crates.io: PENDING (non-blocking) ==="
fi
exit 0