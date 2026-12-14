# Spec vs implementation delta (v0.2.0-draft ↔ crisp 1.10.0)

This document records known differences between [CrispLang-SPECS-0.2.0.md](spec/CrispLang-SPECS-0.2.0.md) and the current bootstrap compiler. It is not exhaustive; see also [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) and abnormal-path tests.

## Status claims

| Spec / docs | Reality |
|-------------|---------|
| Spec status “Abstract Design Specification” / draft | Still draft; not a frozen language standard |
| ROADMAP “spec-complete bootstrap” at 1.0 | Overstates remaining trait/shape/enum/stdlib gaps; prefer “bootstrap shipped with known gaps” |

## Error codes

| Topic | Spec | Implementation |
|-------|------|----------------|
| Ownership contradiction | §17.4 examples may show `E0042` | Ownership pass uses **`E0050`** (`crisp-ownership`) |
| Unknown name | May cite resolve codes | Resolve **`E0035`**; typeck often wraps as **`E0041`** / **`E0042`** |

## Analysis surface of `crisp check` / `test_compile_fail`

- `crisp check` runs resolve, typeck, ownership (+ rustc probe fallbacks), regions, error pass, sealed verify.
- `test_compile_fail` harness typically runs **typecheck-oriented** failure (not always full ownership/error passes). See `crates/crisp-rust-emit/src/test_harness.rs`.

## Language features (high level)

