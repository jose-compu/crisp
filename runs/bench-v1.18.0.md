# Bench v1.18.0

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.18.0) vs the v1.17.0 release binary, both built with Rust 1.90.0. Corpora: `examples/hello`, `lacan-scan` `v8.1.0` (repo and `src/`), and `lacan-scan` `v12.3.3` (repo and `src/`).

## vs v1.17.0 (gate)

| Corpus | Metric | v1.17.0 median | v1.18.0 median | Delta |
|---|---|---|---|---|
| examples/hello | wall (s) | 0.057 | 0.056 | -1.2% |
| examples/hello | peak RSS (KB) | 101888 | 101888 | +0.0% |
| lacan-scan (v8.1.0) | wall (s) | 1.970 | 1.976 | +0.3% |
| lacan-scan (v8.1.0) | peak RSS (KB) | 138128 | 138128 | +0.0% |
| lacan-scan/src (v8.1.0) | wall (s) | 1.917 | 1.960 | +2.2% |
| lacan-scan/src (v8.1.0) | peak RSS (KB) | 138284 | 138284 | +0.0% |
| lacan-scan (v12.3.3) | wall (s) | 10.118 | 10.159 | +0.4% |
| lacan-scan (v12.3.3) | peak RSS (KB) | 169112 | 169112 | +0.0% |
| lacan-scan/src (v12.3.3) | wall (s) | 10.054 | 10.281 | +2.3% |
| lacan-scan/src (v12.3.3) | peak RSS (KB) | 168916 | 168916 | +0.0% |

Gate: all metrics are within 10% of v1.17.0.

Functional: `crisp check` output matches v1.17.0 on `lacan-scan` v8.1.0 and v12.3.3. `crisp test` on `lacan-scan` v12.3.3 passes all 413 runtime tests. `crisp check` passes on all 66 `examples/` crates. Collection helpers are emitted only when a set or map function is called, so emitted code for existing programs is unchanged.
