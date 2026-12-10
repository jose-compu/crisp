# CI wall-time baseline (measured on GitHub Actions)

All times are job wall clock from run start to finish (UTC). **Critical path** = `plan` (if present) + `fmt` + max(`ubuntu`, `macos`, `MSRV`) in parallel after `fmt`, then `ci-ok` when present.

## PR / push comparison

| Job | (a) Baseline pre–v1.11.3 | (b) v1.11.3 on `main`, warm cache | (c) PR affected-only (`-p crisp-lexer`) |
|-----|--------------------------|-----------------------------------|----------------------------------------|
| Run | [48582933182](https://github.com/jose-compu/crisp/actions/runs/48582933182) | [48587801089](https://github.com/jose-compu/crisp/actions/runs/48587801089) | [48593676998](https://github.com/jose-compu/crisp/actions/runs/48593676998) |
| Context | PR `fix/publish-crates-version-check` @ `88ced74`, legacy CI (full workspace every PR) | Push `main` @ v1.11.3 merge (`7ff236f`), rust-cache + nextest | PR #199, `suite_mode=affected`, `pkg_args=-p crisp-lexer` |
| plan | — | `scope` 5s | 7s |
| fmt | 10s | 13s | 12s |
| clippy + test (ubuntu-latest) | 207s (3m27s) | 197s (3m17s) | **17s** |
| clippy + test (macos-latest) | 431s (7m11s) | 364s (6m04s) | **36s** |
| MSRV (1.85) | 254s (4m14s) | 231s (3m51s) | **22s** |
| ci-ok | — | 5s | 3s |
| **Critical path** | **~7m21s** (10s + 431s) | **~6m09s** (5s + 13s + 364s + 5s) | **~55s** (7s + 12s + 36s + 3s) |
| Workflow wall | ~7m28s | ~6m29s | **1m10s** |

Reference: PR #198 final CI before merge was [48590734486](https://github.com/jose-compu/crisp/actions/runs/48590734486) (`suite_mode=full` because `.github/` changed): ubuntu 205s, macos 355s, MSRV 184s, critical path ~6m05s.

Post–#198 push on `main` with full suite (global paths in merge): [48592217382](https://github.com/jose-compu/crisp/actions/runs/48592217382), critical path ~6m28s (plan 12s + fmt 11s + macos 374s + ci-ok 3s).

Local sanity (warm `target/`): `cargo nextest run --workspace` test phase ~14s (465 tests); compile dominates CI on full runs.

## Daily cron and `workflow_dispatch`

Cron: `17 6 * * *` on `main`. **Full** workspace when `origin/main` moved since the last successful `schedule` run; otherwise **skip** (`suite_mode=skip`, `run_label=daily-skipped-no-changes`) with green `ci-ok` only.

Simulate skip without waiting for cron:

```bash
gh workflow run ci.yml --repo jose-compu/crisp --ref main \
  -f simulate_daily_skip=true -f force_full=false
```

Manual full workspace (same suite as daily full / merge queue):

```bash
gh workflow run ci.yml --repo jose-compu/crisp --ref main \
  -f force_full=true -f simulate_daily_skip=false
```

As of 2026-12-10 there are **no** completed `schedule` or `workflow_dispatch` runs on this workflow yet (cadence and dispatch inputs land in #198). After the first maintainer dispatch, add rows here:

| Scenario | Run URL | plan | fmt | ubuntu | macos | MSRV | ci-ok | Critical path |
|----------|---------|------|-----|--------|-------|------|-------|---------------|
| Daily / dispatch **skip** (no new commits) | _pending_ | | | skipped | skipped | skipped | | plan + ci-ok only |
| Daily / dispatch **full** | _pending_ | | | | | | | comparable to [48592217382](https://github.com/jose-compu/crisp/actions/runs/48592217382) full push |

Design (#198): PRs use **affected** crates with global-path fallback; **merge_group** and successful **daily full** keep full macOS nextest + MSRV tests; release tags do not force full CI before the next daily on `main`.