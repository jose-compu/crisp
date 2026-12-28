# Bench v1.16.1

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.16.1) vs archived tags (`v1.16.0`, `v1.14.0`) built with Rust 1.90.0. Corpora: `examples/hello`, `lacan-scan` (`v12.3.3`), and `lacan-scan/src` (`v12.3.3`).

## vs v1.16.0 (gate)

| Corpus | Metric | v1.16.0 median | v1.16.1 median | Delta |
|---|---|---|---|---|
| examples/hello | wall (s) | 0.047 | 0.048 | +3.2% |
| examples/hello | peak RSS (KB) | 104444 | 104444 | +0.0% |
| lacan-scan (v12.3.3) | wall (s) | 9.529 | 9.715 | +2.0% |
| lacan-scan (v12.3.3) | peak RSS (KB) | 171924 | 171924 | +0.0% |
| lacan-scan/src (v12.3.3) | wall (s) | 9.484 | 9.716 | +2.4% |
| lacan-scan/src (v12.3.3) | peak RSS (KB) | 171676 | 171676 | +0.0% |

Gate: all metrics are within 10% of v1.16.0.

## vs v1.14.0 (record)

| Corpus | Metric | v1.14.0 median | v1.16.1 median | Delta |
|---|---|---|---|---|
| examples/hello | wall (s) | 0.045 | 0.049 | +8.0% |
| examples/hello | peak RSS (KB) | 104448 | 104448 | +0.0% |

Note: `lacan-scan` v12.3.3 uses v1.15/v1.16 stdlib APIs (`parse_json`, `regex`, `walk_excluding`), so `v1.14.0` exits immediately with a type error (~0.022s) and is not comparable on that corpus.

Functional: `crisp check` passes on `examples/hello`, `lacan-scan` v12.3.3, and `lacan-scan/src`. `crisp test` on `lacan-scan` v12.3.3 passes all 413 runtime tests without `scripts/fix-emitted-cargo.sh`.
