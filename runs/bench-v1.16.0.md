# Bench v1.16.0

Method: 5 alternating runs per side via `scripts/bench_crisp_check.py` (`perf_counter` wall, child peak RSS median). Release `target/release/crisp` (1.16.0) vs archived tags in `target/bench-old-crisp`. lacan-scan at `v8.1.0`. GNU `bench_release_compare.sh` was not used here because its Python delta step does not parse `/usr/bin/time` `M:SS.SS` output on this host.

## vs v1.15.1 (gate)

| Corpus | Metric | v1.15.1 median | v1.16.0 median | Delta |
|---|---|---|---|
| examples | wall (s) | 0.001 | 0.001 | +0.5% |
| examples | peak RSS (KB) | 12768 | 12768 | +0.0% |
| lacan-scan | wall (s) | 1.567 | 1.669 | +6.5% |
| lacan-scan | peak RSS (KB) | 129160 | 129160 | +0.0% |
| lacan-scan/src | wall (s) | 1.572 | 1.662 | +5.7% |
| lacan-scan/src | peak RSS (KB) | 129000 | 129052 | +0.0% |

Gate: all metrics are within 10% of v1.15.1.

## vs v1.14.0 (record)

| Corpus | Metric | v1.14.0 median | v1.16.0 median | Delta |
|---|---|---|---|
| examples | wall (s) | 0.001 | 0.001 | +6.2% |
| examples | peak RSS (KB) | 12736 | 12736 | +0.0% |
| lacan-scan | wall (s) | 1.403 | 1.671 | +19.1% |
| lacan-scan | peak RSS (KB) | 129092 | 129092 | +0.0% |
| lacan-scan/src | wall (s) | 1.402 | 1.688 | +20.4% |
| lacan-scan/src | peak RSS (KB) | 129104 | 129104 | +0.0% |

Functional: `crisp check` on lacan-scan and lacan-scan/src is clean on 1.16.0.