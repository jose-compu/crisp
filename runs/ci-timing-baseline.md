# CI wall-time baseline (pre–v1.11.3)

Source: GitHub Actions run [48582933182](https://github.com/jose-compu/crisp/actions/runs/48582933182) on `fix/publish-crates-version-check` @ `88ced74`, workflow **CI** (legacy `ci.yml`).

| Job | Wall time |
|-----|-----------|
| fmt | ~10s |
| clippy + test (ubuntu-latest) | ~3m 27s |
| clippy + test (macos-latest) | ~7m 11s |
| MSRV (1.85) | ~4m 14s |
| **PR critical path** (fmt + max parallel) | **~7m 21s** |

Local `cargo nextest run --workspace` after warm `target/`: **~14s** test execution (465 tests; compile dominates CI).

**Design choice (v1.11.3):** Ubuntu wall under ~5m per job → low-risk path (cache + nextest + single build), **no** per-PR `cargo-rail` crate selection. Full workspace on every PR; `main` and `merge_group` unchanged coverage.