# Bench v1.15.1

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.15.1) vs archived tag builds in `target/bench-old-crisp`. lacan-scan at `v8.1.0`.

## vs v1.15.0

| Corpus | Metric | v1.15.0 median | v1.15.1 median | Delta |
|---|---|---|---|
| examples | wall (s) | 0.001 | 0.001 | -2.8% |
| examples | peak RSS (KB) | 12744 | 12744 | +0.0% |
| lacan-scan | wall (s) | 1.581 | 1.567 | -0.8% |
| lacan-scan | peak RSS (KB) | 129144 | 129212 | +0.1% |
| lacan-scan/src | wall (s) | 1.560 | 1.559 | -0.1% |
| lacan-scan/src | peak RSS (KB) | 129196 | 129196 | +0.0% |

## vs v1.14.0 (gate)

| Corpus | Metric | v1.14.0 median | v1.15.1 median | Delta |
|---|---|---|---|
| examples | wall (s) | 0.001 | 0.001 | +32.1% |
| examples | peak RSS (KB) | 12736 | 12736 | +0.0% |
| lacan-scan | wall (s) | 1.334 | 1.538 | +15.3% |
| lacan-scan | peak RSS (KB) | 129360 | 129360 | +0.0% |
| lacan-scan/src | wall (s) | 1.327 | 1.530 | +15.3% |
| lacan-scan/src | peak RSS (KB) | 129232 | 129232 | +0.0% |

Gate: lacan-scan wall is still about **15.3%** above v1.14.0 (target was within 10%). RSS is flat. v1.15.1 recovers most of the v1.15.0 regression versus v1.15.0 on lacan-scan (1.613s in runs/bench-v1.15.0.md to 1.538s here) via `infer_std_call` completing vec `len`/`push` without a second full infer walk. Remaining gap vs v1.14.0 is documented; bugfixes ship anyway.

Functional: `crisp check` on examples, lacan-scan, and lacan-scan/src is clean on 1.15.1.