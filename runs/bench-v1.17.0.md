# Bench v1.17.0

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.17.0) vs archived tag `v1.16.1`, both built with Rust 1.90.0. Corpora: `examples/hello`, `lacan-scan` `v8.1.0` (repo and `src/`), and `lacan-scan` `v12.3.3` (repo and `src/`).

## vs v1.16.1 (gate)

| Corpus | Metric | v1.16.1 median | v1.17.0 median | Delta |
|---|---|---|---|---|
| examples/hello | wall (s) | 0.054 | 0.051 | -5.9% |
| examples/hello | peak RSS (KB) | 104448 | 104712 | +0.3% |
| lacan-scan (v8.1.0) | wall (s) | 1.775 | 1.837 | +3.5% |
| lacan-scan (v8.1.0) | peak RSS (KB) | 141332 | 141332 | +0.0% |
| lacan-scan/src (v8.1.0) | wall (s) | 1.798 | 1.844 | +2.5% |
| lacan-scan/src (v8.1.0) | peak RSS (KB) | 141320 | 141320 | +0.0% |
| lacan-scan (v12.3.3) | wall (s) | 9.773 | 9.862 | +0.9% |
| lacan-scan (v12.3.3) | peak RSS (KB) | 171884 | 171944 | +0.0% |
| lacan-scan/src (v12.3.3) | wall (s) | 9.851 | 9.837 | -0.1% |
| lacan-scan/src (v12.3.3) | peak RSS (KB) | 171972 | 171972 | +0.0% |

Gate: all metrics are within 10% of v1.16.1.

Functional: `crisp check` output matches v1.16.1 on `lacan-scan` v8.1.0 and v12.3.3. `crisp test` on `lacan-scan` v12.3.3 passes all 413 runtime tests. `crisp check` passes on all 64 `examples/` crates. Byte helpers are emitted only when a `std.bytes` function is called, so emitted code for existing programs is unchanged.
