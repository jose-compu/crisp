# Bench v1.14.0 vs v1.13.0 (5 alternating runs per corpus)

Measured with a Python driver (GNU `/usr/bin/time` unavailable on this host). Median wall time and peak VmHWM from `/proc`.

| Corpus | Metric | v1.13.0 median | HEAD median | Δ |
|---|---|---|---|---|
| examples | wall (s) | 0.020 | 0.020 | 0.1% |
| examples | peak RSS (KB) | 200 | 184 | -8.0% |
| lacan-scan | wall (s) | 1.328 | 1.330 | 0.2% |
| lacan-scan | peak RSS (KB) | 18828 | 18928 | 0.5% |
| lacan-scan-src | wall (s) | 1.327 | 1.347 | 1.5% |
| lacan-scan-src | peak RSS (KB) | 18836 | 18864 | 0.1% |

All cells within 10%.