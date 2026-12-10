# Execute report — Crisp v1.11.2 (2026-12-10)

## Ship status

| Step | Result |
|------|--------|
| PR [#195](https://github.com/jose-compu/crisp/pull/195) squash-merge | `6c4934da3dd61d0f4f55eea7a7bb3b7031d37fbe` |
| Annotated tag `v1.11.2` | Points at merge SHA |
| GitHub Release | [v1.11.2](https://github.com/jose-compu/crisp/releases/tag/v1.11.2) — asset `linkedin-v1.11.2.png` |
| `docs` branch site | `9ee1df2` — v1.11.2 + roadmap pointer |
| Fix PR [#196](https://github.com/jose-compu/crisp/pull/196) squash-merge | `b381b32ec1a7795f15dc6122b3d4a2b7c1f83974` |
| LinkedIn banner (latest asset) | https://github.com/jose-compu/crisp/releases/download/v1.11.2/linkedin-v1.11.2.png |

## PR #196 (publish workflow + banner)

- Replaced broken heredoc in **Publish to crates.io** version check with `python3 -c` + `tomllib`.
- Banner: wordmark **Crisp Programming Language** at ~version scale; hanging-indent bullets; re-rendered PNG; post hashtags updated.

## crates.io / publish workflow

- Failed tag push run: [48579912511](https://github.com/jose-compu/crisp/actions/runs/48579912511) (heredoc; fixed on `main` in #196).
- **`workflow_dispatch`:** agent `gh workflow run … -f tag=v1.11.2` → **HTTP 403** (integration cannot dispatch). Maintainer must run **Actions → Publish to crates.io → Run workflow** on `main` with `tag=v1.11.2` (workflow on `main` uses fixed step; job checks out the tag).
- **crates.io:** `crisp-lang@1.11.2` (and sibling workspace crates) **not indexed** until a successful publish run.

## `verify_release.sh v1.11.2 6c4934da3dd61d0f4f55eea7a7bb3b7031d37fbe`

```
=== verify_release v1.11.2 ===
OK: tag v1.11.2 -> 6c4934da3dd61d0f4f55eea7a7bb3b7031d37fbe
OK: tag matches recorded merge SHA
OK: no floating vX or vX.Y tags
OK: Cargo.toml workspace version 1.11.2
NOTE: crisp not on PATH; skip local --version
OK: GitHub Release v1.11.2 exists and names 1.11.2 (1 assets)
OK: release asset linkedin-v1.11.2.png present
NOTE: crates.io crisp-lang@1.11.2 not indexed yet
FAIL: publish-crates workflow run 48579912511 conclusion=failure (see Actions logs)
```

After manual dispatch succeeds, re-run:

```bash
./scripts/verify_release.sh v1.11.2 6c4934da3dd61d0f4f55eea7a7bb3b7031d37fbe
```

Manual dispatch:

```bash
gh workflow run publish-crates.yml --repo jose-compu/crisp --ref main -f tag=v1.11.2
```