# Changelog

All notable changes to the Crisp toolchain (`crisp`, `reveal`, and workspace crates) are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

Language edition (`crisp.toml` `edition = "2026"`) tracks the abstract language design; compiler versions below are independent.

## [Unreleased]

## [1.18.1] - 2026-12-30

### Fixed

- Multi-module emit: submodules import the crate-root runtime helpers (`__crisp_read_bytes`, `__crisp_u32_le`, `__crisp_utf8`, `__crisp_walk_dir`, and the other `__crisp_*` helpers), so `std.bytes` functions and `walk` called from a submodule compile instead of failing with E0425 ([#230](https://github.com/jose-compu/crisp/issues/230)).
- `std.json`: `is_object`, `is_array`, `is_string`, `is_number`, `is_bool` and `is_null` parenthesize a borrowed receiver, so they yield `bool` in `if` conditions instead of `&bool` (E0308) ([#231](https://github.com/jose-compu/crisp/issues/231)).
- `set` / `map`: `if` and `match` expressions now keep their inferred type in the lowered code, so `keys`, `values` and `get_or` on a map returned by `if` or `match` use the map operation instead of falling back to `std.json` `keys` (E0599) or to an undefined `__crisp_coll_get_or` (E0425). `values(m)` binds its receiver first, so a temporary map is not dropped while borrowed ([#232](https://github.com/jose-compu/crisp/issues/232), [#230](https://github.com/jose-compu/crisp/issues/230)).
- Slices: `vec` and `bytes` slice bounds are parenthesized before `as usize`, so `b[p1..p1 + n]` compiles (E0277) ([#233](https://github.com/jose-compu/crisp/issues/233)).
- `some(x)` stores an owned payload: borrowed `str` values become `String` and other borrowed values are cloned, so `some(join(...))`, `some(trim(...))` and `some(s)` compile ([#234](https://github.com/jose-compu/crisp/issues/234)).
- `std.json`: a local `json` bound from a `match` expression keeps its type, so `get(v, k)` on it lowers to the json accessor instead of a call to an undefined `get` ([#234](https://github.com/jose-compu/crisp/issues/234)).

## [1.18.0] - 2026-12-30

### Added

- `set<T>` and `map<K, V>` with free prelude functions: `set_new()`, `map_new()`, `set_of(xs)`, `insert(s, x)` / `insert(m, k, v)`, `remove`, `contains` and `x in c`, `len`, `get(m, k)` returning `?V`, `get_or(m, k, default)`, `keys` / `values` / `to_vec` (sorted), and `union` / `intersect` / `difference`. They emit `std::collections::HashSet` / `HashMap`, so membership is O(1) on average. Elements and keys must be `str`, `int`, `uint`, `bool`, `char`, or a fixed-width integer (**E0103**); a set or map function called on another type, or `for` over a set or map, is **E0104**. `b := a` copies a set or map when `a` is used again ([#180](https://github.com/jose-compu/crisp/issues/180), `examples/sets_maps`).
- Opaque `extern rust` types: `type Name` inside `extern rust crate { … }` (or a `.crpi` sidecar) names the Rust type `crate::Name`. Crisp code can keep the handle in a local, pass it to its own functions, and pass it to declared extern functions, which receive `&Name`; extern returns are owned. Field or method access on a handle is **E0105** ([#178](https://github.com/jose-compu/crisp/issues/178), `examples/opaque_handle`).

### Changed

- **E0090** now lists opaque `type` names among the allowed `extern rust` types, and **E0099** accepts `set<T>` / `map<K, V>` on the right of `in`.
- `extern rust` `vec<str>` / `vec<bool>` (shipped earlier) now have typeck tests for both directions and for the shapes that stay **E0090** (`map`, `vec<vec<T>>`, `vec` of an opaque type) ([#158](https://github.com/jose-compu/crisp/issues/158)).

## [1.17.0] - 2026-12-29

### Added

- `std.toml` / `std.yaml`: `parse_toml(text)` and `parse_yaml(text)` return `?json`, so one set of `std.json` accessors works for JSON, TOML, and YAML. YAML anchors and `<<` merge keys are resolved; malformed input, alias bombs, multi-document YAML, and inputs over 16 MiB return `none` instead of panicking. `toml` / `serde_yaml_ng` are added to the emitted `Cargo.toml` only when used ([#192](https://github.com/jose-compu/crisp/issues/192)). See `examples/config_toml`.
- `std.bytes`: `bytes` type (`vec<u8>`), `read_bytes(path, cap)` (regular files only, never allocates more than `cap`), `bytes_of`, `utf8`, `utf8_lossy`, `starts_with_bytes`, `find_bytes`, `u16_le` / `u32_le` / `u64_le` / `u16_be` / `u32_be` / `u64_be`, `base64_encode` / `base64_decode`, `hex_encode` / `hex_decode`. Out-of-range reads and invalid input return `none` ([#188](https://github.com/jose-compu/crisp/issues/188)). See `examples/binary_header`.

### Fixed

- Bare `none` in expression position (for example `return none` or an `if` branch in a `?T` function) now type-checks as an absent `?T` and emits `None`, matching `none()`.
- `vec` slices `xs[lo..hi]` borrow the base instead of moving it, so the vector stays usable after slicing.

## [1.16.1] - 2026-12-28

### Fixed

- `std.json`: `get_index(v, i)` no longer emits an extra closing `)` or borrows the integer index (#218).
- Ownership: records passed repeatedly or inside `while`/`for` loops borrow for read-only field access and auto-clone when moved by value (#219).
- Multi-module emit: expression types are now keyed per module, preventing cross-file span collisions from dropping `&` on `vec<str>[i]` arguments (#220).
- `crisp test`: calls to functions returning a `str` parameter convert string literals with `.to_string()` when owned (#221).
- `crisp test`: string interpolation and `++` inside `test` blocks lower to `format!(...)` in both `main.crp` and submodules (#222).
- Type checker: unannotated record field access prefers structs visible in the current module before falling back across modules, avoiding false E0043 ambiguity with private records in other modules (#223).
- Error pass and `crisp test`: lowercase `catch e -> ...` bindings absorb all errors so handled functions return their declared type instead of `Result`, and submodule `test` blocks re-import Crisp `use` helpers (#224).
- Constants: module-level integer literals above `i64::MAX` emit as `const NAME: u128` instead of `LazyLock<u128>` (#225).
- `std.process`: `run` and `run_capped` capture `stderr` and decode non-UTF-8 output lossily instead of returning `none` (#226).

## [1.16.0] - 2026-12-19

### Added

- Regex: `regex_find`, `captures`, `capture_name`, `match_line` (whole-text line lookup), plus `Match` spans.
- `std.json`: `keys`, `values`, `get_index`, `as_str` / `as_int` / `as_bool`, `is_*` predicates, `json_object`, `json_array`.
- `walk_excluding`, typed `file_info`, `char_len`, `byte_len`, open-ended slices (`xs[lo..]`, `xs[..hi]`).

### Fixed

- Submodule emit imports `crate::CrispError`; `crisp test` merges CIR deps and absorbs fallible prelude like `read_to_string`.
- Regex `LazyLock` statics emit in the module that uses them; test harness includes `regex` in `Cargo.toml`.
- Owned args for `len`, `code`, `from_code`, `hex`; field reads clone when the base binding is reused; string escapes emit `\r`/`\n`/`\t`.
- `new()` pins `vec<json>` when JSON values are pushed; `len` emit drops redundant parentheses.

## [1.15.1] — 2026-12-17

### Fixed

- Regex literals: hoist statics compile with `is_match`, bindings, module constants, and `find_line` (no erroneous `*` precedence or move out of `LazyLock`).
- `len`, `push`, and `get` default to `std.vec`; `std.json` only when the receiver is typed as `json` (including `len(opts.rules)` on a `vec` record field).
- JSON `push`, `len`, and `set` in function bodies emit owned `Value` updates; `exit` and `Vec::push` pass `int` and element values by value.
- `find_line` returns the 1-based line index as an expression instead of `return`ing from the enclosing function.
- `normalize_slashes` returns an owned string comparable with `==`.
- `print` of `str` (and other `Show` types) uses `{}` instead of `{:?}`.
- `contains` on `vec` uses `e == &(value)`; `len(a) < len(b)` parses as comparison in emit (`(len as i64)` parentheses).
- `for` over `vec<String>` uses `.iter().cloned()` so loop variables are owned strings.
- Test harness: `mut:=` bindings and string literal backslash escaping match production emit.
- `main() = die()` when `die()` is `!` no longer emits a generic `main<T: Clone>()`.
- MSRV corrected to **1.88** (edition 2024 let-chains); removed if-let guard incompatible with a false 1.85 floor.

## [1.15.0] — 2026-12-14

### Added

- **Bitwise and fixed-width integers** ([#186](https://github.com/jose-compu/crisp/issues/186)): `&&&`, `|||`, `^^^`, `<<`, `>>`, `~`, wrapping `+%` / `-%` / `*%`, prelude `u8`..`u128` and `i8`..`i128`, `hex(n, width)`, `char` literals vs lifetimes, diagnostics **E0100** / **E0101**. See `examples/bits`.
- **`std.char`:** `chars`, `code`, `from_code`, `is_ascii`, `is_alphanumeric`, `is_whitespace`, `is_control` ([#187](https://github.com/jose-compu/crisp/issues/187)). See `examples/unicode`.
- **`std.regex`:** `regex`, `is_match`, `find_line`, `replace_all`; literal patterns hoist to `LazyLock` statics; **E0102**; `regex` crate injection ([#184](https://github.com/jose-compu/crisp/issues/184)). See `examples/regex`.
- **`std.json`:** `parse_json`, `get`, `set`, `push`, `len`, `to_json`, `to_json_pretty`, `json_escape` with `serde_json` injection; `len` / `push` disambiguated from `std.vec` ([#191](https://github.com/jose-compu/crisp/issues/191), [#169](https://github.com/jose-compu/crisp/issues/169)). See `examples/json_rw`.
- **`std.fs` / `std.path`:** `walk`, `metadata`, `basename`, `dirname`, `extension`, `strip_prefix`, `canonicalize`, `normalize_slashes` ([#189](https://github.com/jose-compu/crisp/issues/189)). See `examples/walk`.
- **`std.process` / env:** `argv`, `exit`, `eprint`, `pkg_version`, `run`, `run_capped` ([#190](https://github.com/jose-compu/crisp/issues/190)). See `examples/process`.

### Fixed

- macOS CI: emit integration tests run the built binary directly (no `cargo run` race); example emit tests serialize on a shared lock ([#186](https://github.com/jose-compu/crisp/issues/186) harness).
- `cargo` invocations canonicalize the Crisp crate root so `crisp build examples/...` finds `target/rust/Cargo.toml`.
- CIR `%` and bitwise ops no longer lower to `+` ([#186](https://github.com/jose-compu/crisp/issues/186)).
- Prelude `len`, `push`, and `get` resolve to `std.vec` or `std.json` from call-site types; module functions named `run` no longer pull `serde_json` deps.
- `cargo run` sets `CRISP_CRATE_ROOT` when executing the emitted binary.

## [1.14.0] — 2026-12-14

### Added

- **Prelude `std.string`:** `contains`, `starts_with`, `ends_with`, `find` (`?int` via `some`/`none` patterns), `replace`, `trim`, `split`, `split_whitespace`, `lines`, `join`, ASCII `to_lower` / `to_upper` / `eq_ignore_case`. Byte range `s[lo..hi]` returns owned `str` and throws on bad UTF-8 bounds (**Thrown**). `x in s` is `contains` ([#183](https://github.com/jose-compu/crisp/issues/183)). See `examples/strings`.
- **Prelude `std.vec`:** `contains`, `join`, in-place `sort` / `dedup`, `windows`, `x in xs`, and `==` with equality checking ([#193](https://github.com/jose-compu/crisp/issues/193)). See `examples/vec_helpers`.
- Diagnostics **E0097** (no equality), **E0098** (no order), **E0099** (invalid `in` rhs).

### Changed

- `some(v)` / `none` calls and `some(pat)` / `none` match patterns emit Rust `Option` (minimal support for `find`).

## [1.13.0] — 2026-12-13

### Added

- **Module-level constants:** `NAME = expr` and `pub NAME = expr` at module scope. Constants are typed in source order (`module::NAME`), importable with `use`, and read like values. Literal `int` / `float` / `bool` / `str` emit `pub const NAME: T` (`str` as `&str`); other initializers (vec, arithmetic, interpolation, calls) emit `static NAME: LazyLock<T>`. Forward references and cycles are unknown names; assigning to a constant is **E0095**; an initializer that may throw is **E0096** ([#185](https://github.com/jose-compu/crisp/issues/185)). See `examples/constants`.
- **Literal braces in strings:** `{{` and `}}` produce literal `{` / `}` (single-line and `"""` multiline). Raw strings `r"…"` lex as `RawString` / `ExprKind::RawStr` and never interpolate. `r#"…"#` remains **E0011** ([#181](https://github.com/jose-compu/crisp/issues/181)). See `examples/literal_braces`.
- LSP: hover, inlay type hints, and call/ident walks cover constant items.

### Changed

- `ConstDef` gains `is_pub`; `CirItem::Const` / `CirConstStorage` and `TypedCrate::consts` / `literal_consts` carry constants through CIR and emit.

## [1.12.0] — 2026-12-12

### Added

- Optional `[package] cargo_name` in `crisp.toml`: emitted `target/rust/Cargo.toml` `[package].name` uses `cargo_name` when set; Crisp project `name`, `crisp.lock`, CIR, `[[bin]]` / `[lib]`, and `use {crate}::*` paths stay on `name`. Empty string rejected at manifest parse ([#177](https://github.com/jose-compu/crisp/issues/177)). See `examples/cargo_name`.

### Changed

- **CI:** PR jobs use affected-crate selection via `scripts/affected-crates.sh` with global-path fallback; scheduled / merge-queue / maintainer full dispatch keep full `nextest`; opt-in hooks and daily full on `main` ([#198](https://github.com/jose-compu/crisp/issues/198), [#199](https://github.com/jose-compu/crisp/issues/199)).

## [1.11.3] — 2026-12-10

### Changed

- **CI:** `Swatinem/rust-cache`, `cargo nextest`, one `cargo build` per OS job before clippy + tests, PR concurrency with cancel-in-progress, single required aggregate job `ci-ok`, `merge_group` + full suite on `main`. Ubuntu suite wall ~3.5m (baseline); MSRV job runs `check` + clippy on every PR and full `nextest` on `main` / merge queue only (MSRV coverage unchanged on trunk).

## [1.11.2] — 2026-12-10

### Fixed

- Early `return` inside `while` / `for` / `loop` lowers to Rust `return` and exits the **enclosing function** (a lambda’s `return` exits the lambda), including fallible `return Ok(…)`. No longer dropped as `Unit` ([#182](https://github.com/jose-compu/crisp/issues/182)). See `examples/early_return`.
- Parser: `for x in xs { … } -expr` keeps `-expr` as the block tail, not a postfix call on the `for` ([#182](https://github.com/jose-compu/crisp/issues/182)).

### Changed

- ROADMAP / docs: note [**lacan-scan**](https://github.com/jose-compu/lacan-scan) `lacan_shim` porting ([#194](https://github.com/jose-compu/crisp/issues/194)) needs loop `return` for faithful “first match wins” walkers ([#182](https://github.com/jose-compu/crisp/issues/182#issuecomment-7332031552)).

## [1.11.1] — 2026-11-06

### Fixed

- Explicit `use shim { path_is_file }` (and other OS prelude names: `path_join`, `path_parent`, `cwd`, `env_var`, …) **shadows** the prelude instead of a span-less **E0038**. A real clash between two `use`s still is **E0038**, now naming both modules and the `use` line ([#173](https://github.com/jose-compu/crisp/issues/173)). See `examples/prelude_shadow`.

## [1.11.0] — 2026-11-03

### Added

- Implicit JSON object literals `{ k: v }` and JSON array literals `[…]` in a JSON checking position (param / return / `extern rust` `json` slot). Emit `serde_json::json!(…)`; `none` → null ([#166](https://github.com/jose-compu/crisp/issues/166), [#169](https://github.com/jose-compu/crisp/issues/169)). See `examples/json_literals`.
- `extern rust` accepts `json` / `serde_json::Value` (emitted as `serde_json::Value`). `map`, records, `vec<vec<T>>`, and ndarray stay **E0090** ([#168](https://github.com/jose-compu/crisp/issues/168)).
- Fixed arrays `[T; N]` type syntax and matching-length literals (leftover from [#159](https://github.com/jose-compu/crisp/issues/159)). Unannotated `[1.0, 2.0]` stays a growable `vec` ([#167](https://github.com/jose-compu/crisp/issues/167)). See `examples/fixed_arrays`. Wrong length is **E0094**; non-JSON values in a JSON slot are **E0093**.

## [1.10.0] — 2026-10-15

### Added

- Range index `xs[lo..hi]` on `vec<T>` copies a subrange to a new `vec<T>` (`xs[(lo) as usize..(hi) as usize].to_vec()`). Not a borrowed view. `[T; N]` literals stay later ([#159](https://github.com/jose-compu/crisp/issues/159)). See `examples/vec_ops`.
- `extern rust` accepts `vec<str>` (`&[String]` / `Vec<String>`) and `vec<bool>` (`&[bool]` / `Vec<bool>`). `map`, records, `vec<vec<T>>`, and ndarray stay **E0090** ([#158](https://github.com/jose-compu/crisp/issues/158)). Nested type apps `vec<vec<T>>` parse (`>>` closes two `>`). See `examples/path_dep`.
- Trait impls must match the trait method set and signatures (**E0092**). `dyn Trait` is an explicit unsupported diagnostic (**E0091**), not silent emit. Default method bodies remain (`examples/trait_defaults`) ([#59](https://github.com/jose-compu/crisp/issues/59)).

## [1.9.0] — 2026-09-13

### Added

- `extern rust` accepts `vec<float>` / `vec<int>` (call emit `.as_slice()`, owned return `Vec<f64>` / `Vec<i64>`). `map` and other types stay **E0090** ([#153](https://github.com/jose-compu/crisp/issues/153)). See `examples/path_dep`.
- Prelude OS scalars: `env_var` / `env_or` / `cwd`, `path_join` / `path_parent` / `path_is_file` / `path_is_dir`, `fs_write` / `create_dir_all` (plus existing `read_to_string`). Fallible items use ambient `CrispError` ([#151](https://github.com/jose-compu/crisp/issues/151)). See `examples/os_scalars`.
- `src/lib.crp` emits Cargo `[lib]` (no dummy `[[bin]]`). `crisp run` on a lib-only crate errors; `crisp test` / `check` work ([#152](https://github.com/jose-compu/crisp/issues/152)). See `examples/lib_root`.

## [1.8.1] — 2026-08-18

### Fixed

- `n as float + expr` is `(n as float) + expr`; `+` is not a trait bound on the cast target ([#140](https://github.com/jose-compu/crisp/issues/140)).
- Unbraced `else (…)/den` then a following `((i as float)+…)` is a sibling statement, not a postfix call of `den` ([#145](https://github.com/jose-compu/crisp/issues/145)).
- Index emit parenthesizes the index: `xs[(s * n + i) as usize]` ([#142](https://github.com/jose-compu/crisp/issues/142)).
- `let mut` / `mut` params for `xs[i] = v` when the base is a `vec` or an `IndexAssign` target ([#141](https://github.com/jose-compu/crisp/issues/141)).
- `crisp test` harness emits `xs.len()` / `.push` / `Vec::new()`, matching production ([#144](https://github.com/jose-compu/crisp/issues/144)).
- Nested-module `test` items are appended to that module’s `.rs` so private helpers are visible ([#143](https://github.com/jose-compu/crisp/issues/143)).
- Function stubs are keyed `{module}::{name}`, so private helpers of the same name in sibling modules do not unify ([#146](https://github.com/jose-compu/crisp/issues/146)).

## [1.8.0] — 2026-08-17

### Fixed

- Chained `else if` parses as a nested If else-branch (then-form and brace-form), not as an If used as the condition ([#117](https://github.com/jose-compu/crisp/issues/117)). See `examples/loops`.
- Record / shape / type fields accept optional commas (and trailing commas); newlines remain valid ([#111](https://github.com/jose-compu/crisp/issues/111)). See `examples/shapes`.
- Parse and lex errors report `file:line:col` with a source snippet; the byte offset is a note ([#109](https://github.com/jose-compu/crisp/issues/109)).
- Unary `-` on a float stays `float`; float `assert_eq` parenthesizes the RHS (`(left - (right)).abs() < 1e-9`) ([#113](https://github.com/jose-compu/crisp/issues/113)).
- `int` widens to `float` in a checking position (annotated param, field, return, or a binop whose other operand is already `float`). Int literals in a float slot emit as float literals. Postfix `as float` / `as int`. Non-literal `int` → `float` is **W0087** (silence with `as float`). `float` never narrows implicitly ([#112](https://github.com/jose-compu/crisp/issues/112)).
- Records whose fields are all `Copy` derive `Copy`; other records clone at `:=` when the source is used again ([#118](https://github.com/jose-compu/crisp/issues/118)).
- `crisp test` call arguments follow CIR ownership modes (same as production emit). Nested owned calls and idents are not wrapped in an extra `&` ([#114](https://github.com/jose-compu/crisp/issues/114)).

### Added

- `new` / `push` / `len` infer `vec<T>` from use; `[1.0, 2.0]` is a growable vec literal. Emit `Vec::<T>::new()` / `vec![…]`. Unconstrained `new()` is **E0088** ([#119](https://github.com/jose-compu/crisp/issues/119)). See `examples/vec_ops`.
- Indexing `xs[i]` / `xs[i] = v` on `vec<T>` (`i: int`, emit `xs[i as usize]`, bounds-checked panic) ([#120](https://github.com/jose-compu/crisp/issues/120)).
- Prelude `exp` / `sin` / `cos` / `tanh` / `sqrt` (`(float) -> float`, emit `f64::{…}`) ([#115](https://github.com/jose-compu/crisp/issues/115)). See `examples/math`.
- `extern rust crate { item(…) -> … }` (and `src/*.crpi` sidecars) declare scalar signatures for `rust = true` imports. Undeclared calls are **E0089**. A wrong signature is a user assertion (**E0090**), not a crisp bug. `serde_json` / `ureq` stay special-cased ([#116](https://github.com/jose-compu/crisp/issues/116)). See `examples/path_dep`.

## [1.7.3] — 2026-08-17

### Added

- `crisp.toml` `[dependencies]` accepts Cargo **path** deps (`local_core = { rust = true, path = "../local_core" }` or `{ path = "vendor/local_core" }`, which implies `rust = true`). Emit rewrites the path relative to `target/rust/` so Makefile inject is not required ([#105](https://github.com/jose-compu/crisp/issues/105)). See `examples/path_dep`.

### Fixed

- `crisp run` / `check` / `build` / `test` invoke cargo with `--manifest-path target/rust/Cargo.toml` and **cwd = crate root** (the directory with `crisp.toml`), not `target/rust`. Relative `.git` / metadata / `git` lookups work; `CRISP_CRATE_ROOT` is set to the absolute crate root ([#106](https://github.com/jose-compu/crisp/issues/106)).

## [1.7.2] — 2026-08-17

### Fixed

- Binop emit keeps source grouping: `(lo + hi) / 2` is no longer `lo + hi / 2` ([#99](https://github.com/jose-compu/crisp/issues/99)).
- Nested `use` of types/enums emits `crate::fail::a::Verdict` the same way functions already used `crate::` ([#100](https://github.com/jose-compu/crisp/issues/100)). See `examples/nested_types` and `examples/nested_math` (`use math.vector { Vec2 }`).
- String `match` arms are kept (`"ch4" =>`) and matched via `AsRef::<str>`, not rewritten to `_` ([#101](https://github.com/jose-compu/crisp/issues/101)).
- `crisp test`: unique `fn` names per module; `assert_eq` on bool/str/comparisons is `assert_eq!` even when a nested float is present; nested `trait Show` is `pub`; call-result args are borrowed like CIR ([#102](https://github.com/jose-compu/crisp/issues/102)).

## [1.7.1] — 2026-08-17

### Fixed

- Nested-module `use` emits `crate::math::…` so rustc does not look up an external crate (`E0433`, [#93](https://github.com/jose-compu/crisp/issues/93)). `examples/nested_math` now has a sibling nested file that imports another nested module. Unannotated `twice(x) = scale(x, 2.0)` infers `float` even when `math.double` is typechecked before `math.scale`.
- Float `**` and float literals emit `as f64` / `_f64`, so `.powf` is not called on `{float}` (`E0689`, [#94](https://github.com/jose-compu/crisp/issues/94)).
- Interpolation `{expr}` spans are remapped to the outer file, so **E0035** points at the string, not the first `use` ([#95](https://github.com/jose-compu/crisp/issues/95)).
- Assignment in `if` / `while` expressions typecks as `Unit` and lowers to CIR. A `while { … }` followed by a parenthesized tail is a sibling statement, not a call of the loop ([#96](https://github.com/jose-compu/crisp/issues/96)). Remaining unify failures at a call site include a source caret (**E0041**).

## [1.7.0] — 2026-08-17

### Added

- First-class **function values** (#72): `|x| …` and named items are the same callable kind. CIR + Rust emit (`move` closures / `impl Fn`); `examples/closures`.
- Implicit-closure sugar: holes `apply(_ * 2, n)`, trailing last-arg `run { |x| x * 2 }`, field sections `.name`, method sections `.magnitude()` / `.scale(2.0)` (#87–#89). Extra method args are baked into the section. **E0085** hole arity; **E0086** misplaced `_`. Operator sections (`+ 1`) are not shipped.

## [1.6.1] — 2026-08-15

### Added

- Prelude **Add / Sub / Mul / Div** inferred from `+` `-` `*` `/` on generic `T` (emit `std::ops::*`, spec §15.4). `distance(a: HasPosition<T>, …)` works for int and float (`examples/shapes_generic`).
- Keep `T`, infer the constraint, reject the instantiation (#84, [@aurelianito](https://github.com/aurelianito)): typeck **E0084** when a concrete call site does not satisfy inferred bounds (`HasPosition<str>`, `add("a","b")`). Unique method use on generic `T` infers a nullary trait bound (`label(x: T) = x.show()` → `T: Show`; `examples/show_trait`). Parametric `HasPosition<T>` with user `Measure` methods (`examples/shapes_user`).
- `crisp test` accepts several crate paths; a pasted `and` (or a repeated `crisp test`) is ignored.

## [1.6.0] — 2026-08-15

### Added

- Generics end-to-end. **Prefer implicit binders:** unbound type names become parameters (`id(x: T)`, `type Pair = { left: A, right: B }`, `shape Boxy = { value: T }`). `<>` is a pin (`id<T>(x: T)`). Applications still use `<>` (`Pair<int, str>`, `Boxy<int>`). Explicit `<T>` that shadows a type is E0049 (#70, #71, #75, #78).
- Infer omitted `impl Trait for Type` args (`impl Wrapper for IntBox` → `Wrapper<int>`) and emit `+` constraint lists (`HasName + HasId`) (#77).
- Polymorphism is a publication artifact: unannotated `id(x) = x` generalizes when free vars remain; crate-internal single-use items monomorphize; `pub` schemes freeze in `crisp.lock` (E0080 on drift) (#76).
- Generics defaults: value restriction (no generalizing `mut` / locals); `reveal types` shows `id<T: Clone>(x: T) -> T`; hidden `T: Clone` is the emit/lock contract (#78).
- Examples: `examples/generics_implicit` (preferred), `examples/generics`, `examples/shapes_generic`, `examples/generics_pub`.

### Notes

- First-class closures (#72) move to **v1.7.0**.
- Remaining generics gaps: anonymous `{ value: T }` params, `where` / HRTB/GATs, nested `>>` lexer.

## [1.5.2] — 2026-08-14

### Changed

- CLI binary **`crpc` → `crisp`**; crates.io package **`crisp-crpc` → `crisp-lang`**. Docs, scripts, and tests updated (#68).
- Workspace version **1.5.1 → 1.5.2** so crates.io can republish after the rename (1.5.1 already occupied the index for early crates) (#66).

### Added

- crates.io publish prep: workspace `homepage` / `repository` inheritance, [CRATES_IO.md](docs/CRATES_IO.md), `scripts/publish-crates.sh` (#66).

## [1.5.1] — 2026-08-13

### Added

- Loop constructs end-to-end (spec §6.3): `while`, `for … in`, `loop`, `break` / `break <expr>`, `continue` — typeck, CIR, Rust emit, probe emit (`examples/loops`).
- Parser: disable struct-literal greed in `if` / `while` / `for` heads so `while i < n { … }` parses (Rust-style restriction).
- `mut:=` bindings now emit `let mut` in CIR/Rust (needed for loop counters).

### Notes

- `for` MVP iterates Crisp `vec` (`Vec<i64>`) via `.iter().copied()`. `enumerate`, labeled breaks, and non-vec iterators remain future work.
- Still open: crates.io (#66), repo visibility (#58); trait bounds/`dyn` remain partial (#59).

## [1.5.0] — 2026-08-12

### Added

- Absorb known Rust `Result` APIs into Crisp ambient errors: `.map_err(|e| CrispError::Thrown(...))?` for `serde_json` / `ureq` imports (#55).
- `#[derive(Debug)]` on generated `CrispError` so fallible `main` can return `Result<(), CrispError>`.

### Changed

- Workspace version **1.5.0** — first public release track.
- Docs / site framing for public launch; use-case pages with longer example snippets and GitHub links.
- [KNOWN_LIMITATIONS](docs/KNOWN_LIMITATIONS.md) updated for Result absorption.

### Notes

- Remaining v1.5.0 board items after start PR: stdio LSP (#56), editor package (#57), trait polish (#59), shapes (#61), crates.io (#60). Visibility flip: (#58).

## [1.4.1] — 2026-08-12

### Changed

- Public-preview hygiene: CI badge, README motto + Result sharp-edge callout, homepage/topics for GitHub Pages.
- [KNOWN_LIMITATIONS](docs/KNOWN_LIMITATIONS.md) brought current for v1.4 (Show/Eq/Ord, net/http, interop `.expect`).
- [RELEASE.md](docs/RELEASE.md) / [CONTRIBUTING.md](CONTRIBUTING.md) public checklist updated; deferred work under milestone [v1.5.0](https://github.com/jose-compu/crisp/milestone/6).
- Workspace version bump to **1.4.1**.

### Notes

- Repository visibility flip remains a maintainer action ([#58](https://github.com/jose-compu/crisp/issues/58) · milestone [v1.4.1](https://github.com/jose-compu/crisp/milestone/7)).

## [1.4.0] — 2026-08-12

### Added

- TypeScript-style Rust crate imports: bare `use serde_json { … }` when the crate is a `rust = true` dependency; `use rust.<crate>` / `use rust::<crate>` kept as aliases (`E0044`–`E0047`, `ResolvedRustImport`) (#41).
- **W0048** when a Crisp module and a Rust dep share a name: bare `use` binds the module; `use rust.<name>` selects the crate.
- Examples: `examples/rust_import`, `examples/rust_shadow`.
- Typeck/emit stubs for imported Rust fns (`serde_json`, `ureq`); Result APIs emit `.expect(...)` until Crisp `?` absorbs Rust errors.
- `trait` / `impl Trait for Type` through typeck → CIR → emit (`examples/show_trait`) (#50).
- Prelude **Show / Eq / Ord** shims (§15.4): emit Crisp traits + Rust `Display` / `PartialEq`+`Eq` / `Ord` bridges; methods `show` / `equal` / `compare` (`examples/std_traits`) (#27).
- **std.net.parse_ip** shim + **ureq** HTTP GET via `rust = true` (`examples/net_http`) (#28).
- VS Code / Cursor TextMate extension for `.crp` (`editors/vscode-crisp`).
- Beginner-oriented `reveal` documentation (QUICKSTART §10).
- CIR/emit: `&&` / `||` / `!=` / `<=` / `>=` binary ops (no longer mis-lowered to `+`).

### Notes

- Rust `Result` from imported crates still uses `.expect(...)` (follow-up for `?` absorption).
- Full Crisp `std.http` server API (§20) remains deferred; #28 ships thin re-exports.

## [1.3.0] — 2026-08-12

### Added

- CI: Ubuntu + macOS matrix; dedicated MSRV **1.85** job; `rust-toolchain.toml` (stable + rustfmt/clippy) (#23).
- `reveal` CLI: richer `--help` / subcommand docs and clearer path errors (#19).
- QUICKSTART: full `reveal` command table (§16 fidelity notes) and `crisp-lsp` analysis-API usage (#18, #19).
- Inherent `impl Type` methods end-to-end: typeck, ownership/errors/regions, CIR `AssocCall`/`MethodCall`, emit (`&self`) (#20).
- Examples: `vec2_methods` (nested + methods), `point_impl`, `feature_gallery` (nested + enums + methods).

### Changed

- Document `crisp-lsp` as analysis-API-only until a stdio host ships (#18).
- CONTRIBUTING: install `reveal` via `-p crisp-lang` only (library `crisp-reveal` is not installable as a binary).
- Multi-module emit writes main-module structs/enums/impls (not only functions).
- Test harness emits instance/associated method calls (no more `unknown()`).

### Notes

- `trait` / `impl Trait for Type` deferred to [#50](https://github.com/jose-compu/crisp/issues/50) (v1.4.0).

## [1.2.0] — 2026-08-09

### Added

- Publication readiness docs: CONTRIBUTING, SECURITY, known limitations, error catalog, spec/impl delta, release process.
- Dual-license files (`LICENSE-MIT`, `LICENSE-APACHE`).
- Web documentation site on branch `docs` (folder `docs/`; see #39).
- Struct field access on function parameters when the field uniquely identifies a struct (`E0043` when ambiguous) (#12).
- Enum unit/tuple variants + qualified `match` patterns (`Color.Red`, `Color.Custom(...)`); example `examples/enums` (#11, #34).
- `bool` literals in CIR/emit.
- Module stub pre-pass so mutual `use` across files resolves reliably (#13).
- Nested module paths (`math.vector`) emit a real Rust `mod` tree; example `examples/nested_math` (#35).
- Diagnostic UX: source snippets, caret, notes/help; unresolved-name module hints; match/`->` parse help (#22).
- CIR/Rust emit insta pins for `hello` and `math` (#25).
- Test harness: `test_` prefix for emitted tests; float assert epsilon (#17).

### Changed

- Shapes: parse remains, resolve rejects with **E0039** (unsupported) for defs, bounds, and named shape types (#21).
- Ownership probe emit hardened so `inventory` and related examples pass `crisp check` (#14).

## [1.1.0] — 2026-06

### Added

- Complex examples: `inventory`, `workshop`, `vec_ops`, `fallible_chain`, `async_spawn`, `unsafe_math`, `data_pipeline`, `abnormal_suite`, `design_patterns`, `float_demo`.
- Spec v0.2 abnormal-path tests (`spec_abnormal_v2`, lexer/parser abnormal suites).
- Float arithmetic in typeck; float literals and `**` (`.powf`) in CIR/emit.
- LSP analysis API (hover, inlay hints, call overlays, code lenses).

### Fixed

- `Vec::push` / `Vec::len` / `let mut` emit for `new()`.
- Ownership probe: `Ty::Var` → `_`; tighter borrow-check detection for `crisp check`.
- Clippy / rustfmt CI cleanliness (`-D warnings`).

## [1.0.0] — 2026-06

### Added

- Editor hardening: diagnostics formatting, fuzz smoke, conformance e2e matrix, criterion benches.
- Milestone 1.0 LSP analysis surface (spec §16.3).

## [0.9.0] — 2026-05

### Added

- Stdlib shims: `vec` (`new` / `push` / `len`), fs read stub, async/Tokio examples.
- Pattern matching, `spawn` / async-await, `extern "C"`, `unsafe` demos.
- `test` / `test_compile_fail` harness.

## [0.8.0] — 2026-05

### Added

- Tooling and package management: `crisp.toml`, sealed `crisp.lock`, dependency → Cargo.toml.

## [0.7.0] — 2026-04

### Added

- CIR generation and Rust emission pipeline (`crisp-cir`, `crisp-rust-emit`).

## [0.1.0] – [0.6.0]

Scaffold through ownership, regions, and error passes. See [ROADMAP.md](ROADMAP.md) for the full milestone history.

[Unreleased]: https://github.com/jose-compu/crisp/compare/v1.12.0...HEAD
[1.12.0]: https://github.com/jose-compu/crisp/compare/v1.11.3...v1.12.0
[1.11.3]: https://github.com/jose-compu/crisp/compare/v1.11.2...v1.11.3
[1.11.2]: https://github.com/jose-compu/crisp/compare/v1.11.1...v1.11.2
[1.11.1]: https://github.com/jose-compu/crisp/compare/v1.11.0...v1.11.1
[1.11.0]: https://github.com/jose-compu/crisp/compare/v1.10.0...v1.11.0
[1.10.0]: https://github.com/jose-compu/crisp/compare/v1.9.0...v1.10.0
[1.9.0]: https://github.com/jose-compu/crisp/compare/v1.8.1...v1.9.0
[1.8.1]: https://github.com/jose-compu/crisp/compare/v1.8.0...v1.8.1
[1.8.0]: https://github.com/jose-compu/crisp/compare/v1.7.3...v1.8.0
[1.7.3]: https://github.com/jose-compu/crisp/compare/v1.7.2...v1.7.3
[1.7.2]: https://github.com/jose-compu/crisp/compare/v1.7.1...v1.7.2
[1.7.1]: https://github.com/jose-compu/crisp/compare/v1.7.0...v1.7.1
[1.7.0]: https://github.com/jose-compu/crisp/compare/v1.6.1...v1.7.0
[1.6.1]: https://github.com/jose-compu/crisp/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/jose-compu/crisp/compare/v1.5.2...v1.6.0
[1.5.2]: https://github.com/jose-compu/crisp/compare/v1.5.1...v1.5.2
[1.5.1]: https://github.com/jose-compu/crisp/compare/v1.5.0...v1.5.1
[1.5.0]: https://github.com/jose-compu/crisp/compare/v1.4.1...v1.5.0
[1.4.1]: https://github.com/jose-compu/crisp/compare/v1.4.0...v1.4.1
[1.4.0]: https://github.com/jose-compu/crisp/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/jose-compu/crisp/releases/tag/v1.3.0
[1.2.0]: https://github.com/jose-compu/crisp/releases/tag/v1.2.0
[1.1.0]: https://github.com/jose-compu/crisp/releases/tag/v1.1.0
[1.0.0]: https://github.com/jose-compu/crisp/releases/tag/v1.0.0
[0.9.0]: https://github.com/jose-compu/crisp/releases/tag/v0.9.0
[0.8.0]: https://github.com/jose-compu/crisp/releases/tag/v0.8.0
[0.7.0]: https://github.com/jose-compu/crisp/releases/tag/v0.7.0
