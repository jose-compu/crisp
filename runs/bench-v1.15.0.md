# Bench v1.15.0 vs v1.14.0

Method: 10 alternating runs per side (`crisp check`), Python `perf_counter`, medians.

Optimizations applied before recording: `infer_std_call_dispatch` fast reject; E0102 uses `regex-syntax` not full `regex` in typeck.

| Corpus | Metric | v1.14.0 median | v1.15.0 median | Delta |
|---|---|---|---|
| examples | wall (s) | 0.001 | 0.001 | +1.0% |
| lacan-scan | wall (s) | 1.360 | 1.613 | +18.6% |
| lacan-scan-src | wall (s) | 1.395 | 1.603 | +14.8% |

Peak RSS: unchanged (~12680 KB examples, ~128312 KB lacan-scan).

Note: lacan-scan wall regression exceeds the 10% gate target; RSS flat. Dispatch guard and lighter regex validation did not bring lacan under 10%. Further work: split `infer.rs` / codegen, or profile `TypeChecker::check_crate` on lacan-scan.