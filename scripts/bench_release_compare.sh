#!/usr/bin/env bash
# Compare crisp check wall time + peak RSS: OLD tag vs current build.
# Usage: ./scripts/bench_release_compare.sh v1.11.1 [runs_per_side]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OLD_TAG="${1:-v1.11.1}"
RUNS="${2:-5}"
LACAN_DIR="${ROOT}/../lacan-scan-bench"
LACAN_TAG="v8.1.0"

bench_one() {
  local crisp_bin="$1" label="$2" corpus="$3"
  local log
  log="$(mktemp)"
  /usr/bin/time -v "$crisp_bin" check "$corpus" >"$log" 2>&1 || true
  awk '/Elapsed \(wall clock\)/ {print $NF}' "$log" | head -1
  awk '/Maximum resident set size/ {print $NF}' "$log" | head -1
  rm -f "$log"
}

if [[ ! -d "$LACAN_DIR/.git" ]]; then
  git clone --depth 1 --branch "$LACAN_TAG" https://github.com/jose-compu/lacan-scan.git "$LACAN_DIR"
fi

NEW_BIN="$ROOT/target/release/crisp"
if [[ ! -x "$NEW_BIN" ]]; then
  cargo build --release -p crisp-lang -q
fi

OLD_WORK="$ROOT/target/bench-old-crisp"
mkdir -p "$OLD_WORK"
if [[ ! -f "$OLD_WORK/Cargo.toml" ]]; then
  git -C "$ROOT" archive "$OLD_TAG" | tar -x -C "$OLD_WORK"
fi
OLD_BIN="$OLD_WORK/target/release/crisp"
if [[ ! -x "$OLD_BIN" ]]; then
  (cd "$OLD_WORK" && cargo build --release -p crisp-lang -q)
fi

corpora=("$ROOT/examples" "$LACAN_DIR" "$LACAN_DIR/src")
names=("examples" "lacan-scan" "lacan-scan-src")

median() {
  sort -n | awk '{
    a[NR]=$1
  } END {
    if (NR==0) print 0;
    else if (NR%2) print a[(NR+1)/2];
    else print (a[NR/2]+a[NR/2+1])/2;
  }'
}

printf "| Corpus | Metric | %s median | %s median | Δ |\n" "$OLD_TAG" "HEAD"
printf "|---|---|---|---|\n"

for i in "${!corpora[@]}"; do
  c="${corpora[$i]}"
  n="${names[$i]}"
  old_w=() new_w=() old_r=() new_r=()
  for ((r=1; r<=RUNS; r++)); do
    if (( r % 2 == 1 )); then
      read -r w mem < <(bench_one "$OLD_BIN" old "$c" | xargs echo)
      old_w+=("$w"); old_r+=("$mem")
      read -r w mem < <(bench_one "$NEW_BIN" new "$c" | xargs echo)
      new_w+=("$w"); new_r+=("$mem")
    else
      read -r w mem < <(bench_one "$NEW_BIN" new "$c" | xargs echo)
      new_w+=("$w"); new_r+=("$mem")
      read -r w mem < <(bench_one "$OLD_BIN" old "$c" | xargs echo)
      old_w+=("$w"); old_r+=("$mem")
    fi
  done
  ow=$(printf '%s\n' "${old_w[@]}" | median)
  nw=$(printf '%s\n' "${new_w[@]}" | median)
  or=$(printf '%s\n' "${old_r[@]}" | median)
  nr=$(printf '%s\n' "${new_r[@]}" | median)
  pw=$(python3 - <<PY
ow,nw=$ow,$nw
print(f"{(nw-ow)/ow*100:.1f}%" if ow else "n/a")
PY
)
  pr=$(python3 - <<PY
or,nr=$or,$nr
print(f"{(nr-or)/or*100:.1f}%" if or else "n/a")
PY
)
  printf "| %s | wall (s) | %s | %s | %s |\n" "$n" "$ow" "$nw" "$pw"
  printf "| %s | peak RSS (KB) | %s | %s | %s |\n" "$n" "$or" "$nr" "$pr"
done