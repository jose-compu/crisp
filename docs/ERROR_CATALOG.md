# Error catalog (`E00xx`)

User-facing Crisp toolchain errors use codes in the `E00xx`–`E009x` range. Prefer the rendered message; this table is a navigation aid.

| Code | Area | Meaning / recovery |
|------|------|-------------------|
| E0010 | parse | Unexpected token / invalid pattern — location is `file:line:col` |
| E0011 | lex | Unexpected character, unterminated string/comment, invalid number/escape |
| E0034 | resolve | Duplicate definition in a module — rename or remove one item |
| E0035 | resolve | Unresolved name — check spelling/`use`; help names the defining module when known |
| E0036 | resolve | Name is private — export with `pub` or import from the defining module |
| E0037 | resolve | Symbol not exported from module |
| E0038 | resolve | Two `use`s bind the same name from different modules — drop one or alias. Names both modules and the `use` span. An explicit `use` of a prelude name (`path_is_file`, `path_join`, `path_parent`, `cwd`, `env_var`, …) **shadows** the prelude ([#173](https://github.com/jose-compu/crisp/issues/173)). |
| E0039 | resolve | Reserved (was shapes-unsupported); data shapes are supported — see [#61](https://github.com/jose-compu/crisp/issues/61) |
| E0044 | resolve | `use rust…` crate missing from `[dependencies]` — add with `rust = true` ([#41](https://github.com/jose-compu/crisp/issues/41)) |
| E0045 | resolve | Dependency used via `use rust…` must set `rust = true` |
| E0046 | resolve | `use rust…` requires `{ item, … }` import list |
| E0047 | resolve | Invalid `use rust` path — expect `use rust.<crate> { … }` |
| E0049 | resolve | Generic parameter shadows a type of the same name — rename the param or drop the binder ([#75](https://github.com/jose-compu/crisp/issues/75), [#78](https://github.com/jose-compu/crisp/issues/78)) |
| W0048 | resolve | Warning: bare `use <name>` binds a Crisp module that shares a name with a `rust = true` dep — use `use rust.<name> { … }` for the crate |
| E0040 | typeck | Unknown type — annotate params/fields or fix struct name |
| E0041 | typeck | Unknown name |
| E0042 | typeck | Resolve error wrapped into typeck |
| E0043 | typeck | Ambiguous field on unresolved param type — annotate the parameter (`x: Item`) |
| E0084 | typeck | Instantiation does not satisfy an inferred bound on `T` (`T: Add` / `T: Show` from the body) — use a type that implements the capability, or avoid that operation ([#84](https://github.com/jose-compu/crisp/issues/84)) |
| E0085 | typeck | Implicit-closure hole count does not match the expected function arity — write `|x, y| …` ([#87](https://github.com/jose-compu/crisp/issues/87)) |
| E0086 | typeck | Hole `_` used where a function value is not expected — write `|x| …` or pass `_` as a function argument |
| E0087 | typeck | Invalid `as` target — only `int` and `float` ([#112](https://github.com/jose-compu/crisp/issues/112)) |
| E0088 | typeck | Cannot infer `vec` element type — pin (`-> vec<float> = new()`, or `push`) ([#119](https://github.com/jose-compu/crisp/issues/119)) |
| E0089 | typeck | Rust import not declared in `extern rust` — add a signature (`float`/`int`/`str`/`bool`/`json` or `vec<float>`/`vec<int>`/`vec<str>`/`vec<bool>`) ([#116](https://github.com/jose-compu/crisp/issues/116), [#153](https://github.com/jose-compu/crisp/issues/153), [#158](https://github.com/jose-compu/crisp/issues/158), [#168](https://github.com/jose-compu/crisp/issues/168)) |
| E0090 | typeck / emit | `extern rust` type is not `float`/`int`/`str`/`bool`/`json`/`vec<float>`/`vec<int>`/`vec<str>`/`vec<bool>` or an opaque `type` declared in an `extern rust` block ([#178](https://github.com/jose-compu/crisp/issues/178)), or rustc rejected the declared signature (user assertion, not a crisp bug) ([#116](https://github.com/jose-compu/crisp/issues/116), [#153](https://github.com/jose-compu/crisp/issues/153), [#158](https://github.com/jose-compu/crisp/issues/158), [#168](https://github.com/jose-compu/crisp/issues/168)) |
| E0091 | typeck | `dyn Trait` is not supported — write a generic bound (`T: Trait`) or a concrete type ([#59](https://github.com/jose-compu/crisp/issues/59)) |
| E0092 | typeck | `impl Trait for Type` extra method, missing required method, or signature mismatch ([#59](https://github.com/jose-compu/crisp/issues/59)) |
| E0093 | typeck | Value is not allowed in a JSON slot — use str/int/float/bool/none, `{ k: v }`, or `[…]` ([#166](https://github.com/jose-compu/crisp/issues/166), [#169](https://github.com/jose-compu/crisp/issues/169)) |
| E0094 | typeck | Fixed array literal length does not match `[T; N]` ([#167](https://github.com/jose-compu/crisp/issues/167)) |
| E0095 | typeck | Assignment to a module constant — constants are immutable; shadow with a local (`X mut:= …`) ([#185](https://github.com/jose-compu/crisp/issues/185)) |
| W0087 | typeck | Non-literal `int` → `float` may lose precision above 2^53 — write `as float` to silence ([#112](https://github.com/jose-compu/crisp/issues/112)) |
| E0050 | ownership | Ownership contradicts explicit annotation — adjust `own`/`&`/`&mut` or usage |
| E0051 | ownership | Ownership analysis failed |
| E0052 | ownership | Resolve error during ownership |
| E0053 | ownership | Type error during ownership |
| E0054–E0056 | emit/resolve | Ownership/type/resolve errors during rustc fallback resolution |
| E0057 | emit | Could not produce borrow-checking probe Rust — often a **compiler bug** or incomplete probe; file an issue with `crisp check` output |
| E0058 | emit | rustc unavailable; fallback skipped |
| E0060–E0062 | regions | Region assignment failures / wrapped ownership or type errors |
| E0070–E0073 | errors / CIR / LSP | Fallibility set mismatches, or pipeline wrap of resolve/type/region/error |
| E0096 | errors | Module constant initializer may throw — constants must not produce errors ([#185](https://github.com/jose-compu/crisp/issues/185)) |
| E0097 | typeck | Type has no equality (`PartialEq`) — `contains`, `in`, `==` on `vec<T>`, `dedup` ([#193](https://github.com/jose-compu/crisp/issues/193)) |
| E0098 | typeck | Type has no order (`Ord`) — `sort` on `vec<T>` ([#193](https://github.com/jose-compu/crisp/issues/193)) |
| E0099 | typeck | Right-hand side of `in` is not `str`, `vec<T>`, `set<T>` or `map<K, V>` ([#193](https://github.com/jose-compu/crisp/issues/193)) |
| E0100 | typeck | Bitwise, shift, or wrapping operator on a non-integer, or on two different widths ([#186](https://github.com/jose-compu/crisp/issues/186)) |
| E0101 | typeck | Constant shift count greater than or equal to the bit width ([#186](https://github.com/jose-compu/crisp/issues/186)) |
| E0102 | typeck | Invalid `regex(...)` pattern ([#184](https://github.com/jose-compu/crisp/issues/184)) |
| E0103 | typeck | Set element or map key type is not `str`, `int`, `uint`, `bool`, `char` or a fixed-width integer ([#180](https://github.com/jose-compu/crisp/issues/180)) |
| E0104 | typeck | Set or map function called on another type (for example `insert` on a `vec`), or `for` over a `set` / `map` (use `to_vec` / `keys`) ([#180](https://github.com/jose-compu/crisp/issues/180)) |
| E0105 | typeck | Field or method access on an opaque `extern rust` type; pass the handle to a declared extern function instead ([#178](https://github.com/jose-compu/crisp/issues/178)) |
| E0074 | resolve / CIR / LSP | Resolve error (also used as wrap code in several crates) |
| E0080 | seal | `crisp.lock` drift or missing/stale sealed API entry — including a changed `pub` generic scheme (`identity<T: Clone>…`); regenerate lock or restore the pinned API ([#76](https://github.com/jose-compu/crisp/issues/76)) |
| E0081 | tests | Runtime `cargo test` failed for injected tests |
| E0082 | tests | `test_compile_fail` unexpectedly passed analysis |
| E0083 | tests | `test_compile_fail` failed for the wrong reason |

## Notes

- Spec §17.4 examples may disagree on a few code numbers; see [SPEC_IMPL_DELTA.md](SPEC_IMPL_DELTA.md).
- A `rustc` error on **emitted** project code after a successful Crisp analysis is defined as a **`crisp` bug**, not a user error (spec §0.4).
