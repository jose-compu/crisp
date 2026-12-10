# Release process

## Versioning

| Artifact | Policy |
|----------|--------|
| Workspace crates / `crisp` | Semver in root `Cargo.toml` (must match release tag) |
| Language `edition` in `crisp.toml` | `2026` for spec v0.2; breaking language changes bump edition |
| `crisp.lock` | Regenerate when `pub` API signatures change |
| MSRV | Rust **1.85** (`rust-version`); CI MSRV job + multi-OS (see `ci.yml`) |

GitHub milestones: **v1.5.0** (first public release), **v2.0.0** (self-hosting).

## Checklist before tagging

1. Update [CHANGELOG.md](../CHANGELOG.md) (move Unreleased → version section).
2. Bump `[workspace.package] version` in root `Cargo.toml`.
3. `cargo fmt --all --check`
4. `cargo clippy --workspace --all-targets -- -D warnings`
5. `cargo test --workspace --verbose`
6. Spot-check: `crisp check/test/run` on `examples/hello`, `shapes`, `trait_defaults`, `design_patterns`.
7. Squash-merge the release PR to `main`, then create an annotated git tag `vX.Y.Z` on the merge commit and `gh release create` with changelog notes.
8. Push the tag (`git push origin vX.Y.Z`). This starts **Publish to crates.io** (`.github/workflows/publish-crates.yml`). Ensure `secrets.CARGO_REGISTRY_TOKEN` is set; if the first run fails only on missing secret, rerun the workflow with `workflow_dispatch` and the same tag after adding the secret.
9. Update the `docs` branch site (version strings, `llms.txt`). Run `./scripts/verify_release.sh vX.Y.Z <merge_sha>` when the site and Actions run have had time to complete.

## Distribution decision (v1.x)

**Decision for public preview tags:** ship **source + GitHub Release notes**; document install via:

```bash
cargo install --path crates/crpc --locked
```

**crates.io:** automated on each `vX.Y.Z` tag push via [publish-crates.yml](../.github/workflows/publish-crates.yml) ([#66](https://github.com/jose-compu/crisp/issues/66)). Procedure, secrets, and publish order: [CRATES_IO.md](CRATES_IO.md).

**Prebuilt binaries:** optional later (linux/macOS aarch64/x86_64) via `gh release` assets; not required for v1.11.x.

**Editor / LSP:** ship `crisp-lsp` via `cargo install --path crates/crisp-lsp`; package VSIX with `./scripts/package-vsix.sh` (#56 / #57).

## Public-repo readiness checklist

| Item | Status |
|------|--------|
| Repo description + topics | Done (GitHub settings) |
| Homepage → https://crisp-lang.org/ (GitHub Pages + custom domain) | Done |
| CI status badge on README | Done |
| LICENSE dual files + SECURITY + CONTRIBUTING linked | Done |
| Known limitations honest for current version | Done (v1.11.3) |
| Web docs on `docs` branch / Pages | Done (#39) |
| Branch protection on `main` | Maintainer action (Settings → Branches) if plan allows |
| Flip visibility to **public** | Maintainer action — [#58](https://github.com/jose-compu/crisp/issues/58) |

## Web docs branch

The documentation **website** lives on branch **`docs`**, under folder **`docs/`**. Spec and markdown guides stay on `main` under `docs/spec/`, `docs/KNOWN_LIMITATIONS.md`, etc.

Live site: https://crisp-lang.org/ (`CNAME` → `crisp-lang.org` on the `docs` branch)

```bash
git fetch origin docs
git checkout docs
# site files: docs/index.html, docs/styles.css, …
```

GitHub Pages: Settings → Pages → Deploy from branch `docs` / folder `/docs`.