| Feature | Spec | Impl (through 1.10.0) |
|---------|------|--------------|
| Structs, defaults, sealed lock | §3.3, §12.5 | Working; examples |
| Float + `**` | §3, operators | Working (recent); examples `math` / `float_demo` |
| Enums + variant match | §3.3.2, §6.2, §10 | Working for unit/tuple variants + qualified patterns (`examples/enums`); exhaustiveness / recursive polish TBD |
| Inherent `impl Type` methods | §5.4 | Working (`examples/vec2_methods`, `point_impl`); associated `new` + `self` methods |
| Traits / `impl Trait for` | §3.6 | Method traits + literal/simple defaults (`examples/show_trait`, `trait_defaults`); method set/signatures **E0092**; `dyn Trait` **E0091** — [#59](https://github.com/jose-compu/crisp/issues/59). Generic trait bounds remain limited. |
| Rust crate imports | §14.2 / §18.2 | Parse + resolve + call emit: bare `use crate { … }` when `rust = true`; `use rust.` alias; W0048 on name shadow; stubs for `serde_json` / `ureq`; known Result APIs → `CrispError::Thrown` + `?` (#55). **Path deps** (`path = "…"`) rewrite into `target/rust/Cargo.toml` (#105, `examples/path_dep`). **`extern rust crate { … }`** / `.crpi` sidecars type remaining imports as `float`/`int`/`str`/`bool`/`json` / `vec<float>` / `vec<int>` / `vec<str>` (`&[String]`) / `vec<bool>` (`&[bool]`) (+ `!`); vec params emit `.as_slice()` ([#153](https://github.com/jose-compu/crisp/issues/153), [#158](https://github.com/jose-compu/crisp/issues/158), [#168](https://github.com/jose-compu/crisp/issues/168)); undeclared is E0089; rustc mismatch is E0090 ([#116](https://github.com/jose-compu/crisp/issues/116)). JSON `{ k: v }` / `[…]` in a `json` slot emit `serde_json::json!` ([#166](https://github.com/jose-compu/crisp/issues/166), [#169](https://github.com/jose-compu/crisp/issues/169), `examples/json_literals`). |
| Closures / lambdas | §5.3 | Function values + implicit sugar (holes, trailing last-arg, `.field`, `.m()`) — `examples/closures` (#72, #87–#89). No operator sections; no `dyn Fn` |
| Shapes | §3.5 | Data shapes + parametric `shape Name<T>` (`examples/shapes`, `examples/generics`, `examples/shapes_generic`); method/anonymous shapes still limited ([#61](https://github.com/jose-compu/crisp/issues/61), [#70](https://github.com/jose-compu/crisp/issues/70)) |
| User generics | §3 / §5 | **Prefer implicit binders** (`examples/generics_implicit`) — [#75](https://github.com/jose-compu/crisp/issues/75); explicit pins (`examples/generics`) — [#71](https://github.com/jose-compu/crisp/issues/71); inferred `impl Trait for Type` args + `+` bounds — [#77](https://github.com/jose-compu/crisp/issues/77); unannotated `id(x)=x` generalizes; internal single-use monomorphizes; `pub` schemes seal in `crisp.lock` (`examples/generics_pub`) — [#76](https://github.com/jose-compu/crisp/issues/76); value restriction + reveal `T: Clone` — [#78](https://github.com/jose-compu/crisp/issues/78). Remaining: anonymous `{ value: T }` params, `where` / HRTB/GATs |
| Channels | §11.4 | Not implemented |
| Std Show/Eq/Ord | §15.4 | Prelude shims + Display/PartialEq/Ord bridges (`examples/std_traits`) — [#27](https://github.com/jose-compu/crisp/issues/27). Add/Sub/Mul/Div inferred from operators on `T`; typeck E0084 on bad instantiations; unique method → nullary trait bound (`examples/shapes_generic`, `examples/show_trait`, `examples/shapes_user`) — [#84](https://github.com/jose-compu/crisp/issues/84) |
| Std net/http | §15.2 | `std.net.parse_ip` + thin `ureq` GET (`examples/net_http`); full `std.http` server API deferred — [#28](https://github.com/jose-compu/crisp/issues/28) |
| Nested modules | §12 | Resolve + emit nest `a.b` as `mod a` / `a/b.rs`; intra-crate functions and types use `crate::` (`examples/nested_math`, `examples/nested_types`) |
| Loops | §6.3 | `while` / `for` / `loop` + `break`/`continue` / value `break` (`examples/loops`); `for` MVP over i64 `vec` only; no labels / `enumerate` yet |
| `if` / `else if` | §6.1 | `if then else` and chained `else if` (then-form and brace-form) — [#117](https://github.com/jose-compu/crisp/issues/117); `examples/loops` |
| Record field separators | §3 | Commas optional in type/shape/literal fields; newlines still valid — [#111](https://github.com/jose-compu/crisp/issues/111) |
| Parse/lex diagnostics | §17.2–17.4 | `file:line:col` + caret; byte offset is a note (E0010/E0011) — [#109](https://github.com/jose-compu/crisp/issues/109) |
| Unary minus | §3 | `-2.0` stays `float`; CIR `Unary` + harness parenthesizes float `assert_eq` RHS — [#113](https://github.com/jose-compu/crisp/issues/113) |
| int / float mix | §3 | Checking-position `int` → `float`; postfix `as float` / `as int`; W0087 on non-literal widen; no implicit narrow — [#112](https://github.com/jose-compu/crisp/issues/112) |
| Record `:=` / Copy | §7, §0.1 | All-Copy records derive `Copy`; other records clone at `:=` when the source is reused — [#118](https://github.com/jose-compu/crisp/issues/118) |
| Test harness args | §19 | Call `&` follows CIR ownership (same as `emit_call_arg`), not an AST heuristic — [#114](https://github.com/jose-compu/crisp/issues/114) |
| Collections | §3 arrays, §15 `vec<T>` | `new`/`push`/`len` and `[1.0, 2.0]` infer `vec<T>` ([#119](https://github.com/jose-compu/crisp/issues/119)). Annotated `[T; N]` is a fixed array ([#167](https://github.com/jose-compu/crisp/issues/167), `examples/fixed_arrays`). `xs[i]` / `xs[i] = v` emit `xs[(i) as usize]` ([#120](https://github.com/jose-compu/crisp/issues/120), [#142](https://github.com/jose-compu/crisp/issues/142)); index writes are `let mut` / `mut` params ([#141](https://github.com/jose-compu/crisp/issues/141)). `xs[lo..hi]` copies to `vec<T>` via `.to_vec()` ([#159](https://github.com/jose-compu/crisp/issues/159)). |
| Cast / `else` newline | §3, §6.1 | `as float + expr` is a binop, not a bound ([#140](https://github.com/jose-compu/crisp/issues/140)). Unbraced `else` does not eat the next line as a call ([#145](https://github.com/jose-compu/crisp/issues/145)). |
| Nested tests / stubs | §12, §19 | Tests append to the defining module’s `.rs` ([#143](https://github.com/jose-compu/crisp/issues/143)). Fn stubs are `{module}::{name}` ([#146](https://github.com/jose-compu/crisp/issues/146)). Harness `len` is `.len()` ([#144](https://github.com/jose-compu/crisp/issues/144)). |
| Math prelude | §15 | `exp` / `sin` / `cos` / `tanh` / `sqrt` → `f64::{…}` ([#115](https://github.com/jose-compu/crisp/issues/115)). |
| `crisp run` cwd | §18.3 | Cwd is the Crisp crate root; cargo uses `--manifest-path target/rust/Cargo.toml`. `CRISP_CRATE_ROOT` is set (#106) |
| OS prelude | §15.2 / §16.2 | `env_var` / `env_or` / `cwd`, `path_join` / `path_parent` / `path_is_file` / `path_is_dir`, `fs_write` / `create_dir_all` / `read_to_string` — `examples/os_scalars` ([#151](https://github.com/jose-compu/crisp/issues/151)). Explicit `use` of those names shadows the prelude ([#173](https://github.com/jose-compu/crisp/issues/173), `examples/prelude_shadow`). No git / process spawn. |
| Crate `[lib]` | §18.1 | `src/lib.crp` emits `[lib]` `src/lib.rs`; lib-only crates have no dummy `main`. `crisp run` errors; `check` / `test` work (`examples/lib_root`, [#152](https://github.com/jose-compu/crisp/issues/152)). |
| `cargo_name` | §18.2 | Optional `[package] cargo_name` sets only emitted `target/rust/Cargo.toml` `[package].name`; Crisp `name`, lock, CIR, `[[bin]]` / `[lib]` unchanged ([#177](https://github.com/jose-compu/crisp/issues/177), `examples/cargo_name`). |
| Module constants | §2.7 | `NAME = expr` / `pub NAME = expr`: inferred in source order (forward refs / cycles are unknown names), importable via `use`; literal scalars and `str` emit Rust `const` (`&str`), other values `LazyLock`. Assign **E0095**, throwing initializer **E0096** ([#185](https://github.com/jose-compu/crisp/issues/185), `examples/constants`). |
| Literal braces / raw strings | §2.7 | `{{` / `}}` are literal braces (single-line and `"""`); `r"…"` is verbatim, no interpolation; `r#"…"#` stays E0011 ([#181](https://github.com/jose-compu/crisp/issues/181), `examples/literal_braces`). |
| Prelude `std.string` | §15 | Free functions: `contains`, `find`, `trim`, `split`, `lines`, ASCII case, `s[lo..hi]` owned slice with runtime bounds (**Thrown**); `some`/`none` option emit ([#183](https://github.com/jose-compu/crisp/issues/183), `examples/strings`). |
| Prelude `std.vec` helpers | §15 | `contains`, `join`, `sort`, `dedup`, `windows`, `x in xs`, `vec` `==` with **E0097**/**E0098** ([#193](https://github.com/jose-compu/crisp/issues/193), `examples/vec_helpers`). |

## Tooling: `reveal` (§16) and LSP (§16.3)

Beginner overview: [QUICKSTART §10](../QUICKSTART.md#10-inspect-what-the-compiler-inferred-reveal) (`crisp` = build/run; `reveal` = inspect inference).

| Spec command | Implementation |
|--------------|----------------|
| `reveal types` | Implemented (`reveal_types`) |
| `reveal ownership` | Implemented (+ rustc fallbacks) |
| `reveal lifetimes` | Implemented |
| `reveal errors` | Implemented |
| `reveal traits` | User traits + trait impls from CIR; shape traits when present |
| `reveal rust` | Implemented (crate entry via emit pipeline) |
| `reveal seal` | Implemented |
| `reveal expand` | Partial — signature + shallow body stubs |
| `reveal diff` | Partial — fn-name summary, not side-by-side |
| `reveal map` | Partial — coarse CIR notes |
| §16.3 LSP host | Stdio `crisp-lsp` binary (hover, inlays, diagnostics) + `CrispAnalysis` library (#56) |

CLI: `crates/crpc/src/reveal.rs` (binary from `-p crisp-lang`). Docs: QUICKSTART §10–§11, KNOWN_LIMITATIONS.

## Ownership probe (§7.6)

Probe emit covers floats, `format!` interpolation, and type defs for common cases. Non-borrow rustc failures on the probe are still not treated as §7.6 disagreements (`resolve.rs`). Residual gaps: [#14](https://github.com/jose-compu/crisp/issues/14).

## Tests that document deltas

- `crates/crisp-rust-emit/tests/spec_abnormal_v2.rs`
- `examples/abnormal_suite`
- Lexer/parser abnormal tests under `crates/crisp-lexer`, `crates/crisp-parser`
