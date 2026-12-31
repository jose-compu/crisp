# Bench v1.18.1

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.18.1) vs the v1.18.0 release binary, both built with Rust 1.90.0. Corpora: `examples/hello`, `lacan-scan` `v8.1.0` (repo and `src/`), and `lacan-scan` `v12.3.3` (repo and `src/`).

## vs v1.18.0 (gate)

| Corpus | Metric | v1.18.0 median | v1.18.1 median | Delta |
|---|---|---|---|---|
| examples/hello | wall (s) | 0.044 | 0.044 | +1.8% |
| examples/hello | peak RSS (KB) | 104532 | 104532 | +0.0% |
| lacan-scan (v8.1.0) | wall (s) | 1.851 | 1.880 | +1.5% |
| lacan-scan (v8.1.0) | peak RSS (KB) | 141160 | 141160 | +0.0% |
| lacan-scan/src (v8.1.0) | wall (s) | 1.864 | 1.850 | -0.7% |
| lacan-scan/src (v8.1.0) | peak RSS (KB) | 141048 | 141048 | +0.0% |
| lacan-scan (v12.3.3) | wall (s) | 9.910 | 9.877 | -0.3% |
| lacan-scan (v12.3.3) | peak RSS (KB) | 171660 | 171660 | +0.0% |
| lacan-scan/src (v12.3.3) | wall (s) | 9.944 | 10.130 | +1.9% |
| lacan-scan/src (v12.3.3) | peak RSS (KB) | 171740 | 171740 | +0.0% |

Gate: all metrics are within 10% of v1.18.0.

Functional: `crisp check` output matches v1.18.0 on `lacan-scan` v8.1.0 and v12.3.3. `crisp test` on `lacan-scan` v12.3.3 passes all 413 runtime tests.
