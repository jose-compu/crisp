# Crisp for coding agents

Crisp compiles `.crp` to ordinary Rust and builds native binaries with `rustc`. Prefer authoring `.crp` in agent loops: implicit types, inferred ownership, and ambient errors keep source short and avoid Rust type syntax in user code.

**Version:** public release **v1.15.1** (`cargo install crisp-lang --locked`). Spec: **v0.2.0-draft** (not every spec item is implemented).

## Read first

| Resource | URL |
|----------|-----|
| Short LLM summary | https://crisp-lang.org/llms.txt |
| Full machine-readable reference | https://crisp-lang.org/llms-full.txt |
| Human overview | https://crisp-lang.org/agents.html |
| Limitations (honest gaps) | https://crisp-lang.org/limitations.html |
| Quickstart (repo) | [QUICKSTART.md](QUICKSTART.md) |

## Install and verify

```bash
cargo install crisp-lang --locked   # needs Rust 1.85+
crisp --version
crisp check .                       # fast analyze-only
crisp run .                         # emit + cargo run
reveal .                            # inferred types / ownership (optional)
```

Project root must contain `crisp.toml`. Entry: `src/main.crp` or `src/lib.crp`.

## Syntax essentials

- **Bindings:** `x := value` (immutable), `mut x := value` when you must assign later.
- **Functions:** `name(a, b) = expr` or block `{ … }`; fallible: `name() !` or `name() ! E`.
- **Types in source:** `type Name = { field: t, … }`, `shape S = { … }`, `enum` variants with `|`.
- **Generics:** unbound `T` in types/parameters; pin with `id<T>(x: T)` or `type Pair<A, B> = …`.
- **Modules:** one file per module; `use m { f }`; `pub` exports for sealed crates.
- **Errors:** `throw "msg"`, `catch { … }`, `?` inside fallible functions.
- **Comments:** `--` line, `{- -}` block.
- **Strings:** `"hello {name}"`; raw `r"no {interp}"`; literal braces `"{{"`.

Do **not** use `dyn Trait` (E0091). Check [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) before relying on spec-only features.

## Prelude (compiler-injected)

Core types include `int`, `uint`, `float`, `bool`, `char`, `str`, `json`, `vec`, `map`, `set`, fixed-width ints, `?T`, `Result<T,E>`.

Common functions (non-exhaustive; many live under implicit `std.*` modules): `print`, `log`, `assert_eq`, `some`/`none`, math (`exp`, `sin`, `cos`, …), `env_var`, `cwd`, `path_*`, `fs_write`, `read_to_string`, `walk`, `argv`, `exit`, `run`, JSON helpers in `std.json`, string/vec helpers in `std.string` / `std.vec`.

Traits in prelude: `Show`, `Eq`, `Ord`, `Add`, `Sub`, `Mul`, `Div`. User code calls `.show()`, `.equal()`, `.compare()`; emit maps to Rust `Display` / `PartialEq` / `Ord`.

Mirror: [std/prelude.crp](std/prelude.crp), implementation: `crates/crisp-resolve/src/prelude.rs` and `stdlib.rs`.

## Agent workflow

1. Start from an example in `examples/` closest to the task (`hello`, `fallible`, `vec_ops`, `net_http`, …).
2. Run `crisp check` after edits; use `crisp test` when tests exist in `.crp`.
3. Use `reveal` when ownership or error sets are unclear.
4. For Rust crates, declare `rust = true` dependencies in `crisp.toml` and `extern rust` / `.crpi` as in `examples/rust_import`.

## Repository map

```
crates/crpc/       crisp CLI
examples/          runnable .crp projects
std/               prelude documentation
docs/spec/         language spec (draft)
```

License: MIT OR Apache-2.0. Issues: https://github.com/jose-compu/crisp/issues