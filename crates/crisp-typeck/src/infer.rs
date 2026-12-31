use crate::display::format_ty;
use crate::env::{TypeEnv, collect_free_vars, generalize, instantiate, scheme, substitute_var};
use crate::int_width::{IntegerFamily, fixed_int_bits, integer_family};
use crate::types::{InferContext, InferredSig, Scheme, Ty, is_arith_bound};
use crate::unify::{UnifyError, unify};
use crate::warning::TypeWarning;
use crisp_ast::Span;
use crisp_ast::count_holes;
use crisp_ast::expr::{BinaryOp, Block, Expr, ExprKind, FieldInit, Stmt, StringPart, UnaryOp};
use crisp_ast::ident::Ident;
use crisp_ast::is_hole_ident;
use crisp_ast::item::{ExternBlock, FunctionDef, ImplBlock, Item, SourceFile, TypeBody};
use crisp_ast::lift_holes;
use crisp_ast::pat::{Pat, PatKind};
use crisp_ast::ty::{Type, TypeKind};
use crisp_resolve::module::load_module_graph;
use crisp_resolve::stdlib::stdlib_fn_modules;
use crisp_resolve::{ResolvedRustImport, Resolver};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TypeError {
    #[error("unification error: {0}")]
    Unify(#[from] UnifyError),
    #[error("[E0040] unknown type `{name}`")]
    UnknownType { name: String, span: Span },
    #[error("[E0041] unknown name `{name}`")]
    UnknownName { name: String, span: Span },
    #[error("[E0042] resolve error: {0}")]
    Resolve(#[from] crisp_resolve::ResolveError),
    #[error(
        "[E0043] ambiguous field `{field}` on unresolved type; annotate the parameter (candidates: {candidates})"
    )]
    AmbiguousField {
        field: String,
        candidates: String,
        span: Span,
    },
    #[error("[E0084] cannot instantiate `{func}` with `{ty}`: `{ty}` does not implement `{bound}`")]
    UnsatisfiedBound {
        func: String,
        ty: String,
        bound: String,
        span: Span,
    },
    #[error(
        "[E0085] implicit closure has {found} hole(s) `_` but a function of {expected} parameter(s) is expected; write `|x, y| …`"
    )]
    HoleArity {
        expected: usize,
        found: usize,
        span: Span,
    },
    #[error(
        "[E0086] hole `_` is only valid where a function value is expected; write `|x| …` or use `_` as a call argument"
    )]
    HoleMisplaced { span: Span },
    #[error(
        "[E0087] cannot cast `{from}` as `{to}`; expected `int`, `float`, or fixed-width integer types"
    )]
    InvalidCast {
        from: String,
        to: String,
        span: Span,
    },
    #[error(
        "[E0088] cannot infer element type of `vec`; pin it (`xs: vec<float> := new()`, or `-> vec<int> = new()`)"
    )]
    UninferredVec { span: Span },
    #[error(
        "[E0089] `{item}` is not declared in `extern rust {crate_name}`; add a signature (`float`/`int`/`str`/`bool` or `vec<float>`/`vec<int>`/`vec<str>`/`vec<bool>`)"
    )]
    UndeclaredRustImport {
        crate_name: String,
        item: String,
        span: Span,
    },
    #[error(
        "[E0090] `extern rust` types must be `float`, `int`, `str`, `bool`, `json`, `vec<float>`, `vec<int>`, `vec<str>`, `vec<bool>`, or an opaque `type` declared in the block (`{found}` is not allowed)"
    )]
    InvalidExternRustTy { found: String, span: Span },
    #[error(
        "[E0093] `{found}` is not a JSON value; use str/int/float/bool/none, `{{ k: v }}`, or `[…]`"
    )]
    InvalidJsonValue { found: String, span: Span },
    #[error("[E0094] fixed array expected {expected} elements, found {found}")]
    ArrayLen {
        expected: u64,
        found: usize,
        span: Span,
    },
    #[error(
        "[E0091] `dyn {trait_name}` is not supported; use a generic bound (`T: {trait_name}`) or a concrete type"
    )]
    UnsupportedDyn { trait_name: String, span: Span },
    #[error("[E0092] {message}")]
    TraitImpl { message: String, span: Span },
    #[error("unification error: {message}")]
    UnifyAt { message: String, span: Span },
    #[error("[E0095] cannot assign to constant `{name}`")]
    ConstAssign { name: String, span: Span },
    #[error("[E0097] `{ty}` has no equality")]
    NoEquality { ty: String, span: Span },
    #[error("[E0098] `{ty}` has no order")]
    NoOrder { ty: String, span: Span },
    #[error("[E0099] right-hand side of `in` is not `vec<T>`, `set<T>`, `map<K, V>` or `str`")]
    InvalidInRhs { span: Span },
    #[error(
        "[E0103] `{ty}` cannot be a set element or map key (use `str`, `int`, `uint`, `bool`, `char` or a fixed-width integer)"
    )]
    InvalidCollectionKey { ty: String, span: Span },
    #[error(
        "[E0105] `{ty}` is an opaque `extern rust` type: `.{field}` is not declared; pass it to a declared `extern rust` function instead"
    )]
    OpaqueMember {
        ty: String,
        field: String,
        span: Span,
    },
    #[error("[E0104] {message}")]
    CollectionArg { message: String, span: Span },
    #[error(
        "[E0100] bitwise operands must have the same integer type (found `{left}` and `{right}`)"
    )]
    BitwiseMismatch {
        left: String,
        right: String,
        span: Span,
    },
    #[error("[E0101] shift amount {amount} is out of range for `{ty}` (width {width})")]
    BitShiftOutOfRange {
        ty: String,
        amount: u64,
        width: u32,
        span: Span,
    },
    #[error("[E0102] invalid regex pattern: {message}")]
    InvalidRegex { message: String, span: Span },
}

/// Inserted `int` → `float` (or explicit `as`) recorded for CIR / reveal (#112).
#[derive(Debug, Clone)]
pub struct NumericCoercion {
    pub span: Span,
    /// True when the source is an int literal (including `-2`). Emit a float literal, no lint.
    pub literal: bool,
    /// Explicit `as float` / `as int` — no W0087.
    pub explicit: bool,
    pub to_float: bool,
}

#[derive(Debug, Clone)]
pub struct TypedCrate {
    pub signatures: BTreeMap<String, InferredSig>,
    /// `TypeName` → `method` → signature key (`module::Type::method`).
    pub inherent_methods: BTreeMap<String, BTreeMap<String, String>>,
    /// Resolved `use <crate> { … }` / `use rust.<crate> { … }` imports (spec §14.2).
    pub rust_imports: Vec<ResolvedRustImport>,
    /// `module::Trait for Type` → inferred trait args when the impl omitted `<>` (#77).
    pub impl_trait_args: BTreeMap<String, Vec<Ty>>,
    /// Checking-position numeric coercions (#112).
    pub coercions: Vec<NumericCoercion>,
    pub warnings: Vec<crate::warning::TypeWarning>,
    /// Instantiated types of selected exprs (calls, array lits) for CIR emit (#119).
    pub expr_tys: HashMap<Span, Ty>,
    /// Per-module expression types to avoid cross-file Span collisions (#220).
    pub expr_tys_by_module: BTreeMap<String, HashMap<Span, Ty>>,
    /// `extern rust crate { item(...) }` signatures (#116 / #153).
    pub rust_externs: Vec<RustExternSig>,
    /// Rust paths of opaque `type` handles from `extern rust` blocks (`local_core::Tree`, #178).
    pub opaque_types: BTreeSet<String>,
    /// Module-level constants: `module::NAME` → type (#185).
    pub consts: BTreeMap<String, Ty>,
    /// Constants whose initializer is a plain literal (Rust `const`, not `LazyLock`, #185).
    pub literal_consts: BTreeSet<String>,
    pub inject_rust_deps: BTreeSet<String>,
    pub regex_statics: Vec<(String, String)>,
    pub regex_statics_by_module: BTreeMap<String, Vec<(String, String)>>,
    pub regex_call_ids: HashMap<Span, String>,
    pub walk_used: bool,
    /// Any `std.bytes` / `read_bytes` prelude call: emit the byte helpers (#188).
    pub bytes_used: bool,
}

/// Declared `extern rust` function used to type imported crate items (#116).
#[derive(Debug, Clone)]
pub struct RustExternSig {
    pub crate_name: String,
    pub item: String,
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub fallible: bool,
    pub span: Span,
}

impl TypedCrate {
    /// Look up the inferred type of an expression in `module` at `span` (#220).
    pub fn expr_ty_in(&self, module: &str, span: Span) -> Option<&Ty> {
        self.expr_tys_by_module
            .get(module)
            .and_then(|m| m.get(&span))
            .or_else(|| self.expr_tys.get(&span))
    }

    pub fn rust_call_fallible(&self, crate_name: &str, item: &str) -> bool {
        rust_import_returns_result(crate_name, item)
            || self
                .rust_externs
                .iter()
                .any(|s| s.crate_name == crate_name && s.item == item && s.fallible)
    }
}

#[derive(Debug, Clone)]
struct TraitMethodStub {
    params: Vec<(String, Option<Ty>)>,
    ret: Option<Ty>,
    has_default: bool,
}

#[derive(Debug, Clone)]
struct CallInst {
    args: Vec<Ty>,
    span: Span,
}

pub struct TypeChecker {
    ctx: InferContext,
    env: TypeEnv,
    structs: BTreeMap<String, BTreeMap<String, Ty>>,
    /// Named `shape` definitions (structural; also present in `structs` for field access).
    shapes: BTreeSet<String>,
    /// Type/shape name → declared type-parameter names (`Pair` → `["A", "B"]`).
    type_params: BTreeMap<String, Vec<String>>,
    /// Trait name → declared type-parameter names.
    trait_generics: BTreeMap<String, Vec<String>>,
    /// Rigid generic bindings in the current definition (`T` → `Named("T")`).
    generic_params: BTreeMap<String, Ty>,
    /// Enum name → variant name → payload field types.
    enums: BTreeMap<String, BTreeMap<String, Vec<Ty>>>,
    /// Trait name → method stubs (`self` filled at impl site).
    traits: BTreeMap<String, BTreeMap<String, TraitMethodStub>>,
    signatures: BTreeMap<String, InferredSig>,
    /// `TypeName` → `method` → signature key.
    inherent_methods: BTreeMap<String, BTreeMap<String, String>>,
    /// Stack of expected `break` value types for nested `loop` expressions (§6.3).
    loop_break_tys: Vec<Ty>,
    /// Fresh vars for omitted impl trait args (`module::Trait for Type`).
    impl_trait_fresh: BTreeMap<String, Vec<Ty>>,
    /// Finalized inferred impl trait args.
    impl_trait_args: BTreeMap<String, Vec<Ty>>,
    /// Call-site argument types for crate-internal specialization (#76).
    fn_instantiations: BTreeMap<String, Vec<CallInst>>,
    /// Named generics used in operators / unique trait methods (`T` → `Add` / `Show`).
    arith_named: BTreeMap<String, BTreeSet<String>>,
    /// Unannotated type vars used as bound subjects (mapped to names after generalization).
    arith_vars: BTreeMap<u32, BTreeSet<String>>,
    /// `TypeName` → traits implemented in this crate (`Point` → `Show`).
    trait_impls: BTreeMap<String, BTreeSet<String>>,
    coercions: Vec<NumericCoercion>,
    warnings: Vec<crate::warning::TypeWarning>,
    expr_tys: HashMap<Span, Ty>,
    expr_tys_by_module: BTreeMap<String, HashMap<Span, Ty>>,
    fn_vec_tys: Vec<(Span, Ty)>,
    extern_rust: BTreeMap<(String, String), RustExternSig>,
    undeclared_rust: BTreeMap<String, (String, String)>,
    /// Module currently being checked (`core.a`). Bare calls look up `{current}::{name}` (#146).
    current_module: String,
    /// Crisp `use path { name }` aliases for the module being checked (#146).
    imported: TypeEnv,
    /// Module-level constants: `module::NAME` → type, in source order (#185).
    consts: BTreeMap<String, Ty>,
    literal_consts: BTreeSet<String>,
    /// Local names in `imported` that are constants of another module (#185).
    imported_consts: BTreeSet<String>,
    /// Struct name -> defining module path (#223).
    struct_modules: BTreeMap<String, String>,
    /// Type names imported via `use` into `current_module` (#223).
    imported_types: BTreeSet<String>,
    /// Rust crates to inject into emitted `Cargo.toml` (#184 / #191).
    inject_rust_deps: BTreeSet<String>,
    /// `regex("literal")` hoists (`id`, pattern) for `LazyLock` emit (#184).
    regex_statics: Vec<(String, String)>,
    regex_statics_by_module: BTreeMap<String, Vec<(String, String)>>,
    regex_call_ids: HashMap<Span, String>,
    walk_used: bool,
    bytes_used: bool,
    /// Crisp name → Rust path for opaque `extern rust` types (#178).
    opaque_types: BTreeMap<String, String>,
}

impl TypeChecker {
    pub fn check_crate(crate_root: &Path) -> Result<TypedCrate, TypeError> {
        let resolved = Resolver::resolve_crate(crate_root)?;
        let graph = load_module_graph(crate_root)?;
        let mut checker = Self::new();
        checker.register_prelude();
        for node in graph.modules.values() {
            checker.collect_extern_rust(&node.ast)?;
        }
        checker.register_rust_imports(&resolved.rust_imports);
        for node in graph.modules.values() {
            checker.collect_types(&node.module_path, &node.ast);
        }
        // Stub every function into the env before checking bodies so modules that
        // sort after `main` (and same-module forward refs) are visible (#13).
        for node in graph.modules.values() {
            checker.collect_fn_stubs(&node.module_path, &node.ast)?;
        }
        for node in graph.modules.values() {
            checker.collect_const_types(&node.module_path, &node.ast)?;
        }
        for node in graph.modules.values() {
            checker.check_module(&node.module_path, &node.ast)?;
        }
        // Apply substitutions from later modules, then name leftover holes.
        // Otherwise `math.double` (before `math.scale`) publishes `twice<T>(x: float) -> T`.
        checker.seal_open_signatures();
        checker.specialize_internal_functions()?;
        let expr_tys = checker
            .expr_tys
            .iter()
            .map(|(s, t)| (*s, checker.ctx.apply(t)))
            .collect();
        let expr_tys_by_module = checker
            .expr_tys_by_module
            .iter()
            .map(|(m, map)| {
                (
                    m.clone(),
                    map.iter()
                        .map(|(s, t)| (*s, checker.ctx.apply(t)))
                        .collect(),
                )
            })
            .collect();
        Ok(TypedCrate {
            signatures: checker.signatures,
            inherent_methods: checker.inherent_methods,
            rust_imports: resolved.rust_imports,
            impl_trait_args: checker.impl_trait_args,
            coercions: checker.coercions,
            warnings: checker.warnings,
            expr_tys,
            expr_tys_by_module,
            rust_externs: checker.extern_rust.into_values().collect(),
            opaque_types: checker.opaque_types.values().cloned().collect(),
            consts: checker
                .consts
                .iter()
                .map(|(k, t)| (k.clone(), checker.ctx.apply(t)))
                .collect(),
            literal_consts: checker.literal_consts,
            inject_rust_deps: checker.inject_rust_deps,
            regex_statics: checker.regex_statics,
            regex_statics_by_module: checker.regex_statics_by_module,
            regex_call_ids: checker.regex_call_ids,
            walk_used: checker.walk_used,
            bytes_used: checker.bytes_used,
        })
    }

    fn new() -> Self {
        Self {
            ctx: InferContext::new(),
            env: TypeEnv::new(),
            structs: BTreeMap::new(),
            shapes: BTreeSet::new(),
            type_params: BTreeMap::new(),
            trait_generics: BTreeMap::new(),
            generic_params: BTreeMap::new(),
            enums: BTreeMap::new(),
            traits: BTreeMap::new(),
            signatures: BTreeMap::new(),
            inherent_methods: BTreeMap::new(),
            loop_break_tys: Vec::new(),
            impl_trait_fresh: BTreeMap::new(),
            impl_trait_args: BTreeMap::new(),
            fn_instantiations: BTreeMap::new(),
            arith_named: BTreeMap::new(),
            arith_vars: BTreeMap::new(),
            trait_impls: BTreeMap::new(),
            coercions: Vec::new(),
            warnings: Vec::new(),
            expr_tys: HashMap::new(),
            expr_tys_by_module: BTreeMap::new(),
            fn_vec_tys: Vec::new(),
            extern_rust: BTreeMap::new(),
            undeclared_rust: BTreeMap::new(),
            current_module: String::new(),
            imported: TypeEnv::new(),
            consts: BTreeMap::new(),
            literal_consts: BTreeSet::new(),
            imported_consts: BTreeSet::new(),
            struct_modules: BTreeMap::new(),
            imported_types: BTreeSet::new(),
            inject_rust_deps: BTreeSet::new(),
            regex_statics: Vec::new(),
            regex_statics_by_module: BTreeMap::new(),
            regex_call_ids: HashMap::new(),
            walk_used: false,
            bytes_used: false,
            opaque_types: BTreeMap::new(),
        }
    }

    fn note_std_dep(&mut self, name: &str) {
        match name {
            "regex" | "is_match" | "find_line" | "match_line" | "regex_find" | "captures"
            | "capture_name" | "replace_all" => {
                self.inject_rust_deps.insert("regex".into());
            }
            "walk" | "walk_excluding" => {
                self.walk_used = true;
            }
            "parse_json" | "set" | "to_json" | "to_json_pretty" | "json_escape" | "keys"
            | "values" | "get_index" | "as_str" | "as_int" | "as_bool" | "is_object"
            | "is_array" | "is_string" | "is_number" | "is_bool" | "is_null" | "json_object"
            | "json_array" | "metadata" | "run" | "run_capped" => {
                self.inject_rust_deps.insert("serde_json".into());
            }
            "read_bytes" | "bytes_of" | "utf8" | "utf8_lossy" | "u16_le" | "u32_le" | "u64_le"
            | "u16_be" | "u32_be" | "u64_be" | "base64_encode" | "base64_decode" | "hex_encode"
            | "hex_decode" => {
                self.bytes_used = true;
            }
            "parse_toml" => {
                self.inject_rust_deps.insert("serde_json".into());
                self.inject_rust_deps.insert("toml".into());
            }
            "parse_yaml" => {
                self.inject_rust_deps.insert("serde_json".into());
                self.inject_rust_deps.insert("serde_yaml_ng".into());
            }
            "file_info" => {}
            _ => {}
        }
    }

    /// Bind imported Rust crate items into the type env (known stubs or `extern rust`).
    fn register_rust_imports(&mut self, imports: &[ResolvedRustImport]) {
        for imp in imports {
            let (params, ret, _fallible, span) =
                if let Some((params, ret)) = rust_import_fn_type(&imp.crate_name, &imp.item) {
                    (
                        params,
                        ret,
                        rust_import_returns_result(&imp.crate_name, &imp.item),
                        Span::new(0, 0),
                    )
                } else if let Some(sig) = self
                    .extern_rust
                    .get(&(imp.crate_name.clone(), imp.item.clone()))
                {
                    (sig.params.clone(), sig.ret.clone(), sig.fallible, sig.span)
                } else {
                    self.undeclared_rust.insert(
                        imp.local_name.clone(),
                        (imp.crate_name.clone(), imp.item.clone()),
                    );
                    continue;
                };
            let fn_ty = Ty::Fn {
                params: params.clone(),
                ret: Box::new(ret.clone()),
            };
            self.env.insert(imp.local_name.clone(), scheme(fn_ty));
            let module = format!("rust.{}", imp.crate_name);
            let key = format!("{module}::{}", imp.local_name);
            self.signatures.insert(
                key,
                InferredSig {
                    module,
                    name: imp.local_name.clone(),
                    impl_ty: None,
                    params: params
                        .into_iter()
                        .enumerate()
                        .map(|(i, t)| (format!("arg{i}"), t))
                        .collect(),
                    ret,
                    span,
                    generics: Vec::new(),
                    is_pub: false,
                    inferred_from_use: false,
                    instantiations: Vec::new(),
                    mono_args: None,
                    op_bounds: BTreeMap::new(),
                },
            );
        }
    }

    fn collect_extern_rust(&mut self, file: &SourceFile) -> Result<(), TypeError> {
        for item in &file.items {
            let Item::Extern(ext) = item else {
                continue;
            };
            let Some(crate_id) = &ext.rust_crate else {
                continue;
            };
            for t in &ext.types {
                self.opaque_types
                    .insert(t.name.clone(), format!("{}::{}", crate_id.name, t.name));
            }
        }
        for item in &file.items {
            let Item::Extern(ext) = item else {
                continue;
            };
            let Some(crate_id) = &ext.rust_crate else {
                continue;
            };
            for f in &ext.functions {
                let mut param_tys = Vec::new();
                for p in &f.params {
                    let ty = if let Some(ast_ty) = &p.ty {
                        self.ast_type(ast_ty)?
                    } else {
                        return Err(TypeError::InvalidExternRustTy {
                            found: "unannotated".into(),
                            span: p.span,
                        });
                    };
                    if !rust_extern_ty_ok(&ty) && !self.is_opaque_ty(&ty) {
                        return Err(TypeError::InvalidExternRustTy {
                            found: format_ty(&ty),
                            span: p.span,
                        });
                    }
                    param_tys.push(ty);
                }
                let ret = if let Some(ast_ty) = &f.ret_type {
                    self.ast_type(ast_ty)?
                } else {
                    Ty::Unit
                };
                if !rust_extern_ty_ok(&ret) && !self.is_opaque_ty(&ret) {
                    return Err(TypeError::InvalidExternRustTy {
                        found: format_ty(&ret),
                        span: f.span,
                    });
                }
                self.extern_rust.insert(
                    (crate_id.name.clone(), f.name.name.clone()),
                    RustExternSig {
                        crate_name: crate_id.name.clone(),
                        item: f.name.name.clone(),
                        params: param_tys,
                        ret,
                        fallible: f.fallible,
                        span: f.span,
                    },
                );
            }
        }
        Ok(())
    }

    fn is_opaque_ty(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Named { name, args } if args.is_empty() && self.opaque_types.values().any(|p| p == name))
    }

    fn register_prelude(&mut self) {
        for (name, ty) in [
            ("int", Ty::Int),
            ("uint", Ty::UInt),
            ("float", Ty::Float),
            ("bool", Ty::Bool),
            ("char", Ty::Char),
            ("str", Ty::Str),
            ("Never", Ty::Never),
            (
                "vec",
                Ty::Named {
                    name: "vec".into(),
                    args: vec![],
                },
            ),
            (
                "map",
                Ty::Named {
                    name: "map".into(),
                    args: vec![],
                },
            ),
            (
                "set",
                Ty::Named {
                    name: "set".into(),
                    args: vec![],
                },
            ),
            (
                "log",
                Ty::Fn {
                    params: vec![Ty::StrSlice],
                    ret: Box::new(Ty::Unit),
                },
            ),
            (
                "some",
                Ty::Fn {
                    params: vec![self.ctx.fresh()],
                    ret: Box::new(Ty::Option(Box::new(self.ctx.fresh()))),
                },
            ),
            (
                "none",
                Ty::Fn {
                    params: vec![],
                    ret: Box::new(Ty::Option(Box::new(self.ctx.fresh()))),
                },
            ),
        ] {
            self.env.insert(name, scheme(ty));
        }
        self.structs.insert(
            "Match".into(),
            BTreeMap::from([
                ("start".into(), Ty::Int),
                ("end".into(), Ty::Int),
                ("text".into(), Ty::Str),
            ]),
        );
        self.structs.insert(
            "FileInfo".into(),
            BTreeMap::from([
                ("size".into(), Ty::Int),
                ("is_file".into(), Ty::Bool),
                ("is_dir".into(), Ty::Bool),
                ("is_symlink".into(), Ty::Bool),
            ]),
        );
        let p = self.ctx.fresh();
        let assert_ty = Ty::Fn {
            params: vec![p.clone(), p],
            ret: Box::new(Ty::Unit),
        };
        let assert_scheme = generalize(&self.env, &mut self.ctx, &assert_ty);
        self.env.insert("assert_eq", assert_scheme);

        let pp = self.ctx.fresh();
        let print_ty = Ty::Fn {
            params: vec![pp.clone()],
            ret: Box::new(Ty::Unit),
        };
        let print_scheme = generalize(&self.env, &mut self.ctx, &print_ty);
        self.env.insert("print", print_scheme);

        {
            let t = self.ctx.fresh();
            let vt = vec_of(t.clone());
            let new_ty = Ty::Fn {
                params: vec![],
                ret: Box::new(vt),
            };
            self.env
                .insert("new", generalize(&self.env, &mut self.ctx, &new_ty));
            let t = self.ctx.fresh();
            let vt = vec_of(t.clone());
            let push_ty = Ty::Fn {
                params: vec![vt, t],
                ret: Box::new(Ty::Unit),
            };
            self.env
                .insert("push", generalize(&self.env, &mut self.ctx, &push_ty));
            let t = self.ctx.fresh();
            let vt = vec_of(t);
            let len_ty = Ty::Fn {
                params: vec![vt],
                ret: Box::new(Ty::Int),
            };
            self.env
                .insert("len", generalize(&self.env, &mut self.ctx, &len_ty));
        }

        for (name, ty) in stdlib_fn_types() {
            self.env.insert(name, scheme(ty));
        }
        self.register_prelude_traits();
    }

    fn register_prelude_traits(&mut self) {
        self.traits.entry("Show".into()).or_insert_with(|| {
            BTreeMap::from([(
                "show".into(),
                TraitMethodStub {
                    params: vec![("self".into(), None)],
                    ret: Some(Ty::Str),
                    has_default: false,
                },
            )])
        });
        self.traits.entry("Eq".into()).or_insert_with(|| {
            BTreeMap::from([(
                "equal".into(),
                TraitMethodStub {
                    params: vec![("self".into(), None), ("other".into(), None)],
                    ret: Some(Ty::Bool),
                    has_default: false,
                },
            )])
        });
        self.traits.entry("Ord".into()).or_insert_with(|| {
            BTreeMap::from([(
                "compare".into(),
                TraitMethodStub {
                    params: vec![("self".into(), None), ("other".into(), None)],
                    ret: Some(Ty::Int),
                    has_default: false,
                },
            )])
        });
    }

    fn collect_types(&mut self, module: &str, file: &SourceFile) {
        for item in &file.items {
            if let Item::TypeDef(td) = item {
                let gens: Vec<String> = td.generics.iter().map(|g| g.name.clone()).collect();
                if !gens.is_empty() {
                    self.type_params.insert(td.name.name.clone(), gens.clone());
                }
                let saved = self.bind_rigid_generics(&gens);
                if let TypeBody::Struct(fields) = &td.body {
                    let mut field_map = BTreeMap::new();
                    for f in fields {
                        if let Ok(ty) = self.ast_type(&f.ty) {
                            field_map.insert(f.name.name.clone(), self.ctx.apply(&ty));
                        }
                    }
                    self.structs.insert(td.name.name.clone(), field_map);
                    self.struct_modules
                        .insert(td.name.name.clone(), module.to_string());
                    self.env.insert(
                        td.name.name.clone(),
                        scheme(Ty::Named {
                            name: td.name.name.clone(),
                            args: vec![],
                        }),
                    );
                } else if let TypeBody::Enum(variants) = &td.body {
                    let mut variant_map = BTreeMap::new();
                    for v in variants {
                        let mut fields = Vec::new();
                        for t in &v.fields {
                            if let Ok(ty) = self.ast_type(t) {
                                fields.push(self.ctx.apply(&ty));
                            }
                        }
                        variant_map.insert(v.name.name.clone(), fields);
                    }
                    self.enums.insert(td.name.name.clone(), variant_map);
                    self.env.insert(
                        td.name.name.clone(),
                        scheme(Ty::Named {
                            name: td.name.name.clone(),
                            args: vec![],
                        }),
                    );
                } else if let TypeBody::Alias(ty) = &td.body
                    && let Ok(t) = self.ast_type(ty)
                {
                    self.env.insert(td.name.name.clone(), scheme(t));
                }
                self.generic_params = saved;
            } else if let Item::ShapeDef(shape) = item {
                // Data shapes participate in field access like structs (#61).
                let gens: Vec<String> = shape.generics.iter().map(|g| g.name.clone()).collect();
                if !gens.is_empty() {
                    self.type_params
                        .insert(shape.name.name.clone(), gens.clone());
                }
                let saved = self.bind_rigid_generics(&gens);
                let mut field_map = BTreeMap::new();
                for f in &shape.fields {
                    if let crisp_ast::item::ShapeField::Data { name, ty, .. } = f
                        && let Ok(field_ty) = self.ast_type(ty)
                    {
                        field_map.insert(name.name.clone(), self.ctx.apply(&field_ty));
                    }
                }
                self.shapes.insert(shape.name.name.clone());
                self.structs.insert(shape.name.name.clone(), field_map);
                self.env.insert(
                    shape.name.name.clone(),
                    scheme(Ty::Named {
                        name: shape.name.name.clone(),
                        args: vec![],
                    }),
                );
                self.generic_params = saved;
            } else if let Item::TraitDef(td) = item {
                let gens: Vec<String> = td.generics.iter().map(|g| g.name.clone()).collect();
                if !gens.is_empty() {
                    self.trait_generics
                        .insert(td.name.name.clone(), gens.clone());
                }
                let saved = self.bind_rigid_generics(&gens);
                let mut methods = BTreeMap::new();
                for m in &td.items {
                    let mut params = Vec::new();
                    let mut ok = true;
                    for p in &m.params {
                        let ty = if p.name.name == "self" && p.ty.is_none() {
                            None
                        } else if let Some(ast_ty) = &p.ty {
                            match self.ast_type(ast_ty) {
                                Ok(t) => Some(t),
                                Err(_) => {
                                    ok = false;
                                    break;
                                }
                            }
                        } else {
                            Some(self.ctx.fresh())
                        };
                        params.push((p.name.name.clone(), ty));
                    }
                    if !ok {
                        continue;
                    }
                    let ret = match &m.ret_type {
                        Some(t) => match self.ast_type(t) {
                            Ok(t) => Some(t),
                            Err(_) => continue,
                        },
                        None => None,
                    };
                    methods.insert(
                        m.name.name.clone(),
                        TraitMethodStub {
                            params,
                            ret,
                            has_default: m.default_body.is_some(),
                        },
                    );
                }
                self.traits.insert(td.name.name.clone(), methods);
                self.generic_params = saved;
            }
        }
        let _ = module;
    }

    fn collect_fn_stubs(&mut self, module: &str, file: &SourceFile) -> Result<(), TypeError> {
        for item in &file.items {
            match item {
                Item::Extern(ext) if ext.rust_crate.is_none() => {
                    self.check_extern(module, ext)?;
                }
                Item::Function(f) => {
                    let gens: Vec<String> = f.generics.iter().map(|g| g.name.clone()).collect();
                    let saved = self.bind_rigid_generics(&gens);
                    let mut params = Vec::new();
                    for p in &f.params {
                        let ty = if let Some(ast_ty) = &p.ty {
                            self.ast_type(ast_ty)?
                        } else {
                            self.ctx.fresh()
                        };
                        params.push(ty);
                    }
                    let ret = if let Some(t) = &f.ret_type {
                        self.ast_type(t)?
                    } else {
                        self.ctx.fresh()
                    };
                    let fn_ty = Ty::Fn {
                        params,
                        ret: Box::new(ret),
                    };
                    self.env.insert(
                        format!("{}::{}", module, f.name.name),
                        generalize_named_params(&fn_ty, &gens, &mut self.ctx),
                    );
                    self.generic_params = saved;
                }
                Item::Impl(ib) => {
                    self.collect_impl_stubs(module, ib)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Infer module constants in source order into the env as `module::NAME` (#185).
    /// A later constant is not visible to an earlier initializer, so forward
    /// references and cycles surface as unknown names.
    fn collect_const_types(&mut self, module: &str, file: &SourceFile) -> Result<(), TypeError> {
        let saved_mod = std::mem::replace(&mut self.current_module, module.to_string());
        let (imports, imported_consts, imported_types) = self.collect_crisp_imports(file);
        let saved_imp = std::mem::replace(&mut self.imported, imports);
        let saved_consts = std::mem::replace(&mut self.imported_consts, imported_consts);
        let saved_types = std::mem::replace(&mut self.imported_types, imported_types);
        let result = (|| {
            for item in &file.items {
                let Item::Const(c) = item else {
                    continue;
                };
                self.fn_vec_tys.clear();
                let mut local = self.env.clone();
                local.extend(&self.imported);
                let ty = self.infer_expr(&mut local, &c.value)?;
                let ty = self.ctx.apply(&ty);
                self.reject_uninferred_vec(&[])?;
                let key = format!("{module}::{}", c.name.name);
                self.env.insert(key.clone(), scheme(ty.clone()));
                if is_literal_const(&c.value) {
                    self.literal_consts.insert(key.clone());
                }
                self.consts.insert(key, ty);
            }
            Ok(())
        })();
        self.current_module = saved_mod;
        self.imported = saved_imp;
        self.imported_consts = saved_consts;
        self.imported_types = saved_types;
        result
    }

    fn reject_const_assign(&self, env: &TypeEnv, target: &Ident) -> Result<(), TypeError> {
        let name = &target.name;
        let is_const = self.imported_consts.contains(name)
            || (env.get(name).is_none()
                && self
                    .consts
                    .contains_key(&format!("{}::{name}", self.current_module)));
        if is_const {
            return Err(TypeError::ConstAssign {
                name: name.clone(),
                span: target.span,
            });
        }
        Ok(())
    }

    fn collect_impl_stubs(&mut self, module: &str, ib: &ImplBlock) -> Result<(), TypeError> {
        let ty_name = match &ib.ty.kind {
            TypeKind::Named(id) => id.name.clone(),
            _ => {
                return Err(TypeError::UnknownType {
                    name: "impl".into(),
                    span: ib.span,
                });
            }
        };
        let self_ty = Ty::Named {
            name: ty_name.clone(),
            args: vec![],
        };
        if let Some(tn) = &ib.trait_name {
            self.trait_impls
                .entry(ty_name.clone())
                .or_default()
                .insert(tn.name.clone());
        }
        let trait_subst = self.impl_trait_subst(module, ib, &ty_name)?;
        for f in &ib.items {
            let mut params = Vec::new();
            for p in &f.params {
                let ty = if p.name.name == "self" && p.ty.is_none() {
                    self_ty.clone()
                } else if let Some(ast_ty) = &p.ty {
                    self.ast_type(ast_ty)?
                } else {
                    self.ctx.fresh()
                };
                params.push(ty);
            }
            let mut ret = if let Some(t) = &f.ret_type {
                self.ast_type(t)?
            } else {
                self.ctx.fresh()
            };
            if !trait_subst.is_empty() {
                params = params
                    .into_iter()
                    .map(|t| subst_named_params(&t, &trait_subst))
                    .collect();
                ret = subst_named_params(&ret, &trait_subst);
            }
            if let Some(tn) = &ib.trait_name
                && let Some(methods) = self.traits.get(&tn.name)
                && let Some(stub) = methods.get(&f.name.name)
                && let Some(trait_ret) = &stub.ret
            {
                ret = subst_named_params(trait_ret, &trait_subst);
            }
            let key = format!("{module}::{ty_name}::{}", f.name.name);
            self.inherent_methods
                .entry(ty_name.clone())
                .or_default()
                .insert(f.name.name.clone(), key.clone());
            // Placeholder signature so later passes can see the key early.
            self.signatures.insert(
                key,
                InferredSig {
                    module: module.to_string(),
                    name: f.name.name.clone(),
                    impl_ty: Some(ty_name.clone()),
                    params: f
                        .params
                        .iter()
                        .zip(params.iter())
                        .map(|(p, t)| (p.name.name.clone(), t.clone()))
                        .collect(),
                    ret,
                    span: f.span,
                    generics: Vec::new(),
                    is_pub: f.is_pub,
                    inferred_from_use: false,
                    instantiations: Vec::new(),
                    mono_args: None,
                    op_bounds: BTreeMap::new(),
                },
            );
        }
        // Trait impl: register remaining trait methods (including defaults) on the type (#59).
        if let Some(tn) = &ib.trait_name
            && let Some(trait_methods) = self.traits.get(&tn.name).cloned()
        {
            for (mname, stub) in trait_methods {
                let methods = self.inherent_methods.entry(ty_name.clone()).or_default();
                if methods.contains_key(&mname) {
                    continue;
                }
                let key = format!("{module}::{ty_name}::{mname}");
                methods.insert(mname.clone(), key.clone());
                let sig_params: Vec<(String, Ty)> = stub
                    .params
                    .into_iter()
                    .map(|(pname, pty)| {
                        let ty = if pname == "self" {
                            self_ty.clone()
                        } else {
                            let t = pty.unwrap_or_else(|| self.ctx.fresh());
                            subst_named_params(&t, &trait_subst)
                        };
                        (pname, ty)
                    })
                    .collect();
                let sig_ret =
                    subst_named_params(&stub.ret.unwrap_or_else(|| self.ctx.fresh()), &trait_subst);
                self.signatures.insert(
                    key,
                    InferredSig {
                        module: module.to_string(),
                        name: mname,
                        impl_ty: Some(ty_name.clone()),
                        params: sig_params,
                        ret: sig_ret,
                        span: ib.span,
                        generics: Vec::new(),
                        is_pub: false,
                        inferred_from_use: false,
                        instantiations: Vec::new(),
                        mono_args: None,
                        op_bounds: BTreeMap::new(),
                    },
                );
            }
        }
        Ok(())
    }

    fn check_module(&mut self, module: &str, file: &SourceFile) -> Result<(), TypeError> {
        let saved_mod = std::mem::replace(&mut self.current_module, module.to_string());
        let (imports, imported_consts, imported_types) = self.collect_crisp_imports(file);
        let saved_imp = std::mem::replace(&mut self.imported, imports);
        let saved_consts = std::mem::replace(&mut self.imported_consts, imported_consts);
        let saved_types = std::mem::replace(&mut self.imported_types, imported_types);
        let result = (|| {
            for item in &file.items {
                match item {
                    Item::Function(f) => self.check_function(module, f)?,
                    Item::Impl(ib) => self.check_impl(module, ib)?,
                    Item::Test(t) => self.check_test_block(module, &t.name, &t.body)?,
                    Item::TestCompileFail(_) | Item::Extern(_) => {}
                    _ => {}
                }
            }
            Ok(())
        })();
        self.current_module = saved_mod;
        self.imported = saved_imp;
        self.imported_consts = saved_consts;
        self.imported_types = saved_types;
        result
    }

    fn collect_crisp_imports(
        &self,
        file: &SourceFile,
    ) -> (TypeEnv, BTreeSet<String>, BTreeSet<String>) {
        let mut env = TypeEnv::new();
        let mut consts = BTreeSet::new();
        let mut types = BTreeSet::new();
        for item in &file.items {
            let Item::Use(u) = item else {
                continue;
            };
            if u.path.first().is_some_and(|p| p.name == "rust") {
                continue;
            }
            let path = u
                .path
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(".");
            if let Some(imports) = &u.imports {
                for imp in imports {
                    let local = imp.alias.as_ref().unwrap_or(&imp.name).name.clone();
                    if self.structs.contains_key(&imp.name.name) {
                        types.insert(imp.name.name.clone());
                    }
                    let q = format!("{}::{}", path, imp.name.name);
                    if let Some(s) = self.env.get(&q) {
                        if self.consts.contains_key(&q) {
                            consts.insert(local.clone());
                        }
                        env.insert(local, s.clone());
                    }
                }
            } else {
                let prefix = format!("{path}::");
                for (k, s) in self.env.entries() {
                    if let Some(bare) = k.strip_prefix(&prefix)
                        && !bare.contains("::")
                    {
                        if self.consts.contains_key(k) {
                            consts.insert(bare.to_string());
                        }
                        env.insert(bare.to_string(), s.clone());
                    }
                }
                for (sname, smod) in &self.struct_modules {
                    if smod == &path {
                        types.insert(sname.clone());
                    }
                }
            }
        }
        (env, consts, types)
    }

    /// Env used to decide which holes may be named now. Skip this item (its own
    /// stub still holds the body vars) and skip already-checked items so a later
    /// `id(x) = x` can still generalize after an earlier `wrap(x) = id(x)`.
    fn env_for_generalize(&self, self_name: &str) -> TypeEnv {
        let mut env = self.env.clone();
        env.remove(self_name);
        env.remove(&format!("{}::{self_name}", self.current_module));
        for sig in self.signatures.values() {
            if sig.impl_ty.is_some() || sig.name.starts_with("test::") {
                continue;
            }
            if sig.name != self_name {
                env.remove(&sig.name);
                env.remove(&format!("{}::{}", sig.module, sig.name));
            }
        }
        env
    }

    /// After every body has been checked, substitute and name leftover holes.
    fn seal_open_signatures(&mut self) {
        let keys: Vec<String> = self.signatures.keys().cloned().collect();
        for key in keys {
            let Some(sig) = self.signatures.get(&key).cloned() else {
                continue;
            };
            let param_types: Vec<(String, Ty)> = sig
                .params
                .iter()
                .map(|(n, t)| (n.clone(), self.ctx.apply(t)))
                .collect();
            let ret = self.ctx.apply(&sig.ret);
            if !sig.generics.is_empty() {
                if let Some(s) = self.signatures.get_mut(&key) {
                    s.params = param_types;
                    s.ret = ret;
                }
                continue;
            }
            let fn_ty = Ty::Fn {
                params: param_types.iter().map(|(_, t)| t.clone()).collect(),
                ret: Box::new(ret.clone()),
            };
            let (named, inferred) = name_free_vars(&fn_ty);
            if inferred.is_empty() {
                if let Some(s) = self.signatures.get_mut(&key) {
                    s.params = param_types;
                    s.ret = ret;
                }
                continue;
            }
            let mut named_vars = Vec::new();
            collect_free_vars(&fn_ty, &mut named_vars);
            named_vars.sort_unstable();
            named_vars.dedup();
            self.name_expr_ty_vars(&named_vars, &inferred);
            let mut params = param_types;
            let mut named_ret = ret;
            if let Ty::Fn { params: ps, ret: r } = &named {
                for (i, t) in ps.iter().enumerate() {
                    if let Some(slot) = params.get_mut(i) {
                        slot.1 = t.clone();
                    }
                }
                named_ret = r.as_ref().clone();
            }
            if let Some(s) = self.signatures.get_mut(&key) {
                s.params = params;
                s.ret = named_ret;
                s.generics = inferred;
                s.inferred_from_use = true;
            }
        }
    }

    fn check_impl(&mut self, module: &str, ib: &ImplBlock) -> Result<(), TypeError> {
        let ty_name = match &ib.ty.kind {
            TypeKind::Named(id) => id.name.clone(),
            _ => {
                return Err(TypeError::UnknownType {
                    name: "impl".into(),
                    span: ib.span,
                });
            }
        };
        if let Some(tn) = &ib.trait_name {
            self.check_trait_impl_set(ib, &tn.name, &ty_name)?;
        }
        for f in &ib.items {
            self.check_impl_method(
                module,
                &ty_name,
                f,
                ib.trait_name.as_ref().map(|t| t.name.as_str()),
            )?;
        }
        self.finalize_impl_trait_args(module, ib, &ty_name)?;
        Ok(())
    }

    fn check_trait_impl_set(
        &self,
        ib: &ImplBlock,
        trait_name: &str,
        ty_name: &str,
    ) -> Result<(), TypeError> {
        let Some(trait_methods) = self.traits.get(trait_name) else {
            return Ok(());
        };
        let impl_names: BTreeSet<String> = ib.items.iter().map(|f| f.name.name.clone()).collect();
        for f in &ib.items {
            if !trait_methods.contains_key(&f.name.name) {
                return Err(TypeError::TraitImpl {
                    message: format!(
                        "`impl {trait_name} for {ty_name}` provides `{method}` which is not a method of `{trait_name}`",
                        method = f.name.name
                    ),
                    span: f.span,
                });
            }
        }
        for (mname, stub) in trait_methods {
            if !impl_names.contains(mname) && !stub.has_default {
                return Err(TypeError::TraitImpl {
                    message: format!(
                        "`impl {trait_name} for {ty_name}` is missing required method `{mname}`"
                    ),
                    span: ib.span,
                });
            }
        }
        Ok(())
    }

    fn check_impl_method(
        &mut self,
        module: &str,
        ty_name: &str,
        f: &FunctionDef,
        trait_name: Option<&str>,
    ) -> Result<(), TypeError> {
        let key = format!("{module}::{ty_name}::{}", f.name.name);
        let stub = self.signatures.get(&key).cloned();
        let (stub_params, stub_ret) = match stub {
            Some(s) => (
                s.params.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>(),
                Some(s.ret),
            ),
            None => (Vec::new(), None),
        };
        let self_ty = Ty::Named {
            name: ty_name.to_string(),
            args: vec![],
        };

        let mut local = self.env.clone();
        local.extend(&self.imported);
        let mut param_vars = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let mut ty = stub_params
                .get(i)
                .cloned()
                .unwrap_or_else(|| self.ctx.fresh());
            if p.name.name == "self" && p.ty.is_none() {
                unify(&mut self.ctx, &ty, &self_ty)?;
                ty = self.ctx.apply(&self_ty);
            } else if let Some(ast_ty) = &p.ty {
                let ann = self.ast_type(ast_ty)?;
                unify(&mut self.ctx, &ty, &ann)?;
                ty = self.ctx.apply(&ann);
            }
            param_vars.push((p.name.name.clone(), ty.clone()));
            local.insert(p.name.name.clone(), scheme(ty));
        }
        let ret_ann = f.ret_type.as_ref().map(|t| self.ast_type(t)).transpose()?;
        let body_ty = if let Some(ann) = &ret_ann {
            self.check_expr_against(&mut local, &f.body, ann)?
        } else {
            self.infer_expr(&mut local, &f.body)?
        };
        let param_types: Vec<(String, Ty)> = param_vars
            .iter()
            .map(|(n, t)| (n.clone(), self.ctx.apply(t)))
            .collect();
        let ret = if let Some(ann) = ret_ann {
            if let Some(stub_r) = &stub_ret {
                unify(&mut self.ctx, &body_ty, stub_r).map_err(|e| {
                    if trait_name.is_some() {
                        TypeError::TraitImpl {
                            message: format!(
                                "method `{}` in `impl {trait_name} for {ty_name}` does not match the trait signature",
                                f.name.name,
                                trait_name = trait_name.unwrap_or("Trait")
                            ),
                            span: f.span,
                        }
                    } else {
                        TypeError::UnifyAt {
                            message: e.to_string(),
                            span: f.span,
                        }
                    }
                })?;
            }
            self.ctx.apply(&ann)
        } else if let Some(stub_r) = &stub_ret {
            unify(&mut self.ctx, &body_ty, stub_r).map_err(|e| {
                if trait_name.is_some() {
                    TypeError::TraitImpl {
                        message: format!(
                            "method `{}` in `impl {trait_name} for {ty_name}` does not match the trait signature",
                            f.name.name,
                            trait_name = trait_name.unwrap_or("Trait")
                        ),
                        span: f.span,
                    }
                } else {
                    TypeError::UnifyAt {
                        message: e.to_string(),
                        span: f.span,
                    }
                }
            })?;
            self.ctx.apply(&body_ty)
        } else {
            self.ctx.apply(&body_ty)
        };
        if let Some(tn) = trait_name
            && let Some(methods) = self.traits.get(tn)
            && let Some(stub) = methods.get(&f.name.name)
            && param_types.len() != stub.params.len()
        {
            return Err(TypeError::TraitImpl {
                message: format!(
                    "method `{}` in `impl {tn} for {ty_name}` has {} parameter(s) but `{tn}` declares {}",
                    f.name.name,
                    param_types.len(),
                    stub.params.len()
                ),
                span: f.span,
            });
        }
        self.signatures.insert(
            key.clone(),
            InferredSig {
                module: module.to_string(),
                name: f.name.name.clone(),
                impl_ty: Some(ty_name.to_string()),
                params: param_types,
                ret,
                span: f.span,
                generics: Vec::new(),
                is_pub: f.is_pub,
                inferred_from_use: false,
                instantiations: Vec::new(),
                mono_args: None,
                op_bounds: BTreeMap::new(),
            },
        );
        self.inherent_methods
            .entry(ty_name.to_string())
            .or_default()
            .insert(f.name.name.clone(), key);
        Ok(())
    }

    fn check_extern(&mut self, module: &str, ext: &ExternBlock) -> Result<(), TypeError> {
        for f in &ext.functions {
            let mut param_tys = Vec::new();
            for p in &f.params {
                let ty = if let Some(ast_ty) = &p.ty {
                    self.ast_type(ast_ty)?
                } else {
                    Ty::Int
                };
                param_tys.push(ty);
            }
            let ret = if let Some(ast_ty) = &f.ret_type {
                self.ast_type(ast_ty)?
            } else {
                Ty::Unit
            };
            let fn_ty = Ty::Fn {
                params: param_tys.clone(),
                ret: Box::new(ret.clone()),
            };
            self.env.insert(f.name.name.clone(), scheme(fn_ty));
            let key = format!("{}::{}", module, f.name.name);
            self.signatures.insert(
                key,
                InferredSig {
                    module: module.to_string(),
                    name: f.name.name.clone(),
                    impl_ty: None,
                    params: f
                        .params
                        .iter()
                        .enumerate()
                        .map(|(i, p)| (p.name.name.clone(), param_tys[i].clone()))
                        .collect(),
                    ret,
                    span: f.span,
                    generics: Vec::new(),
                    is_pub: false,
                    inferred_from_use: false,
                    instantiations: Vec::new(),
                    mono_args: None,
                    op_bounds: BTreeMap::new(),
                },
            );
        }
        let _ = ext;
        Ok(())
    }

    fn check_test_block(
        &mut self,
        module: &str,
        name: &str,
        body: &Block,
    ) -> Result<(), TypeError> {
        self.fn_vec_tys.clear();
        let mut local = self.env.clone();
        local.extend(&self.imported);
        let body_ty = self.infer_block(&mut local, body)?;
        unify(&mut self.ctx, &body_ty, &Ty::Unit)?;
        let key = format!("{module}::test::{name}");
        self.signatures.insert(
            key,
            InferredSig {
                module: module.to_string(),
                name: format!("test::{name}"),
                impl_ty: None,
                params: vec![],
                ret: Ty::Unit,
                span: body.span,
                generics: Vec::new(),
                is_pub: false,
                inferred_from_use: false,
                instantiations: Vec::new(),
                mono_args: None,
                op_bounds: BTreeMap::new(),
            },
        );
        self.reject_uninferred_vec(&[])?;
        Ok(())
    }

    fn check_function(&mut self, module: &str, f: &FunctionDef) -> Result<(), TypeError> {
        self.arith_named.clear();
        self.arith_vars.clear();
        self.fn_vec_tys.clear();
        let gens: Vec<String> = f.generics.iter().map(|g| g.name.clone()).collect();
        let saved = self.bind_rigid_generics(&gens);
        // Reuse stub param/ret vars so call-site unifications from earlier modules stick.
        // Explicit generics are instantiated per call; the body is checked with rigid names.
        let stub_key = format!("{module}::{}", f.name.name);
        let stub = if gens.is_empty() {
            self.env
                .get(&stub_key)
                .map(|s| instantiate(&mut self.ctx, s))
                .map(|t| self.ctx.apply(&t))
        } else {
            None
        };
        let (stub_params, stub_ret) = match stub {
            Some(Ty::Fn { params, ret }) => (params, Some(*ret)),
            _ => (Vec::new(), None),
        };

        let mut local = self.env.clone();
        local.extend(&self.imported);
        let mut param_vars = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            let mut ty = stub_params
                .get(i)
                .cloned()
                .unwrap_or_else(|| self.ctx.fresh());
            if let Some(ast_ty) = &p.ty {
                let ann = self.ast_type(ast_ty)?;
                unify(&mut self.ctx, &ty, &ann)?;
                ty = self.ctx.apply(&ann);
            }
            param_vars.push((p.name.name.clone(), ty.clone()));
            local.insert(p.name.name.clone(), scheme(ty));
        }
        let ret_ann = f.ret_type.as_ref().map(|t| self.ast_type(t)).transpose()?;
        let body_ty = if let Some(ann) = &ret_ann {
            self.check_expr_against(&mut local, &f.body, ann)?
        } else {
            self.infer_expr(&mut local, &f.body)?
        };
        let ret = if let Some(ann) = ret_ann {
            if let Some(stub_r) = &stub_ret {
                unify(&mut self.ctx, &body_ty, stub_r)?;
            }
            self.ctx.apply(&ann)
        } else if let Some(stub_r) = &stub_ret {
            if matches!(self.ctx.apply(&body_ty), Ty::Never) {
                unify(&mut self.ctx, stub_r, &Ty::Never)?;
            }
            unify(&mut self.ctx, &body_ty, stub_r)?;
            self.ctx.apply(&body_ty)
        } else if matches!(self.ctx.apply(&body_ty), Ty::Never) {
            Ty::Never
        } else {
            self.ctx.apply(&body_ty)
        };
        let param_types: Vec<(String, Ty)> = param_vars
            .iter()
            .map(|(n, t)| (n.clone(), self.ctx.apply(t)))
            .collect();
        let ret = self.ctx.apply(&ret);
        let fn_params: Vec<Ty> = param_types.iter().map(|(_, t)| t.clone()).collect();
        let mut fn_ty = Ty::Fn {
            params: fn_params,
            ret: Box::new(ret.clone()),
        };
        let mut gens = gens;
        let mut param_types = param_types;
        let mut ret = ret;
        let mut inferred_from_use = false;
        // Unannotated items with leftover free vars become a scheme (#76).
        // Forward-ref calls that already pinned the stub stay monomorphic.
        // Explicit `<>` / free type names (`x: T`) are pins and are not specialized.
        // Do not name holes that still belong to unchecked stubs (callee later in
        // filename order): `twice(x) = scale(x, 2.0)` must wait for `scale`.
        let pre_ty = fn_ty.clone();
        if gens.is_empty() {
            let env_wo = self.env_for_generalize(&f.name.name);
            let gen_scheme = generalize(&env_wo, &mut self.ctx, &fn_ty);
            if !gen_scheme.vars.is_empty() {
                let (named, inferred) = name_vars(&fn_ty, &gen_scheme.vars);
                if !inferred.is_empty() {
                    fn_ty = named;
                    gens = inferred;
                    inferred_from_use = true;
                    self.name_expr_ty_vars(&gen_scheme.vars, &gens);
                    if let Ty::Fn { params, ret: r } = &fn_ty {
                        for (i, t) in params.iter().enumerate() {
                            if let Some(slot) = param_types.get_mut(i) {
                                slot.1 = t.clone();
                            }
                        }
                        ret = r.as_ref().clone();
                    }
                }
            }
        }
        let op_bounds = self.take_op_bounds(&pre_ty, &gens);
        let key = format!("{module}::{}", f.name.name);
        self.signatures.insert(
            key,
            InferredSig {
                module: module.to_string(),
                name: f.name.name.clone(),
                impl_ty: None,
                params: param_types,
                ret: ret.clone(),
                span: f.span,
                generics: gens.clone(),
                is_pub: f.is_pub,
                inferred_from_use,
                instantiations: Vec::new(),
                mono_args: None,
                op_bounds,
            },
        );
        self.env.insert(
            format!("{module}::{}", f.name.name),
            if gens.is_empty() {
                scheme(fn_ty)
            } else {
                generalize_named_params(&fn_ty, &gens, &mut self.ctx)
            },
        );
        self.generic_params = saved;
        self.reject_uninferred_vec(&gens)?;
        Ok(())
    }

    /// Record call-site instantiations. Internal single-use schemes set `mono_args`
    /// for emit; the typeck scheme stays generic so ownership still sees `T` (#76).
    /// Concrete instantiations must satisfy inferred bounds (#84).
    fn specialize_internal_functions(&mut self) -> Result<(), TypeError> {
        let insts = std::mem::take(&mut self.fn_instantiations);
        self.check_instantiation_bounds(&insts)?;
        let keys: Vec<String> = self.signatures.keys().cloned().collect();
        for key in keys {
            let Some(sig) = self.signatures.get(&key) else {
                continue;
            };
            if let Some(uses) = insts.get(&key).or_else(|| insts.get(&sig.name)) {
                let mut labels: Vec<String> = uses
                    .iter()
                    .map(|u| u.args.iter().map(format_ty).collect::<Vec<_>>().join(", "))
                    .collect();
                labels.sort();
                labels.dedup();
                if let Some(sig) = self.signatures.get_mut(&key) {
                    sig.instantiations = labels;
                }
            }
            let Some(sig) = self.signatures.get(&key) else {
                continue;
            };
            if sig.is_pub
                || !sig.inferred_from_use
                || sig.generics.is_empty()
                || sig.impl_ty.is_some()
            {
                continue;
            }
            let Some(uses) = insts.get(&key).or_else(|| insts.get(&sig.name)) else {
                continue;
            };
            if uses.is_empty() {
                continue;
            }
            let first = &uses[0].args;
            if !first.iter().all(ty_is_ground) {
                continue;
            }
            if !uses.iter().all(|u| &u.args == first) {
                continue;
            }
            if let Some(sig) = self.signatures.get_mut(&key) {
                sig.mono_args = Some(first.clone());
            }
        }
        Ok(())
    }

    fn infer_expr(&mut self, env: &mut TypeEnv, expr: &Expr) -> Result<Ty, TypeError> {
        match &expr.kind {
            ExprKind::Int(_) => Ok(Ty::Int),
            ExprKind::UInt(_) => Ok(Ty::Named {
                name: "u128".into(),
                args: vec![],
            }),
            ExprKind::Float(_) => Ok(Ty::Float),
            ExprKind::Bool(_) => Ok(Ty::Bool),
            ExprKind::Char(_) => Ok(Ty::Char),
            ExprKind::Str(_) | ExprKind::RawStr(_) => Ok(Ty::Str),
            ExprKind::Unit => Ok(Ty::Unit),
            ExprKind::Ident(id) if is_hole_ident(&id.name) => {
                Err(TypeError::HoleMisplaced { span: id.span })
            }
            ExprKind::Ident(id) => {
                let mut ty = self.lookup(env, &id.name, id.span)?;
                // Bare `none` is the absent `?T` value, same as `none()`.
                if id.name == "none"
                    && let Ty::Fn { params, ret } = &ty
                    && params.is_empty()
                    && matches!(**ret, Ty::Option(_))
                {
                    ty = (**ret).clone();
                }
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Block(b) => self.infer_block(env, b),
            ExprKind::If {
                cond,
                then_branch,
                else_branch,
            } => {
                let cty = self.infer_expr(env, cond)?;
                unify(&mut self.ctx, &cty, &Ty::Bool)?;
                let t = self.infer_expr(env, then_branch)?;
                if let Some(e) = else_branch {
                    let e_ty = self.infer_expr(env, e)?;
                    unify(&mut self.ctx, &t, &e_ty)?;
                }
                let t = self.ctx.apply(&t);
                self.record_expr_ty(expr.span, t.clone());
                Ok(t)
            }
            ExprKind::Match { scrutinee, arms } => {
                let scrut = self.infer_expr(env, scrutinee)?;
                let mut local = env.clone();
                let mut result = None;
                for arm in arms {
                    self.infer_pat(&mut local, &arm.pat, &scrut)?;
                    if let Some(g) = &arm.guard {
                        let gty = self.infer_expr(&mut local, g)?;
                        unify(&mut self.ctx, &gty, &Ty::Bool)?;
                    }
                    let body = self.infer_expr(&mut local, &arm.body)?;
                    result = Some(match result {
                        None => body,
                        Some(prev) => {
                            unify(&mut self.ctx, &prev, &body)?;
                            prev
                        }
                    });
                }
                let result = self.ctx.apply(&result.unwrap_or(Ty::Unit));
                self.record_expr_ty(expr.span, result.clone());
                Ok(result)
            }
            ExprKind::Lambda { params, body } => {
                let mut local = env.clone();
                let mut ptys = Vec::new();
                for p in params {
                    let ty = if let Some(ast_ty) = &p.ty {
                        self.ast_type(ast_ty)?
                    } else {
                        self.ctx.fresh()
                    };
                    ptys.push(self.ctx.apply(&ty));
                    local.insert(p.name.name.clone(), scheme(ty));
                }
                let ret = self.infer_expr(&mut local, body)?;
                Ok(Ty::Fn {
                    params: ptys,
                    ret: Box::new(self.ctx.apply(&ret)),
                })
            }
            ExprKind::Call { func, args } => {
                if let ExprKind::Ident(id) = &func.kind {
                    if !self.module_fn_shadows_std(&id.name) {
                        if let Some(ret) = self.infer_std_call(env, &id.name, args, expr.span)? {
                            self.record_expr_ty(expr.span, ret.clone());
                            return Ok(ret);
                        }
                        if stdlib_fn_modules().contains_key(&id.name)
                            && !matches!(id.name.as_str(), "get" | "len" | "push")
                        {
                            self.note_std_dep(&id.name);
                        }
                    }
                    if let Some((crate_name, item)) = self.undeclared_rust.get(&id.name) {
                        return Err(TypeError::UndeclaredRustImport {
                            crate_name: crate_name.clone(),
                            item: item.clone(),
                            span: expr.span,
                        });
                    }
                }
                // Inherent methods parse as Call(Field(...), args) — not MethodCall.
                if let ExprKind::Field { base, field } = &func.kind
                    && let Some(ret) = self.try_infer_method_call(env, base, field, args)?
                {
                    return Ok(ret);
                }
                let ft = self.infer_expr(env, func)?;
                let ft = self.ctx.apply(&ft);
                let (params, ret) = match ft {
                    Ty::Fn { params, ret } => (params, ret),
                    Ty::Var(v) => {
                        let ps: Vec<_> = (0..args.len()).map(|_| self.ctx.fresh()).collect();
                        let ret = self.ctx.fresh();
                        unify(
                            &mut self.ctx,
                            &Ty::Var(v),
                            &Ty::Fn {
                                params: ps.clone(),
                                ret: Box::new(ret.clone()),
                            },
                        )?;
                        (ps, Box::new(ret))
                    }
                    other => {
                        return Err(TypeError::UnifyAt {
                            message: format!("type mismatch: expected function, found {other:?}"),
                            span: expr.span,
                        });
                    }
                };
                if args.len() != params.len() {
                    return Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: format!("{} arguments", params.len()),
                        found: format!("{} arguments", args.len()),
                    }));
                }
                for (arg, pty) in args.iter().zip(params.iter()) {
                    let aty = self.infer_call_arg(env, arg, pty)?;
                    self.unify_or_shape_checking(arg, &aty, pty)?;
                }
                if let ExprKind::Ident(id) = &func.kind {
                    let applied: Vec<Ty> = params.iter().map(|p| self.ctx.apply(p)).collect();
                    if applied.iter().all(ty_is_ground) {
                        self.propagate_callee_bounds(&id.name, &applied);
                        let inst_key = format!("{}::{}", self.current_module, id.name);
                        self.fn_instantiations
                            .entry(inst_key)
                            .or_default()
                            .push(CallInst {
                                args: applied,
                                span: expr.span,
                            });
                    }
                }
                let ret = self.ctx.apply(&ret);
                self.record_expr_ty(expr.span, ret.clone());
                Ok(ret)
            }
            ExprKind::Field { base, field } => {
                // Opaque `extern rust` handles expose no fields or methods (#178).
                if let ExprKind::Ident(id) = &base.kind
                    && !self.opaque_types.is_empty()
                    && let Ok(t) = self.lookup(env, &id.name, id.span)
                    && let applied = self.ctx.apply(&t)
                    && self.is_opaque_ty(&applied)
                {
                    let full = format_ty(&applied);
                    return Err(TypeError::OpaqueMember {
                        ty: full.rsplit("::").next().unwrap_or(&full).to_string(),
                        field: field.name.clone(),
                        span: field.span,
                    });
                }
                // Enum variants: Color.Red (unit) / Color.Custom (ctor fn type)
                if let ExprKind::Ident(id) = &base.kind
                    && let Some(variants) = self.enums.get(&id.name)
                {
                    return match variants.get(&field.name) {
                        Some(payload) if payload.is_empty() => Ok(Ty::Named {
                            name: id.name.clone(),
                            args: vec![],
                        }),
                        Some(payload) => Ok(Ty::Fn {
                            params: payload.clone(),
                            ret: Box::new(Ty::Named {
                                name: id.name.clone(),
                                args: vec![],
                            }),
                        }),
                        None => Err(TypeError::UnknownName {
                            name: format!("{}.{}", id.name, field.name),
                            span: field.span,
                        }),
                    };
                }
                // Associated inherent method as a value: `Vec2.new` → fn type (no self).
                if let ExprKind::Ident(id) = &base.kind
                    && self.structs.contains_key(&id.name)
                    && let Some(sig) = self.method_sig(&id.name, &field.name)
                {
                    let has_self = sig
                        .params
                        .first()
                        .map(|(n, _)| n == "self")
                        .unwrap_or(false);
                    if !has_self {
                        let params: Vec<Ty> = sig.params.iter().map(|(_, t)| t.clone()).collect();
                        return Ok(Ty::Fn {
                            params,
                            ret: Box::new(sig.ret.clone()),
                        });
                    }
                }
                let base_ty = self.infer_expr(env, base)?;
                let ft = self.field_type(&base_ty, &field.name, field.span)?;
                self.record_expr_ty(expr.span, ft.clone());
                Ok(ft)
            }
            ExprKind::Unary { op, expr } => match op {
                UnaryOp::Not => {
                    let t = self.infer_expr(env, expr)?;
                    unify(&mut self.ctx, &t, &Ty::Bool)?;
                    Ok(Ty::Bool)
                }
                UnaryOp::Neg => {
                    let t = self.infer_expr(env, expr)?;
                    let t = self.ctx.apply(&t);
                    if matches!(t, Ty::Float) {
                        Ok(Ty::Float)
                    } else if matches!(t, Ty::Int | Ty::UInt) {
                        Ok(Ty::Int)
                    } else if integer_family(&t).is_some() {
                        Ok(t)
                    } else {
                        unify(&mut self.ctx, &t, &Ty::Int)?;
                        Ok(Ty::Int)
                    }
                }
                UnaryOp::BitNot => {
                    let t = self.infer_expr(env, expr)?;
                    let t = self.ctx.apply(&t);
                    if integer_family(&t).is_some() {
                        Ok(t)
                    } else {
                        Err(TypeError::BitwiseMismatch {
                            left: format_ty(&t),
                            right: "integer".into(),
                            span: expr.span,
                        })
                    }
                }
            },
            ExprKind::Cast { expr: inner, ty } => self.infer_cast(env, expr.span, inner, ty),
            ExprKind::Binary { op, left, right } => self.infer_binary(env, *op, left, right),
            ExprKind::StructLit { name, fields } => {
                let ty = self.check_struct_lit(env, name, fields)?;
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::ObjectLit { fields } => {
                let ty = self.check_object_lit(env, fields, expr.span)?;
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Bind { pat, value, .. } => {
                let ty = self.infer_value(env, value)?;
                let mut local = env.clone();
                self.infer_pat(&mut local, pat, &ty)?;
                Ok(Ty::Unit)
            }
            ExprKind::Pipe { left, right } => {
                let lt = self.infer_expr(env, left)?;
                let mut local = env.clone();
                let v = self.ctx.fresh();
                local.insert("_pipe".to_string(), scheme(v.clone()));
                unify(&mut self.ctx, &lt, &v)?;
                self.infer_expr(&mut local, right)
            }
            ExprKind::Return(Some(e)) => {
                self.infer_expr(env, e)?;
                Ok(Ty::Never)
            }
            ExprKind::Return(None) => Ok(Ty::Never),
            ExprKind::Try(inner) => {
                let t = self.infer_expr(env, inner)?;
                match self.ctx.apply(&t) {
                    Ty::Option(inner) => Ok(*inner),
                    other => {
                        let fresh = self.ctx.fresh();
                        unify(&mut self.ctx, &other, &Ty::Option(Box::new(fresh.clone())))?;
                        Ok(self.ctx.apply(&fresh))
                    }
                }
            }
            ExprKind::Catch { body, arms } => {
                let _ = self.infer_expr(env, body)?;
                let mut result = None;
                for arm in arms {
                    let body_ty = self.infer_expr(env, &arm.body)?;
                    result = Some(match result {
                        None => body_ty,
                        Some(prev) => {
                            unify(&mut self.ctx, &prev, &body_ty)?;
                            prev
                        }
                    });
                }
                Ok(result.unwrap_or(Ty::Unit))
            }
            ExprKind::Async(inner) => {
                let inner_ty = self.infer_expr(env, inner)?;
                Ok(Ty::Named {
                    name: "Future".into(),
                    args: vec![self.ctx.apply(&inner_ty)],
                })
            }
            ExprKind::Await(inner) => {
                let t = self.infer_expr(env, inner)?;
                match self.ctx.apply(&t) {
                    Ty::Named { name, args } if name == "Future" && args.len() == 1 => {
                        Ok(args[0].clone())
                    }
                    other => {
                        let fresh = self.ctx.fresh();
                        unify(
                            &mut self.ctx,
                            &other,
                            &Ty::Named {
                                name: "Future".into(),
                                args: vec![fresh.clone()],
                            },
                        )?;
                        Ok(self.ctx.apply(&fresh))
                    }
                }
            }
            ExprKind::Unsafe(inner) => self.infer_expr(env, inner),
            ExprKind::Spawn(inner) => {
                self.infer_expr(env, inner)?;
                Ok(Ty::Named {
                    name: "JoinHandle".into(),
                    args: vec![],
                })
            }
            ExprKind::While { cond, body } => {
                let cty = self.infer_expr(env, cond)?;
                unify(&mut self.ctx, &cty, &Ty::Bool)?;
                self.infer_expr(env, body)?;
                Ok(Ty::Unit)
            }
            ExprKind::For { pat, iter, body } => {
                let iter_ty = self.infer_expr(env, iter)?;
                if let Some((_, val)) = coll_parts(&self.ctx.apply(&iter_ty)) {
                    let hint = if val.is_some() {
                        "for k in keys(m)"
                    } else {
                        "for x in to_vec(s)"
                    };
                    return Err(TypeError::CollectionArg {
                        message: format!(
                            "`for` cannot loop over a `set` or `map` directly; use `{hint}` (sorted order)"
                        ),
                        span: iter.span,
                    });
                }
                let elem = self.ctx.fresh();
                let vec_ty = vec_of(elem.clone());
                unify(&mut self.ctx, &iter_ty, &vec_ty)?;
                let item_ty = match self.ctx.apply(&iter_ty) {
                    Ty::Named { name, args } if name == "vec" && args.len() == 1 => args[0].clone(),
                    _ => self.ctx.apply(&elem),
                };
                let mut local = env.clone();
                self.infer_pat(&mut local, pat, &item_ty)?;
                self.infer_expr(&mut local, body)?;
                Ok(Ty::Unit)
            }
            ExprKind::Loop(body) => {
                let break_ty = self.ctx.fresh();
                self.loop_break_tys.push(break_ty.clone());
                let _ = self.infer_expr(env, body)?;
                self.loop_break_tys.pop();
                Ok(self.ctx.apply(&break_ty))
            }
            ExprKind::Break(value) => {
                let vt = if let Some(v) = value {
                    self.infer_expr(env, v)?
                } else {
                    Ty::Unit
                };
                if let Some(expected) = self.loop_break_tys.last().cloned() {
                    unify(&mut self.ctx, &vt, &expected)?;
                }
                Ok(Ty::Never)
            }
            ExprKind::Continue => Ok(Ty::Never),
            ExprKind::Assign { target, value } => {
                self.reject_const_assign(env, target)?;
                let expected = self.lookup(env, &target.name, target.span)?;
                let got = self.infer_value(env, value)?;
                self.unify_checking(value, &got, &expected)
                    .map_err(|e| TypeError::UnifyAt {
                        message: e.to_string(),
                        span: expr.span,
                    })?;
                Ok(Ty::Unit)
            }
            ExprKind::Index { base, index } => {
                let elem = self.infer_index(env, base, index, expr.span)?;
                self.record_expr_ty(expr.span, elem.clone());
                Ok(elem)
            }
            ExprKind::Slice { base, lo, hi } => {
                let ty = self.infer_slice(env, base, lo.as_deref(), hi.as_deref(), expr.span)?;
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::IndexAssign { base, index, value } => {
                let elem = self.infer_index(env, base, index, expr.span)?;
                let got = self.infer_value(env, value)?;
                self.unify_checking(value, &got, &elem)
                    .map_err(|e| TypeError::UnifyAt {
                        message: e.to_string(),
                        span: expr.span,
                    })?;
                Ok(Ty::Unit)
            }
            ExprKind::Array(elems) => {
                let elem = self.ctx.fresh();
                for e in elems {
                    let et = self.infer_expr(env, e)?;
                    self.unify_checking(e, &et, &elem)?;
                }
                let ty = vec_of(self.ctx.apply(&elem));
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            _ => Ok(self.ctx.fresh()),
        }
    }

    /// Check `expr` against an expected type so JSON / `[T; N]` literals
    /// see the slot before defaulting to homogeneous `vec` (#166, #167, #169).
    fn check_expr_against(
        &mut self,
        env: &mut TypeEnv,
        expr: &Expr,
        expected: &Ty,
    ) -> Result<Ty, TypeError> {
        let expected = self.ctx.apply(expected);
        if is_json_ty(&expected) {
            return self.check_json_value(env, expr);
        }
        if let (ExprKind::Array(elems), Ty::Array { .. }) = (&expr.kind, &expected) {
            return self.check_array_lit(env, elems, &expected, expr.span);
        }
        if let ExprKind::ObjectLit { fields } = &expr.kind {
            let got = self.check_object_lit(env, fields, expr.span)?;
            self.unify_checking(expr, &got, &expected)?;
            return Ok(self.ctx.apply(&expected));
        }
        let got = self.infer_expr(env, expr)?;
        self.unify_checking(expr, &got, &expected)?;
        Ok(self.ctx.apply(&expected))
    }

    fn check_object_lit(
        &mut self,
        env: &mut TypeEnv,
        fields: &[FieldInit],
        span: Span,
    ) -> Result<Ty, TypeError> {
        for f in fields {
            self.check_json_value(env, &f.value)?;
        }
        let ty = json_ty();
        self.record_expr_ty(span, ty.clone());
        Ok(ty)
    }

    /// Check an expression as a JSON value (object / array / scalar / none) (#166, #169).
    fn check_json_value(&mut self, env: &mut TypeEnv, expr: &Expr) -> Result<Ty, TypeError> {
        match &expr.kind {
            ExprKind::ObjectLit { fields } => self.check_object_lit(env, fields, expr.span),
            ExprKind::Array(elems) => {
                for e in elems {
                    self.check_json_value(env, e)?;
                }
                let ty = json_ty();
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Ident(id) if id.name == "none" => {
                let ty = json_ty();
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::RawStr(_)
            | ExprKind::Char(_) => {
                let _ = self.infer_expr(env, expr)?;
                let ty = json_ty();
                self.record_expr_ty(expr.span, ty.clone());
                Ok(ty)
            }
            _ => {
                let got = self.infer_expr(env, expr)?;
                let got = self.ctx.apply(&got);
                if is_json_ty(&got)
                    || matches!(
                        got,
                        Ty::Int
                            | Ty::UInt
                            | Ty::Float
                            | Ty::Bool
                            | Ty::Str
                            | Ty::StrSlice
                            | Ty::Char
                    )
                    || matches!(&got, Ty::Named { name, .. } if name == "vec")
                    || matches!(&got, Ty::Option(_))
                {
                    let ty = json_ty();
                    self.record_expr_ty(expr.span, ty.clone());
                    Ok(ty)
                } else if matches!(got, Ty::Var(_)) {
                    Ok(got)
                } else {
                    Err(TypeError::InvalidJsonValue {
                        found: format_ty(&got),
                        span: expr.span,
                    })
                }
            }
        }
    }

    fn check_array_lit(
        &mut self,
        env: &mut TypeEnv,
        elems: &[Expr],
        expected: &Ty,
        span: Span,
    ) -> Result<Ty, TypeError> {
        let expected = self.ctx.apply(expected);
        match &expected {
            Ty::Array { elem, len } => {
                if elems.len() as u64 != *len {
                    return Err(TypeError::ArrayLen {
                        expected: *len,
                        found: elems.len(),
                        span,
                    });
                }
                let elem = elem.as_ref().clone();
                for e in elems {
                    let et = self.infer_expr(env, e)?;
                    self.unify_checking(e, &et, &elem)?;
                }
                let ty = Ty::Array {
                    elem: Box::new(self.ctx.apply(&elem)),
                    len: *len,
                };
                self.record_expr_ty(span, ty.clone());
                Ok(ty)
            }
            _ if is_json_ty(&expected) => {
                for e in elems {
                    self.check_json_value(env, e)?;
                }
                let ty = json_ty();
                self.record_expr_ty(span, ty.clone());
                Ok(ty)
            }
            _ => {
                let elem = self.ctx.fresh();
                for e in elems {
                    let et = self.infer_expr(env, e)?;
                    self.unify_checking(e, &et, &elem)?;
                }
                let ty = vec_of(self.ctx.apply(&elem));
                unify(&mut self.ctx, &ty, &expected).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span,
                })?;
                self.record_expr_ty(span, ty.clone());
                Ok(ty)
            }
        }
    }

    fn infer_binary(
        &mut self,
        env: &mut TypeEnv,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<Ty, TypeError> {
        let lt = self.infer_expr(env, left)?;
        let rt = self.infer_expr(env, right)?;
        match op {
            BinaryOp::Concat => {
                unify(&mut self.ctx, &lt, &Ty::Str)?;
                unify(&mut self.ctx, &rt, &Ty::StrSlice)?;
                Ok(Ty::Str)
            }
            BinaryOp::Mod => self.infer_int_binary(&lt, &rt, left, right, false),
            BinaryOp::WrappingAdd | BinaryOp::WrappingSub | BinaryOp::WrappingMul => {
                self.infer_int_binary(&lt, &rt, left, right, true)
            }
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                unify(&mut self.ctx, &lt, &rt).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: left.span,
                })?;
                let l = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if integer_family(&l).is_some() && l == r {
                    Ok(l)
                } else {
                    Err(TypeError::BitwiseMismatch {
                        left: format_ty(&l),
                        right: format_ty(&r),
                        span: left.span,
                    })
                }
            }
            BinaryOp::Shl | BinaryOp::Shr => self.infer_shift(env, left, right, &lt, &rt),
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                let l = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if matches!(l, Ty::Float) && matches!(r, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(right, false);
                    return Ok(Ty::Float);
                }
                if matches!(r, Ty::Float) && matches!(l, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(left, false);
                    return Ok(Ty::Float);
                }
                unify(&mut self.ctx, &lt, &rt)?;
                let t = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if matches!(t, Ty::Float) || matches!(r, Ty::Float) {
                    unify(&mut self.ctx, &t, &Ty::Float)?;
                    Ok(Ty::Float)
                } else if integer_family(&t).is_some() && t == r {
                    Ok(t)
                } else if matches!(t, Ty::Int | Ty::UInt) || matches!(r, Ty::Int | Ty::UInt) {
                    unify(&mut self.ctx, &t, &Ty::Int)?;
                    Ok(Ty::Int)
                } else if let Some(op) = arith_trait_name(op) {
                    self.record_arith(&t, op);
                    Ok(t)
                } else {
                    unify(&mut self.ctx, &t, &Ty::Int)?;
                    Ok(Ty::Int)
                }
            }
            BinaryOp::Pow => {
                self.unify_checking(left, &lt, &Ty::Float)?;
                self.unify_checking(right, &rt, &Ty::Float)?;
                Ok(Ty::Float)
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                let l = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if matches!(l, Ty::Float) && matches!(r, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(right, false);
                    return Ok(Ty::Bool);
                }
                if matches!(r, Ty::Float) && matches!(l, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(left, false);
                    return Ok(Ty::Bool);
                }
                unify(&mut self.ctx, &lt, &rt)?;
                let l = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if let (Ty::Named { name, args: la }, Ty::Named { name: rn, args: ra }) = (&l, &r)
                    && name == "vec"
                    && rn == "vec"
                    && la.len() == 1
                    && ra.len() == 1
                {
                    unify(&mut self.ctx, &la[0], &ra[0])?;
                    self.require_equality(&la[0], left.span)?;
                }
                Ok(Ty::Bool)
            }
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let l = self.ctx.apply(&lt);
                let r = self.ctx.apply(&rt);
                if matches!(l, Ty::Float) && matches!(r, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(right, false);
                    return Ok(Ty::Bool);
                }
                if matches!(r, Ty::Float) && matches!(l, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(left, false);
                    return Ok(Ty::Bool);
                }
                unify(&mut self.ctx, &lt, &rt)?;
                Ok(Ty::Bool)
            }
            BinaryOp::In => self.infer_in_op(env, left, right, lt, rt),
            BinaryOp::And | BinaryOp::Or => {
                unify(&mut self.ctx, &lt, &Ty::Bool)?;
                unify(&mut self.ctx, &rt, &Ty::Bool)?;
                Ok(Ty::Bool)
            }
        }
    }

    fn infer_value(&mut self, env: &mut TypeEnv, expr: &Expr) -> Result<Ty, TypeError> {
        if count_holes(expr) > 0 {
            self.infer_hole_lambda(env, expr, None)
        } else {
            self.infer_expr(env, expr)
        }
    }

    fn infer_call_arg(
        &mut self,
        env: &mut TypeEnv,
        arg: &Expr,
        expected: &Ty,
    ) -> Result<Ty, TypeError> {
        let expected = self.ctx.apply(expected);
        if count_holes(arg) > 0 {
            return self.infer_hole_lambda(env, arg, Some(&expected));
        }
        if is_json_ty(&expected) {
            return self.check_json_value(env, arg);
        }
        if let (ExprKind::Array(elems), Ty::Array { .. }) = (&arg.kind, &expected) {
            return self.check_array_lit(env, elems, &expected, arg.span);
        }
        if let ExprKind::ObjectLit { fields } = &arg.kind {
            return self.check_object_lit(env, fields, arg.span);
        }
        self.infer_expr(env, arg)
    }

    fn infer_hole_lambda(
        &mut self,
        env: &mut TypeEnv,
        expr: &Expr,
        expected: Option<&Ty>,
    ) -> Result<Ty, TypeError> {
        let found = count_holes(expr);
        if found == 0 {
            return self.infer_expr(env, expr);
        }
        if let Some(exp) = expected {
            match self.ctx.apply(exp) {
                Ty::Fn { params, .. } if params.len() != found => {
                    return Err(TypeError::HoleArity {
                        expected: params.len(),
                        found,
                        span: expr.span,
                    });
                }
                Ty::Fn { .. } => {}
                _ => return Err(TypeError::HoleMisplaced { span: expr.span }),
            }
        }
        let lifted = lift_holes(expr).expect("count_holes > 0");
        self.infer_expr(env, &lifted)
    }

    fn infer_block(&mut self, env: &mut TypeEnv, block: &Block) -> Result<Ty, TypeError> {
        let mut local = env.clone();
        for stmt in &block.stmts {
            match stmt {
                Stmt::Bind { pat, value, .. } => {
                    let ty = self.infer_value(&mut local, value)?;
                    self.infer_pat(&mut local, pat, &ty)?;
                }
                Stmt::Assign { target, value } => {
                    self.reject_const_assign(&local, target)?;
                    let expected = self.lookup(&local, &target.name, target.span)?;
                    let got = self.infer_value(&mut local, value)?;
                    self.unify_checking(value, &got, &expected)?;
                }
                Stmt::Expr(e) => {
                    self.infer_expr(&mut local, e)?;
                }
            }
        }
        if let Some(tail) = &block.tail {
            self.infer_expr(&mut local, tail)
        } else {
            Ok(Ty::Unit)
        }
    }

    fn infer_pat(&mut self, env: &mut TypeEnv, pat: &Pat, ty: &Ty) -> Result<(), TypeError> {
        match &pat.kind {
            PatKind::Wildcard => Ok(()),
            PatKind::Ident(id) => {
                // Value restriction (#78): locals and `mut` bindings stay monomorphic.
                env.insert(id.name.clone(), scheme(self.ctx.apply(ty)));
                Ok(())
            }
            PatKind::Tuple(pats) => {
                if let Ty::Tuple(ts) = self.ctx.apply(ty) {
                    for (p, t) in pats.iter().zip(ts) {
                        self.infer_pat(env, p, &t)?;
                    }
                    Ok(())
                } else {
                    let vars: Vec<_> = (0..pats.len()).map(|_| self.ctx.fresh()).collect();
                    unify(&mut self.ctx, ty, &Ty::Tuple(vars.clone()))?;
                    for (p, t) in pats.iter().zip(vars) {
                        self.infer_pat(env, p, &t)?;
                    }
                    Ok(())
                }
            }
            PatKind::Enum {
                name,
                variant,
                args,
            } => {
                let enum_ty = Ty::Named {
                    name: name.name.clone(),
                    args: vec![],
                };
                unify(&mut self.ctx, ty, &enum_ty)?;
                let Some(variants) = self.enums.get(&name.name) else {
                    return Err(TypeError::UnknownType {
                        name: name.name.clone(),
                        span: name.span,
                    });
                };
                let Some(payload) = variants.get(&variant.name) else {
                    return Err(TypeError::UnknownName {
                        name: format!("{}.{}", name.name, variant.name),
                        span: variant.span,
                    });
                };
                if args.len() != payload.len() {
                    return Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: format!("{} payload fields", payload.len()),
                        found: format!("{} pattern args", args.len()),
                    }));
                }
                let payload = payload.clone();
                for (arg, field_ty) in args.iter().zip(payload) {
                    self.infer_pat(env, arg, &field_ty)?;
                }
                Ok(())
            }
            PatKind::OptionSome(inner) => {
                let inner_ty = match self.ctx.apply(ty) {
                    Ty::Option(inner) => *inner,
                    other => {
                        let fresh = self.ctx.fresh();
                        unify(&mut self.ctx, &other, &Ty::Option(Box::new(fresh.clone())))?;
                        fresh
                    }
                };
                self.infer_pat(env, inner, &inner_ty)
            }
            PatKind::OptionNone => {
                let inner = self.ctx.fresh();
                unify(&mut self.ctx, ty, &Ty::Option(Box::new(inner)))?;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn check_struct_lit(
        &mut self,
        env: &mut TypeEnv,
        name: &Ident,
        fields: &[FieldInit],
    ) -> Result<Ty, TypeError> {
        let schema =
            self.structs
                .get(&name.name)
                .cloned()
                .ok_or_else(|| TypeError::UnknownType {
                    name: name.name.clone(),
                    span: name.span,
                })?;
        let gens = self
            .type_params
            .get(&name.name)
            .cloned()
            .unwrap_or_default();
        let subst: BTreeMap<String, Ty> =
            gens.iter().map(|g| (g.clone(), self.ctx.fresh())).collect();
        let schema: BTreeMap<String, Ty> = schema
            .iter()
            .map(|(k, v)| (k.clone(), subst_named_params(v, &subst)))
            .collect();
        let field_types: Vec<_> = fields
            .iter()
            .map(|field| {
                schema
                    .get(&field.name.name)
                    .cloned()
                    .ok_or_else(|| TypeError::UnknownType {
                        name: field.name.name.clone(),
                        span: field.name.span,
                    })
            })
            .collect::<Result<_, _>>()?;
        for (field, expected) in fields.iter().zip(field_types) {
            let got = self.infer_expr(env, &field.value)?;
            self.unify_checking(&field.value, &got, &expected)?;
        }
        let args: Vec<Ty> = gens
            .iter()
            .map(|g| self.ctx.apply(subst.get(g).expect("generic subst")))
            .collect();
        Ok(Ty::Named {
            name: name.name.clone(),
            args,
        })
    }

    fn method_sig(&self, ty_name: &str, method: &str) -> Option<&InferredSig> {
        let key = self.inherent_methods.get(ty_name)?.get(method)?;
        self.signatures.get(key)
    }

    /// Resolve `Type.assoc(args)` / `recv.method(args)` for inherent impls (§5.4).
    /// Returns `Ok(None)` when this is not an inherent-method call (caller falls through).
    fn try_infer_method_call(
        &mut self,
        env: &mut TypeEnv,
        base: &Expr,
        field: &Ident,
        args: &[Expr],
    ) -> Result<Option<Ty>, TypeError> {
        // Associated: `Vec2.new(x, y)` — base is a known struct type name, not an enum.
        if let ExprKind::Ident(id) = &base.kind
            && self.structs.contains_key(&id.name)
            && !self.enums.contains_key(&id.name)
            && let Some(sig) = self.method_sig(&id.name, &field.name).cloned()
        {
            let has_self = sig
                .params
                .first()
                .map(|(n, _)| n == "self")
                .unwrap_or(false);
            if has_self {
                return Err(TypeError::Unify(UnifyError::Mismatch {
                    expected: format!("instance method `{}.{}(self, …)`", id.name, field.name),
                    found: "associated call on type name".into(),
                }));
            }
            if args.len() != sig.params.len() {
                return Err(TypeError::Unify(UnifyError::Mismatch {
                    expected: format!("{} arguments", sig.params.len()),
                    found: format!("{} arguments", args.len()),
                }));
            }
            for (arg, (_, pty)) in args.iter().zip(sig.params.iter()) {
                let aty = self.infer_expr(env, arg)?;
                self.unify_checking(arg, &aty, pty)?;
            }
            return Ok(Some(self.ctx.apply(&sig.ret)));
        }

        // Instance: `v.magnitude()` / `v.scale(2.0)` / generic `x.show()` → `T: Show` (#84).
        let base_ty = self.infer_expr(env, base)?;
        let base_ty = self.ctx.apply(&base_ty);
        if self.is_bound_subject(&base_ty)
            && let Some(ret) = self.try_infer_bound_method(env, &base_ty, field, args)?
        {
            return Ok(Some(ret));
        }

        let candidate_tys: Vec<String> = self
            .inherent_methods
            .iter()
            .filter_map(|(ty, methods)| {
                if methods.contains_key(&field.name) {
                    Some(ty.clone())
                } else {
                    None
                }
            })
            .collect();
        if candidate_tys.is_empty() {
            return Ok(None);
        }

        let ty_name = match &base_ty {
            Ty::Named { name, .. } => name.clone(),
            Ty::Var(v) if candidate_tys.len() == 1 => {
                let name = candidate_tys[0].clone();
                unify(
                    &mut self.ctx,
                    &Ty::Var(*v),
                    &Ty::Named {
                        name: name.clone(),
                        args: vec![],
                    },
                )?;
                name
            }
            _ => return Ok(None),
        };

        let Some(sig) = self.method_sig(&ty_name, &field.name).cloned() else {
            return Ok(None);
        };
        let has_self = sig
            .params
            .first()
            .map(|(n, _)| n == "self")
            .unwrap_or(false);
        if !has_self {
            // Associated method called on a value — not supported.
            return Ok(None);
        }
        let self_ty = Ty::Named {
            name: ty_name,
            args: vec![],
        };
        unify(&mut self.ctx, &base_ty, &self_ty)?;
        let param_tys: Vec<&Ty> = sig.params.iter().skip(1).map(|(_, t)| t).collect();
        if args.len() != param_tys.len() {
            return Err(TypeError::Unify(UnifyError::Mismatch {
                expected: format!("{} arguments", param_tys.len()),
                found: format!("{} arguments", args.len()),
            }));
        }
        for (arg, pty) in args.iter().zip(param_tys) {
            let aty = self.infer_expr(env, arg)?;
            self.unify_checking(arg, &aty, pty)?;
        }
        Ok(Some(self.ctx.apply(&sig.ret)))
    }

    fn field_type(&mut self, base: &Ty, field: &str, span: Span) -> Result<Ty, TypeError> {
        let base = self.ctx.apply(base);
        if let Ty::Named { name, args } = &base
            && let Some(fields) = self.instantiate_schema(name, args)
        {
            return fields.get(field).cloned().ok_or(TypeError::UnknownType {
                name: field.to_string(),
                span,
            });
        }
        // Unannotated params stay as type vars. If exactly one known struct has
        // this field, constrain the var to that struct (issue #12).
        // Exclude shapes — they are constraints, not concrete constructors.
        if let Ty::Var(v) = base {
            let visible: Vec<(&String, &Ty)> = self
                .structs
                .iter()
                .filter(|(name, _)| !self.shapes.contains(*name))
                .filter(|(name, _)| {
                    self.struct_modules
                        .get(*name)
                        .map(|m| m == &self.current_module)
                        .unwrap_or(true)
                        || self.imported_types.contains(*name)
                })
                .filter_map(|(name, fields)| fields.get(field).map(|ty| (name, ty)))
                .collect();
            let mut candidates = if !visible.is_empty() {
                visible
            } else {
                self.structs
                    .iter()
                    .filter(|(name, _)| !self.shapes.contains(*name))
                    .filter_map(|(name, fields)| fields.get(field).map(|ty| (name, ty)))
                    .collect()
            };
            candidates.sort_by(|a, b| a.0.cmp(b.0));
            match candidates.as_slice() {
                [(name, field_ty)] => {
                    unify(
                        &mut self.ctx,
                        &Ty::Var(v),
                        &Ty::Named {
                            name: (*name).clone(),
                            args: vec![],
                        },
                    )?;
                    return Ok((*field_ty).clone());
                }
                [] => {}
                many => {
                    let names = many
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(TypeError::AmbiguousField {
                        field: field.to_string(),
                        candidates: names,
                        span,
                    });
                }
            }
        }
        Err(TypeError::UnknownType {
            name: field.to_string(),
            span,
        })
    }

    fn is_int_literal(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Int(_) => true,
            ExprKind::Unary {
                op: UnaryOp::Neg,
                expr,
            } => Self::is_int_literal(expr),
            _ => false,
        }
    }

    fn record_int_to_float(&mut self, expr: &Expr, explicit: bool) {
        let literal = Self::is_int_literal(expr);
        self.coercions.push(NumericCoercion {
            span: expr.span,
            literal,
            explicit,
            to_float: true,
        });
        if !literal && !explicit {
            self.warnings
                .push(TypeWarning::IntToFloat { span: expr.span });
        }
    }

    fn unify_checking(&mut self, expr: &Expr, got: &Ty, expected: &Ty) -> Result<(), TypeError> {
        let got = self.ctx.apply(got);
        let expected = self.ctx.apply(expected);
        if matches!(expected, Ty::Float) && matches!(got, Ty::Int | Ty::UInt) {
            self.record_int_to_float(expr, false);
            return Ok(());
        }
        // Annotated / return-checked `[T; N] = [ … ]` (#167): length + elem vs vec default.
        if let (ExprKind::Array(elems), Ty::Array { elem, len }) = (&expr.kind, &expected) {
            if elems.len() as u64 != *len {
                return Err(TypeError::ArrayLen {
                    expected: *len,
                    found: elems.len(),
                    span: expr.span,
                });
            }
            let got_elem = match &got {
                Ty::Named { name, args } if name == "vec" && args.len() == 1 => args[0].clone(),
                Ty::Array { elem, .. } => elem.as_ref().clone(),
                other => other.clone(),
            };
            let elem_ty = self.ctx.apply(elem);
            if matches!(elem_ty, Ty::Float) && matches!(got_elem, Ty::Int | Ty::UInt) {
                for e in elems {
                    if matches!(e.kind, ExprKind::Int(_)) {
                        self.record_int_to_float(e, false);
                    }
                }
            } else {
                unify(&mut self.ctx, &got_elem, &elem_ty)?;
            }
            let elem_applied = self.ctx.apply(&elem_ty);
            self.record_expr_ty(
                expr.span,
                Ty::Array {
                    elem: Box::new(elem_applied),
                    len: *len,
                },
            );
            return Ok(());
        }
        if is_json_ty(&expected)
            && (is_json_ty(&got)
                || matches!(expr.kind, ExprKind::ObjectLit { .. } | ExprKind::Array(_)))
        {
            return Ok(());
        }
        unify(&mut self.ctx, &got, &expected)?;
        Ok(())
    }

    fn unify_or_shape_checking(
        &mut self,
        expr: &Expr,
        actual: &Ty,
        expected: &Ty,
    ) -> Result<(), TypeError> {
        let got = self.ctx.apply(actual);
        let expected_ty = self.ctx.apply(expected);
        if matches!(expected_ty, Ty::Float) && matches!(got, Ty::Int | Ty::UInt) {
            self.record_int_to_float(expr, false);
            return Ok(());
        }
        self.unify_or_shape(actual, expected)
    }

    fn infer_cast(
        &mut self,
        env: &mut TypeEnv,
        span: Span,
        inner: &Expr,
        ty: &Type,
    ) -> Result<Ty, TypeError> {
        let from = self.infer_expr(env, inner)?;
        let to = self.ast_type(ty)?;
        let from = self.ctx.apply(&from);
        let to = self.ctx.apply(&to);
        match (&from, &to) {
            (Ty::Int | Ty::UInt | Ty::Float, Ty::Float) => {
                if matches!(from, Ty::Int | Ty::UInt) {
                    self.record_int_to_float(inner, true);
                }
                Ok(Ty::Float)
            }
            (Ty::Int | Ty::UInt | Ty::Float, Ty::Int) => {
                if matches!(from, Ty::Float) {
                    self.coercions.push(NumericCoercion {
                        span: inner.span,
                        literal: false,
                        explicit: true,
                        to_float: false,
                    });
                }
                Ok(Ty::Int)
            }
            (from_ty, to_ty) => {
                if let Some(t) = cast_integer(from_ty, to_ty) {
                    Ok(t)
                } else {
                    Err(TypeError::InvalidCast {
                        from: format_ty(&from),
                        to: format_ty(&to),
                        span,
                    })
                }
            }
        }
    }

    /// Unify normally, or accept structural match when the expected type is a shape (§3.5).
    fn unify_or_shape(&mut self, actual: &Ty, expected: &Ty) -> Result<(), TypeError> {
        let expected = self.ctx.apply(expected);
        if let Ty::Named { name, args } = &expected
            && self.shapes.contains(name)
        {
            return self.check_shape_arg(actual, name, args);
        }
        unify(&mut self.ctx, actual, &expected)?;
        Ok(())
    }

    fn check_shape_arg(
        &mut self,
        actual: &Ty,
        shape_name: &str,
        shape_args: &[Ty],
    ) -> Result<(), TypeError> {
        let actual = self.ctx.apply(actual);
        let Some(shape_fields) = self.instantiate_schema(shape_name, shape_args) else {
            return Err(TypeError::UnknownType {
                name: shape_name.to_string(),
                span: Span::new(0, 0),
            });
        };
        match &actual {
            Ty::Named { name, args } if name == shape_name => {
                if args.len() == shape_args.len() {
                    for (a, b) in args.iter().zip(shape_args) {
                        unify(&mut self.ctx, a, b)?;
                    }
                }
                Ok(())
            }
            Ty::Named { name, args } => {
                let Some(fields) = self.instantiate_schema(name, args) else {
                    return Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: format!("type satisfying shape `{shape_name}`"),
                        found: name.clone(),
                    }));
                };
                for (fname, fty) in &shape_fields {
                    let Some(aty) = fields.get(fname) else {
                        return Err(TypeError::Unify(UnifyError::Mismatch {
                            expected: format!("shape `{shape_name}` (field `{fname}: {fty:?}`)"),
                            found: name.clone(),
                        }));
                    };
                    unify(&mut self.ctx, aty, fty).map_err(|err| {
                        TypeError::Unify(UnifyError::Mismatch {
                            expected: format!("shape `{shape_name}` (field `{fname}: {fty:?}`)"),
                            found: format!("{name} ({err})"),
                        })
                    })?;
                }
                Ok(())
            }
            other => Err(TypeError::Unify(UnifyError::Mismatch {
                expected: format!("type satisfying shape `{shape_name}`"),
                found: format!("{other:?}"),
            })),
        }
    }

    fn lookup(&mut self, env: &TypeEnv, name: &str, span: Span) -> Result<Ty, TypeError> {
        let module_q = format!("{}::{name}", self.current_module);
        let scheme = env
            .get(&module_q)
            .or_else(|| self.env.get(&module_q))
            .or_else(|| env.get(name))
            .or_else(|| self.imported.get(name))
            .ok_or_else(|| TypeError::UnknownName {
                name: name.to_string(),
                span,
            })?;
        Ok(instantiate(&mut self.ctx, scheme))
    }

    fn module_fn_shadows_std(&self, name: &str) -> bool {
        let q = format!("{}::{name}", self.current_module);
        self.env.get(&q).is_some()
    }

    fn infer_index(
        &mut self,
        env: &mut TypeEnv,
        base: &Expr,
        index: &Expr,
        span: Span,
    ) -> Result<Ty, TypeError> {
        let bt = self.infer_expr(env, base)?;
        let it = self.infer_expr(env, index)?;
        unify(&mut self.ctx, &it, &Ty::Int).map_err(|e| TypeError::UnifyAt {
            message: e.to_string(),
            span: index.span,
        })?;
        let applied = self.ctx.apply(&bt);
        if let Ty::Array { elem, .. } = &applied {
            return Ok(elem.as_ref().clone());
        }
        let elem = self.ctx.fresh();
        self.unify_checking(base, &bt, &vec_of(elem.clone()))
            .map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span,
            })?;
        Ok(match self.ctx.apply(&bt) {
            Ty::Named { name, args } if name == "vec" && args.len() == 1 => args[0].clone(),
            Ty::Array { elem, .. } => *elem,
            _ => self.ctx.apply(&elem),
        })
    }

    /// `xs[lo..hi]` copies to `vec<T>` (not a borrowed view) so rustc always accepts the emit (#159).
    fn infer_slice(
        &mut self,
        env: &mut TypeEnv,
        base: &Expr,
        lo: Option<&Expr>,
        hi: Option<&Expr>,
        span: Span,
    ) -> Result<Ty, TypeError> {
        let bt = self.infer_expr(env, base)?;
        if let Some(lo) = lo {
            let lt = self.infer_expr(env, lo)?;
            unify(&mut self.ctx, &lt, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span: lo.span,
            })?;
        }
        if let Some(hi) = hi {
            let ht = self.infer_expr(env, hi)?;
            unify(&mut self.ctx, &ht, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span: hi.span,
            })?;
        }
        let applied = self.ctx.apply(&bt);
        if matches!(applied, Ty::Str | Ty::StrSlice) {
            unify(&mut self.ctx, &bt, &Ty::Str).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span,
            })?;
            let out = Ty::Str;
            self.record_expr_ty(span, out.clone());
            return Ok(out);
        }
        let elem = self.ctx.fresh();
        self.unify_checking(base, &bt, &vec_of(elem.clone()))
            .map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span,
            })?;
        let applied = self.ctx.apply(&bt);
        Ok(match &applied {
            Ty::Named { name, args } if name == "vec" && args.len() == 1 => applied,
            _ => vec_of(self.ctx.apply(&elem)),
        })
    }

    fn record_expr_ty(&mut self, span: Span, ty: Ty) {
        if matches!(&ty, Ty::Named { name, .. } if name == "vec") {
            self.fn_vec_tys.push((span, ty.clone()));
        }
        self.expr_tys_by_module
            .entry(self.current_module.clone())
            .or_default()
            .insert(span, ty.clone());
        self.expr_tys.insert(span, ty);
    }

    /// After leftover holes are named `T`/`U`/…, rewrite recorded call types so
    /// `new()` emits `Vec::<T>` (or the mono arg) instead of `CirTy::Var` → String.
    fn name_expr_ty_vars(&mut self, vars: &[u32], names: &[String]) {
        for ty in self.expr_tys.values_mut() {
            *ty = self.ctx.apply(ty);
            for (v, name) in vars.iter().zip(names) {
                *ty = substitute_var(
                    ty,
                    *v,
                    &Ty::Named {
                        name: name.clone(),
                        args: vec![],
                    },
                );
            }
        }
        if let Some(mod_map) = self.expr_tys_by_module.get_mut(&self.current_module) {
            for ty in mod_map.values_mut() {
                *ty = self.ctx.apply(ty);
                for (v, name) in vars.iter().zip(names) {
                    *ty = substitute_var(
                        ty,
                        *v,
                        &Ty::Named {
                            name: name.clone(),
                            args: vec![],
                        },
                    );
                }
            }
        }
    }

    fn reject_uninferred_vec(&mut self, gens: &[String]) -> Result<(), TypeError> {
        let pending = std::mem::take(&mut self.fn_vec_tys);
        if !gens.is_empty() {
            return Ok(());
        }
        for (span, ty) in pending {
            let t = self.ctx.apply(&ty);
            if vec_elem_uninferred(&t) {
                return Err(TypeError::UninferredVec { span });
            }
        }
        Ok(())
    }

    fn record_arith(&mut self, ty: &Ty, op: &str) {
        self.record_bound(ty, op);
    }

    fn record_bound(&mut self, ty: &Ty, bound: &str) {
        match self.ctx.apply(ty) {
            Ty::Named { name, args } if args.is_empty() => {
                self.arith_named
                    .entry(name)
                    .or_default()
                    .insert(bound.into());
            }
            Ty::Var(v) => {
                self.arith_vars.entry(v).or_default().insert(bound.into());
            }
            _ => {}
        }
    }

    fn take_op_bounds(&mut self, pre_ty: &Ty, gens: &[String]) -> BTreeMap<String, Vec<String>> {
        let mut named = std::mem::take(&mut self.arith_named);
        let vars = std::mem::take(&mut self.arith_vars);
        let mut applied_vars: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
        // Body recording may key a var that later unified with the stub ret (#84).
        for (v, ops) in vars {
            match self.ctx.apply(&Ty::Var(v)) {
                Ty::Named { name, args } if args.is_empty() => {
                    named.entry(name).or_default().extend(ops);
                }
                Ty::Var(w) => {
                    applied_vars.entry(w).or_default().extend(ops);
                }
                _ => {}
            }
        }
        let mut free = Vec::new();
        collect_free_vars(pre_ty, &mut free);
        free.sort_unstable();
        free.dedup();
        for (i, v) in free.iter().enumerate() {
            if let Some(ops) = applied_vars.get(v) {
                named
                    .entry(generic_name(i))
                    .or_default()
                    .extend(ops.iter().cloned());
            }
        }
        let mut out = BTreeMap::new();
        for g in gens {
            if let Some(ops) = named.remove(g) {
                let mut list: Vec<String> = ops.into_iter().collect();
                list.sort();
                out.insert(g.clone(), list);
            }
        }
        out
    }

    fn is_bound_subject(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Var(_) => true,
            Ty::Named { name, args } if args.is_empty() => self.generic_params.contains_key(name),
            _ => false,
        }
    }

    fn try_infer_bound_method(
        &mut self,
        env: &mut TypeEnv,
        base_ty: &Ty,
        field: &Ident,
        args: &[Expr],
    ) -> Result<Option<Ty>, TypeError> {
        let mut candidates: Vec<String> = self
            .traits
            .iter()
            .filter(|(name, methods)| {
                methods.contains_key(&field.name)
                    && self
                        .trait_generics
                        .get(*name)
                        .map(|g| g.is_empty())
                        .unwrap_or(true)
            })
            .map(|(name, _)| name.clone())
            .collect();
        candidates.sort();
        match candidates.as_slice() {
            [] => Ok(None),
            [trait_name] => {
                let stub = self
                    .traits
                    .get(trait_name)
                    .and_then(|m| m.get(&field.name))
                    .cloned()
                    .ok_or_else(|| TypeError::UnknownName {
                        name: field.name.clone(),
                        span: field.span,
                    })?;
                self.record_bound(base_ty, trait_name);
                let param_tys: Vec<Ty> = stub
                    .params
                    .iter()
                    .skip(1)
                    .map(|(_, t)| t.clone().unwrap_or_else(|| base_ty.clone()))
                    .collect();
                if args.len() != param_tys.len() {
                    return Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: format!("{} arguments", param_tys.len()),
                        found: format!("{} arguments", args.len()),
                    }));
                }
                for (arg, pty) in args.iter().zip(param_tys.iter()) {
                    let aty = self.infer_expr(env, arg)?;
                    unify(&mut self.ctx, &aty, pty)?;
                }
                Ok(Some(stub.ret.unwrap_or_else(|| base_ty.clone())))
            }
            many => Err(TypeError::Unify(UnifyError::Mismatch {
                expected: format!("unique trait providing `{}`", field.name),
                found: many.join(", "),
            })),
        }
    }

    fn free_fn_sig(&self, name: &str) -> Option<&InferredSig> {
        let q = format!("{}::{name}", self.current_module);
        if let Some(s) = self.signatures.get(&q).filter(|s| s.impl_ty.is_none()) {
            return Some(s);
        }
        self.signatures
            .values()
            .find(|s| s.name == name && s.impl_ty.is_none())
    }

    fn propagate_callee_bounds(&mut self, fname: &str, applied: &[Ty]) {
        let Some(sig) = self.free_fn_sig(fname) else {
            return;
        };
        if sig.op_bounds.is_empty() {
            return;
        }
        let bounds = sig.op_bounds.clone();
        let gens = sig.generics.clone();
        let params = sig.params.clone();
        let mut subst = BTreeMap::new();
        for ((_, scheme_ty), inst_ty) in params.iter().zip(applied.iter()) {
            collect_generic_subst(scheme_ty, inst_ty, &gens, &mut subst);
        }
        for (g, bs) in &bounds {
            if let Some(ty) = subst.get(g) {
                for b in bs {
                    self.record_bound(ty, b);
                }
            }
        }
    }

    fn check_instantiation_bounds(
        &self,
        insts: &BTreeMap<String, Vec<CallInst>>,
    ) -> Result<(), TypeError> {
        for (fname, uses) in insts {
            let Some(sig) = self
                .signatures
                .get(fname)
                .or_else(|| self.free_fn_sig(fname))
            else {
                continue;
            };
            if sig.op_bounds.is_empty() || sig.generics.is_empty() {
                continue;
            }
            for use_site in uses {
                let mut subst = BTreeMap::new();
                for ((_, scheme_ty), inst_ty) in sig.params.iter().zip(use_site.args.iter()) {
                    collect_generic_subst(scheme_ty, inst_ty, &sig.generics, &mut subst);
                }
                for g in &sig.generics {
                    let Some(bounds) = sig.op_bounds.get(g) else {
                        continue;
                    };
                    let Some(ty) = subst.get(g) else {
                        continue;
                    };
                    if !self.ty_is_checkable(ty) {
                        continue;
                    }
                    for bound in bounds {
                        if !self.ty_implements(ty, bound) {
                            return Err(TypeError::UnsatisfiedBound {
                                func: fname.clone(),
                                ty: format_ty(ty),
                                bound: bound.clone(),
                                span: use_site.span,
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn ty_is_checkable(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Int
            | Ty::UInt
            | Ty::Float
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::StrSlice
            | Ty::Unit
            | Ty::Never => true,
            Ty::Named { name, args } => {
                (self.structs.contains_key(name) || self.enums.contains_key(name))
                    && !self.shapes.contains(name)
                    && args.iter().all(|a| self.ty_is_checkable(a))
            }
            Ty::Option(inner) | Ty::Slice(inner) | Ty::Ref { inner, .. } => {
                self.ty_is_checkable(inner)
            }
            Ty::Tuple(ts) => ts.iter().all(|t| self.ty_is_checkable(t)),
            _ => false,
        }
    }

    fn ty_implements(&self, ty: &Ty, bound: &str) -> bool {
        if is_arith_bound(bound) {
            return matches!(ty, Ty::Int | Ty::UInt | Ty::Float);
        }
        if bound == "PartialEq" {
            return self.ty_has_equality(ty, Span::default(), false).is_ok();
        }
        if bound == "Ord" {
            return self.ty_has_order(ty, Span::default(), false).is_ok();
        }
        match ty {
            Ty::Named { name, args } if args.is_empty() => self
                .trait_impls
                .get(name)
                .is_some_and(|s| s.contains(bound) || (bound == "PartialEq" && s.contains("Eq"))),
            _ => false,
        }
    }

    fn require_equality(&mut self, ty: &Ty, span: Span) -> Result<(), TypeError> {
        let ty = self.ctx.apply(ty);
        self.ty_has_equality(&ty, span, true)?;
        self.record_bound(&ty, "PartialEq");
        Ok(())
    }

    fn require_order(&mut self, ty: &Ty, span: Span) -> Result<(), TypeError> {
        let ty = self.ctx.apply(ty);
        self.ty_has_order(&ty, span, true)?;
        self.record_bound(&ty, "Ord");
        Ok(())
    }

    fn ty_has_equality(&self, ty: &Ty, span: Span, report: bool) -> Result<(), TypeError> {
        let ty = ty.clone();
        match &ty {
            Ty::Int | Ty::UInt | Ty::Bool | Ty::Float | Ty::Char | Ty::Str | Ty::StrSlice => Ok(()),
            Ty::Named { name, args } if name == "vec" && args.len() == 1 => {
                self.ty_has_equality(&args[0], span, report)
            }
            Ty::Named { name, args } if args.is_empty() => {
                if self.trait_impls.get(name).is_some_and(|s| s.contains("Eq")) {
                    Ok(())
                } else if report {
                    Err(TypeError::NoEquality {
                        ty: format_ty(&ty),
                        span,
                    })
                } else {
                    Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: "equality".into(),
                        found: format_ty(&ty),
                    }))
                }
            }
            Ty::Var(_) if report => Ok(()),
            _ if report => Err(TypeError::NoEquality {
                ty: format_ty(&ty),
                span,
            }),
            _ => Err(TypeError::Unify(UnifyError::Mismatch {
                expected: "equality".into(),
                found: format_ty(&ty),
            })),
        }
    }

    fn ty_has_order(&self, ty: &Ty, span: Span, report: bool) -> Result<(), TypeError> {
        let ty = ty.clone();
        match &ty {
            Ty::Int | Ty::UInt | Ty::Bool | Ty::Char | Ty::Str | Ty::StrSlice => Ok(()),
            Ty::Float if report => Err(TypeError::NoOrder {
                ty: format_ty(&ty),
                span,
            }),
            Ty::Float => Err(TypeError::Unify(UnifyError::Mismatch {
                expected: "order".into(),
                found: format_ty(&ty),
            })),
            Ty::Named { name, args } if name == "vec" && args.len() == 1 => {
                self.ty_has_order(&args[0], span, report)
            }
            Ty::Named { name, args } if args.is_empty() => {
                if self
                    .trait_impls
                    .get(name)
                    .is_some_and(|s| s.contains("Ord"))
                {
                    Ok(())
                } else if report {
                    Err(TypeError::NoOrder {
                        ty: format_ty(&ty),
                        span,
                    })
                } else {
                    Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: "order".into(),
                        found: format_ty(&ty),
                    }))
                }
            }
            Ty::Var(_) if report => Ok(()),
            _ if report => Err(TypeError::NoOrder {
                ty: format_ty(&ty),
                span,
            }),
            _ => Err(TypeError::Unify(UnifyError::Mismatch {
                expected: "order".into(),
                found: format_ty(&ty),
            })),
        }
    }

    fn infer_in_op(
        &mut self,
        _env: &mut TypeEnv,
        left: &Expr,
        right: &Expr,
        lt: Ty,
        rt: Ty,
    ) -> Result<Ty, TypeError> {
        let r = self.ctx.apply(&rt);
        if matches!(r, Ty::Str | Ty::StrSlice) {
            unify(&mut self.ctx, &lt, &Ty::StrSlice).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span: left.span,
            })?;
            return Ok(Ty::Bool);
        }
        if let Ty::Named { name, args } = &r
            && name == "vec"
            && args.len() == 1
        {
            unify(&mut self.ctx, &lt, &args[0]).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span: left.span,
            })?;
            self.require_equality(&args[0], left.span)?;
            return Ok(Ty::Bool);
        }
        if let Some((key, _)) = coll_parts(&r) {
            self.unify_coll_key(&key, &lt, left.span)?;
            return Ok(Ty::Bool);
        }
        Err(TypeError::InvalidInRhs { span: right.span })
    }

    /// Set element / map key argument (#180): `str` literals and slices key a `set<str>`.
    fn coll_key_arg(&mut self, env: &mut TypeEnv, key: &Ty, arg: &Expr) -> Result<(), TypeError> {
        let a = self.infer_expr(env, arg)?;
        self.unify_coll_key(key, &a, arg.span)
    }

    fn unify_coll_key(&mut self, key: &Ty, arg_ty: &Ty, span: Span) -> Result<(), TypeError> {
        let a = normalize_coll_key(self.ctx.apply(arg_ty));
        let k = self.ctx.apply(key);
        if !(matches!(k, Ty::Str) && matches!(a, Ty::Str)) {
            unify(&mut self.ctx, key, &a).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span,
            })?;
        }
        let k = self.ctx.apply(key);
        self.require_coll_key(&k, span)
    }

    fn coll_value_arg(&mut self, env: &mut TypeEnv, val: &Ty, arg: &Expr) -> Result<(), TypeError> {
        let a = self.infer_expr(env, arg)?;
        let a = normalize_coll_key(self.ctx.apply(&a));
        let v = self.ctx.apply(val);
        if matches!(v, Ty::Str) && matches!(a, Ty::Str) {
            return Ok(());
        }
        unify(&mut self.ctx, val, &a).map_err(|e| TypeError::UnifyAt {
            message: e.to_string(),
            span: arg.span,
        })
    }

    fn require_coll_key(&mut self, key: &Ty, span: Span) -> Result<(), TypeError> {
        if coll_key_ok(&self.ctx.apply(key)) {
            Ok(())
        } else {
            Err(TypeError::InvalidCollectionKey {
                ty: format_ty(&self.ctx.apply(key)),
                span,
            })
        }
    }

    fn expect_str_slice_arg(&mut self, env: &mut TypeEnv, e: &Expr) -> Result<(), TypeError> {
        let t = self.infer_expr(env, e)?;
        unify(&mut self.ctx, &t, &Ty::StrSlice).map_err(|err| TypeError::UnifyAt {
            message: err.to_string(),
            span: e.span,
        })
    }

    fn infer_std_call(
        &mut self,
        env: &mut TypeEnv,
        name: &str,
        args: &[Expr],
        span: Span,
    ) -> Result<Option<Ty>, TypeError> {
        if !infer_std_call_dispatch(name) {
            return Ok(None);
        }
        macro_rules! arity {
            ($n:expr) => {
                if args.len() != $n {
                    return Err(TypeError::Unify(UnifyError::Mismatch {
                        expected: format!("{} arguments", $n),
                        found: format!("{} arguments", args.len()),
                    }));
                }
            };
        }
        match name {
            "chars" => {
                arity!(1);
                self.expect_str_slice_arg(env, &args[0])?;
                Ok(Some(vec_of(Ty::Char)))
            }
            "code" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &Ty::Char).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                Ok(Some(Ty::Int))
            }
            "from_code" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                Ok(Some(Ty::Option(Box::new(Ty::Char))))
            }
            "is_ascii" | "is_alphanumeric" | "is_whitespace" | "is_control" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &Ty::Char).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                Ok(Some(Ty::Bool))
            }
            "regex" => {
                arity!(1);
                self.inject_rust_deps.insert("regex".into());
                let pat = regex_literal_pattern(&args[0])?;
                if let Some(pat) = pat {
                    regex_syntax::Parser::new().parse(&pat).map_err(|e| {
                        TypeError::InvalidRegex {
                            message: e.to_string(),
                            span: args[0].span,
                        }
                    })?;
                    let mod_statics = self
                        .regex_statics_by_module
                        .entry(self.current_module.clone())
                        .or_default();
                    let id = format!("__CRISP_RE_{}", mod_statics.len());
                    mod_statics.push((id.clone(), pat.clone()));
                    self.regex_statics.push((id.clone(), pat));
                    self.regex_call_ids.insert(span, id);
                    Ok(Some(regex_ty()))
                } else {
                    self.expect_str_slice_arg(env, &args[0])?;
                    Ok(Some(regex_ty()))
                }
            }
            "is_match" => {
                arity!(2);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Bool))
            }
            "replace_all" => {
                arity!(3);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                self.expect_str_slice_arg(env, &args[2])?;
                Ok(Some(Ty::Str))
            }
            "find_line" | "match_line" => {
                arity!(2);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Int))
            }
            "regex_find" => {
                arity!(2);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Option(Box::new(Ty::Named {
                    name: "Match".into(),
                    args: vec![],
                }))))
            }
            "captures" => {
                arity!(2);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(vec_of(Ty::Str)))
            }
            "capture_name" => {
                arity!(3);
                self.inject_rust_deps.insert("regex".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &regex_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                self.expect_str_slice_arg(env, &args[2])?;
                Ok(Some(Ty::Option(Box::new(Ty::Str))))
            }
            "starts_with_bytes" | "find_bytes" => {
                arity!(2);
                self.bytes_used = true;
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &bytes_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                let n = self.infer_expr(env, &args[1])?;
                let n_ap = self.ctx.apply(&n);
                if !matches!(n_ap, Ty::Str | Ty::StrSlice) {
                    unify(&mut self.ctx, &n, &bytes_ty()).map_err(|e| TypeError::UnifyAt {
                        message: e.to_string(),
                        span: args[1].span,
                    })?;
                }
                if name == "find_bytes" {
                    Ok(Some(Ty::Option(Box::new(Ty::Int))))
                } else {
                    Ok(Some(Ty::Bool))
                }
            }
            "char_len" | "byte_len" => {
                arity!(1);
                self.expect_str_slice_arg(env, &args[0])?;
                Ok(Some(Ty::Int))
            }
            "parse_json" => {
                arity!(1);
                self.inject_rust_deps.insert("serde_json".into());
                self.expect_str_slice_arg(env, &args[0])?;
                Ok(Some(Ty::Option(Box::new(json_ty()))))
            }
            "set_new" => {
                arity!(0);
                Ok(Some(set_of_ty(self.ctx.fresh())))
            }
            "map_new" => {
                arity!(0);
                let k = self.ctx.fresh();
                let v = self.ctx.fresh();
                Ok(Some(map_of_ty(k, v)))
            }
            "set_of" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                let k = self.ctx.fresh();
                unify(&mut self.ctx, &t, &vec_of(k.clone())).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                let k = normalize_coll_key(self.ctx.apply(&k));
                self.require_coll_key(&k, args[0].span)?;
                {
                    let ap = self.ctx.apply(&t);
                    self.record_expr_ty(args[0].span, ap);
                }
                Ok(Some(set_of_ty(k)))
            }
            "insert" | "remove" | "get_or" | "to_vec" | "union" | "intersect" | "difference"
            | "keys" | "values" => {
                if args.is_empty() {
                    arity!(1);
                }
                let t = self.infer_expr(env, &args[0])?;
                let applied = self.ctx.apply(&t);
                let Some((key, val)) = coll_parts(&applied) else {
                    if matches!(name, "keys" | "values") {
                        // JSON `keys` / `values` keep their prelude signature.
                        return Ok(None);
                    }
                    return Err(TypeError::CollectionArg {
                        message: format!(
                            "`{name}` expects a `set<T>` or `map<K, V>` (found `{}`)",
                            format_ty(&applied)
                        ),
                        span: args[0].span,
                    });
                };
                let is_map = val.is_some();
                let ret = match (name, val) {
                    ("insert", None) => {
                        arity!(2);
                        self.coll_key_arg(env, &key, &args[1])?;
                        Ty::Unit
                    }
                    ("insert", Some(v)) => {
                        arity!(3);
                        self.coll_key_arg(env, &key, &args[1])?;
                        self.coll_value_arg(env, &v, &args[2])?;
                        Ty::Unit
                    }
                    ("remove", _) => {
                        arity!(2);
                        self.coll_key_arg(env, &key, &args[1])?;
                        Ty::Unit
                    }
                    ("get_or", Some(v)) => {
                        arity!(3);
                        self.coll_key_arg(env, &key, &args[1])?;
                        self.coll_value_arg(env, &v, &args[2])?;
                        self.ctx.apply(&v)
                    }
                    ("keys", Some(_)) | ("to_vec", None) => {
                        arity!(1);
                        vec_of(self.ctx.apply(&key))
                    }
                    ("values", Some(v)) => {
                        arity!(1);
                        vec_of(self.ctx.apply(&v))
                    }
                    ("union" | "intersect" | "difference", None) => {
                        arity!(2);
                        let o = self.infer_expr(env, &args[1])?;
                        unify(&mut self.ctx, &o, &t).map_err(|e| TypeError::UnifyAt {
                            message: e.to_string(),
                            span: args[1].span,
                        })?;
                        {
                            let ap = self.ctx.apply(&o);
                            self.record_expr_ty(args[1].span, ap);
                        }
                        self.ctx.apply(&t)
                    }
                    _ => {
                        let want = if is_map { "set<T>" } else { "map<K, V>" };
                        return Err(TypeError::CollectionArg {
                            message: format!(
                                "`{name}` expects a `{want}` (found `{}`)",
                                format_ty(&applied)
                            ),
                            span: args[0].span,
                        });
                    }
                };
                {
                    let ap = self.ctx.apply(&t);
                    self.record_expr_ty(args[0].span, ap);
                }
                Ok(Some(ret))
            }
            "get" => {
                if args.len() != 2 {
                    return Ok(None);
                }
                let t = self.infer_expr(env, &args[0])?;
                let applied = self.ctx.apply(&t);
                if let Some((key, Some(val))) = coll_parts(&applied) {
                    self.coll_key_arg(env, &key, &args[1])?;
                    {
                        let ap = self.ctx.apply(&t);
                        self.record_expr_ty(args[0].span, ap);
                    }
                    return Ok(Some(Ty::Option(Box::new(val))));
                }
                self.inject_rust_deps.insert("serde_json".into());
                unify(&mut self.ctx, &t, &json_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Option(Box::new(json_ty()))))
            }
            "push" => {
                arity!(2);
                let t = self.infer_expr(env, &args[0])?;
                let applied = self.ctx.apply(&t);
                self.record_expr_ty(args[0].span, applied.clone());
                if is_json_ty(&applied) {
                    self.inject_rust_deps.insert("serde_json".into());
                    unify(&mut self.ctx, &t, &json_ty()).map_err(|e| TypeError::UnifyAt {
                        message: e.to_string(),
                        span: args[0].span,
                    })?;
                    self.check_json_value(env, &args[1])?;
                    return Ok(Some(json_ty()));
                }
                if let Ty::Named { name, args: va } = &applied
                    && (name == "vec" || name == "Vec")
                    && va.len() == 1
                {
                    let elem = &va[0];
                    let item = self.infer_expr(env, &args[1])?;
                    let item_ap = self.ctx.apply(&item);
                    if is_json_ty(&item_ap) {
                        unify(&mut self.ctx, elem, &json_ty()).map_err(|e| TypeError::UnifyAt {
                            message: e.to_string(),
                            span: args[1].span,
                        })?;
                        self.inject_rust_deps.insert("serde_json".into());
                    } else {
                        unify(&mut self.ctx, &item, elem).map_err(|e| TypeError::UnifyAt {
                            message: e.to_string(),
                            span: args[1].span,
                        })?;
                    }
                    let updated = self.ctx.apply(&t);
                    self.record_expr_ty(args[0].span, updated);
                    return Ok(Some(Ty::Unit));
                }
                Ok(None)
            }
            "set" => {
                arity!(3);
                self.inject_rust_deps.insert("serde_json".into());
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &json_ty()).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                self.expect_str_slice_arg(env, &args[1])?;
                self.check_json_value(env, &args[2])?;
                Ok(Some(json_ty()))
            }
            "len" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                let applied = self.ctx.apply(&t);
                self.record_expr_ty(args[0].span, applied.clone());
                if is_json_ty(&applied) {
                    self.inject_rust_deps.insert("serde_json".into());
                    return Ok(Some(Ty::Int));
                }
                if let Ty::Named { name, args: va } = &applied
                    && (name == "vec" || name == "Vec")
                    && !va.is_empty()
                {
                    return Ok(Some(Ty::Int));
                }
                if let Ty::Array { .. } = applied {
                    return Ok(Some(Ty::Int));
                }
                if coll_parts(&applied).is_some() {
                    return Ok(Some(Ty::Int));
                }
                Ok(None)
            }
            "exit" => {
                arity!(1);
                let t = self.infer_expr(env, &args[0])?;
                unify(&mut self.ctx, &t, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[0].span,
                })?;
                Ok(Some(Ty::Never))
            }
            "some" => {
                arity!(1);
                let v = self.infer_expr(env, &args[0])?;
                let ret = Ty::Option(Box::new(self.ctx.apply(&v)));
                Ok(Some(ret))
            }
            "none" => {
                arity!(0);
                let ret = Ty::Option(Box::new(self.ctx.fresh()));
                Ok(Some(ret))
            }
            "contains" => {
                arity!(2);
                let bt = self.infer_expr(env, &args[0])?;
                let b = self.ctx.apply(&bt);
                if matches!(b, Ty::Str | Ty::StrSlice) {
                    self.expect_str_slice_arg(env, &args[0])?;
                    self.expect_str_slice_arg(env, &args[1])?;
                    Ok(Some(Ty::Bool))
                } else if let Ty::Named { name, args: va } = &b
                    && name == "vec"
                    && va.len() == 1
                {
                    let needle = self.infer_expr(env, &args[1])?;
                    unify(&mut self.ctx, &needle, &va[0])?;
                    self.require_equality(&va[0], span)?;
                    Ok(Some(Ty::Bool))
                } else if let Some((key, _)) = coll_parts(&b) {
                    self.coll_key_arg(env, &key, &args[1])?;
                    {
                        let ap = self.ctx.apply(&bt);
                        self.record_expr_ty(args[0].span, ap);
                    }
                    Ok(Some(Ty::Bool))
                } else {
                    Err(TypeError::UnifyAt {
                        message: "expected `str`, `vec<T>`, `set<T>` or `map<K, V>`".into(),
                        span: args[0].span,
                    })
                }
            }
            "starts_with" | "ends_with" => {
                arity!(2);
                self.expect_str_slice_arg(env, &args[0])?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Bool))
            }
            "find" => {
                arity!(2);
                self.expect_str_slice_arg(env, &args[0])?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Option(Box::new(Ty::Int))))
            }
            "replace" | "trim" | "to_lower" | "to_upper" => {
                if matches!(name, "replace") {
                    arity!(3);
                    self.expect_str_slice_arg(env, &args[0])?;
                    self.expect_str_slice_arg(env, &args[1])?;
                    self.expect_str_slice_arg(env, &args[2])?;
                } else {
                    arity!(1);
                    self.expect_str_slice_arg(env, &args[0])?;
                }
                Ok(Some(Ty::Str))
            }
            "split" => {
                arity!(2);
                self.expect_str_slice_arg(env, &args[0])?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(vec_of(Ty::Str)))
            }
            "split_whitespace" | "lines" => {
                arity!(1);
                self.expect_str_slice_arg(env, &args[0])?;
                Ok(Some(vec_of(Ty::Str)))
            }
            "eq_ignore_case" => {
                arity!(2);
                self.expect_str_slice_arg(env, &args[0])?;
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Bool))
            }
            "join" => {
                arity!(2);
                let bt = self.infer_expr(env, &args[0])?;
                if let Ty::Named { name, args: va } = self.ctx.apply(&bt)
                    && name == "vec"
                    && va.len() == 1
                {
                    unify(&mut self.ctx, &va[0], &Ty::Str).map_err(|e| TypeError::UnifyAt {
                        message: e.to_string(),
                        span: args[0].span,
                    })?;
                } else {
                    return Err(TypeError::UnifyAt {
                        message: "expected `vec<str>`".into(),
                        span: args[0].span,
                    });
                }
                self.expect_str_slice_arg(env, &args[1])?;
                Ok(Some(Ty::Str))
            }
            "sort" | "dedup" => {
                arity!(1);
                let callee = name;
                let bt = self.infer_expr(env, &args[0])?;
                if let Ty::Named { name: vn, args: va } = self.ctx.apply(&bt)
                    && vn == "vec"
                    && va.len() == 1
                {
                    if callee == "sort" {
                        self.require_order(&va[0], span)?;
                    } else {
                        self.require_equality(&va[0], span)?;
                    }
                }
                Ok(Some(Ty::Unit))
            }
            "windows" => {
                arity!(2);
                let bt = self.infer_expr(env, &args[0])?;
                let n = self.infer_expr(env, &args[1])?;
                unify(&mut self.ctx, &n, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[1].span,
                })?;
                if let Ty::Named { name, args: va } = self.ctx.apply(&bt)
                    && name == "vec"
                    && va.len() == 1
                {
                    let elem = va[0].clone();
                    Ok(Some(vec_of(vec_of(elem))))
                } else {
                    Ok(Some(vec_of(vec_of(self.ctx.fresh()))))
                }
            }
            "hex" => {
                arity!(2);
                let vt = self.infer_expr(env, &args[0])?;
                let v = self.ctx.apply(&vt);
                if integer_family(&v).is_none() {
                    return Err(TypeError::UnifyAt {
                        message: "expected integer type".into(),
                        span: args[0].span,
                    });
                }
                let wt = self.infer_expr(env, &args[1])?;
                unify(&mut self.ctx, &wt, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                    message: e.to_string(),
                    span: args[1].span,
                })?;
                Ok(Some(Ty::Str))
            }
            _ => Ok(None),
        }
    }

    fn infer_int_binary(
        &mut self,
        lt: &Ty,
        rt: &Ty,
        left: &Expr,
        right: &Expr,
        _wrapping: bool,
    ) -> Result<Ty, TypeError> {
        unify(&mut self.ctx, lt, rt).map_err(|e| TypeError::UnifyAt {
            message: e.to_string(),
            span: left.span,
        })?;
        let t = self.ctx.apply(lt);
        let r = self.ctx.apply(rt);
        if let (Some(lf), Some(rf)) = (integer_family(&t), integer_family(&r))
            && lf == rf
        {
            return Ok(match lf {
                IntegerFamily::Int => Ty::Int,
                IntegerFamily::UInt => Ty::UInt,
                IntegerFamily::Fixed(name) => Ty::Named { name, args: vec![] },
            });
        }
        if matches!(t, Ty::Int | Ty::UInt) && matches!(r, Ty::Int | Ty::UInt) {
            unify(&mut self.ctx, &t, &Ty::Int)?;
            return Ok(Ty::Int);
        }
        Err(TypeError::BitwiseMismatch {
            left: format_ty(&t),
            right: format_ty(&r),
            span: right.span,
        })
    }

    fn infer_shift(
        &mut self,
        env: &mut TypeEnv,
        left: &Expr,
        right: &Expr,
        lt: &Ty,
        rt: &Ty,
    ) -> Result<Ty, TypeError> {
        unify(&mut self.ctx, rt, &Ty::Int).map_err(|e| TypeError::UnifyAt {
            message: e.to_string(),
            span: right.span,
        })?;
        let l = self.ctx.apply(lt);
        let int_ty = if let Some(f) = integer_family(&l) {
            match f {
                IntegerFamily::Int => Ty::Int,
                IntegerFamily::UInt => Ty::UInt,
                IntegerFamily::Fixed(name) => Ty::Named { name, args: vec![] },
            }
        } else {
            unify(&mut self.ctx, lt, &Ty::Int).map_err(|e| TypeError::UnifyAt {
                message: e.to_string(),
                span: left.span,
            })?;
            Ty::Int
        };
        if let Ty::Named { name, .. } = &int_ty
            && let Some(width) = fixed_int_bits(name)
        {
            if let Some(amount) = shift_amount(right)
                && amount >= width as u64
            {
                return Err(TypeError::BitShiftOutOfRange {
                    ty: name.clone(),
                    amount,
                    width,
                    span: right.span,
                });
            }
        } else if let Some(amount) = shift_amount(right)
            && amount >= 64
        {
            return Err(TypeError::BitShiftOutOfRange {
                ty: "int".into(),
                amount,
                width: 64,
                span: right.span,
            });
        }
        let _ = env;
        Ok(int_ty)
    }

    fn bind_rigid_generics(&mut self, gens: &[String]) -> BTreeMap<String, Ty> {
        let saved = self.generic_params.clone();
        for g in gens {
            self.generic_params.insert(
                g.clone(),
                Ty::Named {
                    name: g.clone(),
                    args: vec![],
                },
            );
        }
        saved
    }

    fn instantiate_schema(&self, name: &str, args: &[Ty]) -> Option<BTreeMap<String, Ty>> {
        let fields = self.structs.get(name)?.clone();
        let Some(gens) = self.type_params.get(name) else {
            return Some(fields);
        };
        if args.len() != gens.len() {
            return Some(fields);
        }
        let subst: BTreeMap<String, Ty> = gens.iter().cloned().zip(args.iter().cloned()).collect();
        Some(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), subst_named_params(v, &subst)))
                .collect(),
        )
    }

    fn impl_trait_key(module: &str, trait_name: &str, ty_name: &str) -> String {
        format!("{module}::{trait_name} for {ty_name}")
    }

    fn impl_trait_subst(
        &mut self,
        module: &str,
        ib: &ImplBlock,
        ty_name: &str,
    ) -> Result<BTreeMap<String, Ty>, TypeError> {
        let Some(tn) = &ib.trait_name else {
            return Ok(BTreeMap::new());
        };
        let gens = self
            .trait_generics
            .get(&tn.name)
            .cloned()
            .unwrap_or_default();
        if gens.is_empty() {
            return Ok(BTreeMap::new());
        }
        if ib.trait_args.is_empty() {
            let mut subst = BTreeMap::new();
            let mut fresh = Vec::new();
            for g in &gens {
                let v = self.ctx.fresh();
                subst.insert(g.clone(), v.clone());
                fresh.push(v);
            }
            self.impl_trait_fresh
                .insert(Self::impl_trait_key(module, &tn.name, ty_name), fresh);
            return Ok(subst);
        }
        self.trait_arg_subst(&tn.name, &ib.trait_args)
    }

    fn finalize_impl_trait_args(
        &mut self,
        module: &str,
        ib: &ImplBlock,
        ty_name: &str,
    ) -> Result<(), TypeError> {
        let Some(tn) = &ib.trait_name else {
            return Ok(());
        };
        let key = Self::impl_trait_key(module, &tn.name, ty_name);
        let Some(fresh) = self.impl_trait_fresh.remove(&key) else {
            return Ok(());
        };
        let mut args = Vec::new();
        for t in fresh {
            let applied = self.ctx.apply(&t);
            if matches!(applied, Ty::Var(_)) {
                return Err(TypeError::UnknownType {
                    name: format!(
                        "cannot infer `{}` type arguments for `{ty_name}`; write `impl {}<...> for {ty_name}`",
                        tn.name, tn.name
                    ),
                    span: ib.span,
                });
            }
            args.push(applied);
        }
        self.impl_trait_args.insert(key, args);
        Ok(())
    }

    fn trait_arg_subst(
        &mut self,
        trait_name: &str,
        args: &[Type],
    ) -> Result<BTreeMap<String, Ty>, TypeError> {
        let Some(gens) = self.trait_generics.get(trait_name).cloned() else {
            return Ok(BTreeMap::new());
        };
        if gens.is_empty() || args.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut subst = BTreeMap::new();
        for (g, ast_ty) in gens.iter().zip(args.iter()) {
            subst.insert(g.clone(), self.ast_type(ast_ty)?);
        }
        Ok(subst)
    }

    fn ast_type(&mut self, ty: &Type) -> Result<Ty, TypeError> {
        match &ty.kind {
            TypeKind::Named(id) => {
                if let Some(bound) = self.generic_params.get(&id.name) {
                    return Ok(bound.clone());
                }
                match id.name.as_str() {
                    "Never" => Ok(Ty::Never),
                    "()" => Ok(Ty::Unit),
                    "int" => Ok(Ty::Int),
                    "uint" => Ok(Ty::UInt),
                    "float" => Ok(Ty::Float),
                    "bool" => Ok(Ty::Bool),
                    "char" => Ok(Ty::Char),
                    "str" => Ok(Ty::Str),
                    "json" => Ok(json_ty()),
                    "bytes" => Ok(bytes_ty()),
                    other if self.opaque_types.contains_key(other) => Ok(Ty::Named {
                        name: self.opaque_types[other].clone(),
                        args: vec![],
                    }),
                    other => Ok(Ty::Named {
                        name: other.to_string(),
                        args: vec![],
                    }),
                }
            }
            TypeKind::Never => Ok(Ty::Never),
            TypeKind::Unit => Ok(Ty::Unit),
            TypeKind::Option(inner) => Ok(Ty::Option(Box::new(self.ast_type(inner)?))),
            TypeKind::Ref { mutable, inner } => Ok(Ty::Ref {
                mutable: *mutable,
                inner: Box::new(self.ast_type(inner)?),
            }),
            TypeKind::Tuple(ts) => Ok(Ty::Tuple(
                ts.iter()
                    .map(|t| self.ast_type(t))
                    .collect::<Result<_, _>>()?,
            )),
            TypeKind::Array { elem, len } => Ok(Ty::Array {
                elem: Box::new(self.ast_type(elem)?),
                len: *len,
            }),
            TypeKind::Slice(inner) => Ok(Ty::Slice(Box::new(self.ast_type(inner)?))),
            TypeKind::Dyn(inner) => {
                let name = match &inner.kind {
                    TypeKind::Named(id) => id.name.clone(),
                    TypeKind::Generic { base, .. } => match &base.kind {
                        TypeKind::Named(id) => id.name.clone(),
                        _ => "Trait".into(),
                    },
                    _ => "Trait".into(),
                };
                Err(TypeError::UnsupportedDyn {
                    trait_name: name,
                    span: ty.span,
                })
            }
            TypeKind::Fn { params, ret } => Ok(Ty::Fn {
                params: params
                    .iter()
                    .map(|p| self.ast_type(p))
                    .collect::<Result<_, _>>()?,
                ret: Box::new(self.ast_type(ret)?),
            }),
            TypeKind::Generic { base, args } => {
                let base_ty = self.ast_type(base)?;
                if let Ty::Named { name, .. } = base_ty {
                    Ok(Ty::Named {
                        name,
                        args: args
                            .iter()
                            .map(|a| self.ast_type(a))
                            .collect::<Result<_, _>>()?,
                    })
                } else {
                    Ok(base_ty)
                }
            }
            TypeKind::Constrained { inner, .. } => self.ast_type(inner),
        }
    }
}

fn cast_integer(from: &Ty, to: &Ty) -> Option<Ty> {
    integer_family(from).map(|_| ())?;
    Some(match integer_family(to)? {
        IntegerFamily::Int => Ty::Int,
        IntegerFamily::UInt => Ty::UInt,
        IntegerFamily::Fixed(name) => Ty::Named { name, args: vec![] },
    })
}

fn shift_amount(expr: &Expr) -> Option<u64> {
    match &expr.kind {
        ExprKind::Int(n) if *n >= 0 => Some(*n as u64),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => match &inner.kind {
            ExprKind::Int(n) if *n >= 0 => Some(*n as u64),
            _ => None,
        },
        _ => None,
    }
}

fn is_literal_const(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int(_)
        | ExprKind::UInt(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::RawStr(_) => true,
        ExprKind::Str(parts) => parts.0.iter().all(|p| matches!(p, StringPart::Lit(_))),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            expr: inner,
        } => matches!(inner.kind, ExprKind::Int(_) | ExprKind::Float(_)),
        _ => false,
    }
}

fn arith_trait_name(op: BinaryOp) -> Option<&'static str> {
    match op {
        BinaryOp::Add => Some("Add"),
        BinaryOp::Sub => Some("Sub"),
        BinaryOp::Mul => Some("Mul"),
        BinaryOp::Div => Some("Div"),
        _ => None,
    }
}

fn subst_named_params(ty: &Ty, subst: &BTreeMap<String, Ty>) -> Ty {
    match ty {
        Ty::Named { name, args } if args.is_empty() => {
            subst.get(name).cloned().unwrap_or_else(|| ty.clone())
        }
        Ty::Named { name, args } => Ty::Named {
            name: name.clone(),
            args: args.iter().map(|a| subst_named_params(a, subst)).collect(),
        },
        Ty::Fn { params, ret } => Ty::Fn {
            params: params
                .iter()
                .map(|p| subst_named_params(p, subst))
                .collect(),
            ret: Box::new(subst_named_params(ret, subst)),
        },
        Ty::Option(inner) => Ty::Option(Box::new(subst_named_params(inner, subst))),
        Ty::Slice(inner) => Ty::Slice(Box::new(subst_named_params(inner, subst))),
        Ty::Array { elem, len } => Ty::Array {
            elem: Box::new(subst_named_params(elem, subst)),
            len: *len,
        },
        Ty::Ref { mutable, inner } => Ty::Ref {
            mutable: *mutable,
            inner: Box::new(subst_named_params(inner, subst)),
        },
        Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| subst_named_params(t, subst)).collect()),
        other => other.clone(),
    }
}

fn ty_is_ground(ty: &Ty) -> bool {
    let mut vars = Vec::new();
    collect_free_vars(ty, &mut vars);
    vars.is_empty()
}

fn collect_generic_subst(scheme: &Ty, inst: &Ty, gens: &[String], out: &mut BTreeMap<String, Ty>) {
    match (scheme, inst) {
        (Ty::Named { name, args }, inst) if args.is_empty() && gens.iter().any(|g| g == name) => {
            out.entry(name.clone()).or_insert_with(|| inst.clone());
        }
        (Ty::Named { name: n1, args: a1 }, Ty::Named { name: n2, args: a2 })
            if n1 == n2 && a1.len() == a2.len() =>
        {
            for (s, i) in a1.iter().zip(a2.iter()) {
                collect_generic_subst(s, i, gens, out);
            }
        }
        (
            Ty::Fn {
                params: p1,
                ret: r1,
            },
            Ty::Fn {
                params: p2,
                ret: r2,
            },
        ) if p1.len() == p2.len() => {
            for (s, i) in p1.iter().zip(p2.iter()) {
                collect_generic_subst(s, i, gens, out);
            }
            collect_generic_subst(r1, r2, gens, out);
        }
        (Ty::Option(a), Ty::Option(b)) | (Ty::Slice(a), Ty::Slice(b)) => {
            collect_generic_subst(a, b, gens, out);
        }
        (Ty::Array { elem: a, .. }, Ty::Array { elem: b, .. }) => {
            collect_generic_subst(a, b, gens, out);
        }
        (Ty::Ref { inner: a, .. }, Ty::Ref { inner: b, .. }) => {
            collect_generic_subst(a, b, gens, out);
        }
        (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => {
            for (s, i) in a.iter().zip(b.iter()) {
                collect_generic_subst(s, i, gens, out);
            }
        }
        _ => {}
    }
}

fn generic_name(i: usize) -> String {
    match i {
        0 => "T".into(),
        1 => "U".into(),
        2 => "V".into(),
        3 => "W".into(),
        n => format!("T{n}"),
    }
}

fn name_free_vars(ty: &Ty) -> (Ty, Vec<String>) {
    let mut vars = Vec::new();
    collect_free_vars(ty, &mut vars);
    vars.sort_unstable();
    vars.dedup();
    name_vars(ty, &vars)
}

fn name_vars(ty: &Ty, vars: &[u32]) -> (Ty, Vec<String>) {
    let mut vars = vars.to_vec();
    vars.sort_unstable();
    vars.dedup();
    if vars.is_empty() {
        return (ty.clone(), Vec::new());
    }
    let names: Vec<String> = vars
        .iter()
        .enumerate()
        .map(|(i, _)| generic_name(i))
        .collect();
    let mut named = ty.clone();
    for (v, name) in vars.iter().zip(&names) {
        named = substitute_var(
            &named,
            *v,
            &Ty::Named {
                name: name.clone(),
                args: vec![],
            },
        );
    }
    (named, names)
}

fn generalize_named_params(ty: &Ty, gens: &[String], ctx: &mut InferContext) -> Scheme {
    if gens.is_empty() {
        return scheme(ty.clone());
    }
    let mut subst = BTreeMap::new();
    let mut vars = Vec::new();
    for g in gens {
        let fresh = ctx.fresh();
        if let Ty::Var(v) = &fresh {
            vars.push(*v);
        }
        subst.insert(g.clone(), fresh);
    }
    Scheme {
        vars,
        ty: subst_named_params(ty, &subst),
    }
}

fn vec_of(elem: Ty) -> Ty {
    Ty::Named {
        name: "vec".into(),
        args: vec![elem],
    }
}

fn vec_elem_uninferred(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Named { name, args }
            if name == "vec"
                && (args.is_empty() || matches!(args.first(), Some(Ty::Var(_))))
    )
}

fn float_unop() -> Ty {
    Ty::Fn {
        params: vec![Ty::Float],
        ret: Box::new(Ty::Float),
    }
}

fn infer_std_call_dispatch(name: &str) -> bool {
    matches!(
        name,
        "chars"
            | "code"
            | "from_code"
            | "is_ascii"
            | "is_alphanumeric"
            | "is_whitespace"
            | "is_control"
            | "regex"
            | "is_match"
            | "replace_all"
            | "find_line"
            | "parse_json"
            | "get"
            | "push"
            | "set"
            | "len"
            | "exit"
            | "some"
            | "none"
            | "contains"
            | "starts_with"
            | "ends_with"
            | "find"
            | "replace"
            | "trim"
            | "to_lower"
            | "to_upper"
            | "split"
            | "split_whitespace"
            | "lines"
            | "eq_ignore_case"
            | "join"
            | "sort"
            | "dedup"
            | "windows"
            | "hex"
            | "starts_with_bytes"
            | "find_bytes"
            | "set_new"
            | "set_of"
            | "map_new"
            | "insert"
            | "remove"
            | "get_or"
            | "to_vec"
            | "union"
            | "intersect"
            | "difference"
            | "keys"
            | "values"
    )
}

fn stdlib_fn_types() -> Vec<(&'static str, Ty)> {
    vec![
        (
            "read_to_string",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "env_var",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "env_or",
            Ty::Fn {
                params: vec![Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "cwd",
            Ty::Fn {
                params: vec![],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "path_join",
            Ty::Fn {
                params: vec![Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "path_parent",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "path_is_file",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "path_is_dir",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "fs_write",
            Ty::Fn {
                params: vec![Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Unit),
            },
        ),
        (
            "create_dir_all",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Unit),
            },
        ),
        (
            "sleep_ms",
            Ty::Fn {
                params: vec![Ty::Int],
                ret: Box::new(Ty::Unit),
            },
        ),
        (
            "parse_ip",
            Ty::Fn {
                params: vec![Ty::Str],
                ret: Box::new(Ty::Str),
            },
        ),
        ("exp", float_unop()),
        ("sin", float_unop()),
        ("cos", float_unop()),
        ("tanh", float_unop()),
        ("sqrt", float_unop()),
        (
            "chars",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(vec_of(Ty::Char)),
            },
        ),
        (
            "code",
            Ty::Fn {
                params: vec![Ty::Char],
                ret: Box::new(Ty::Int),
            },
        ),
        (
            "from_code",
            Ty::Fn {
                params: vec![Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Char))),
            },
        ),
        (
            "is_ascii",
            Ty::Fn {
                params: vec![Ty::Char],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_alphanumeric",
            Ty::Fn {
                params: vec![Ty::Char],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_whitespace",
            Ty::Fn {
                params: vec![Ty::Char],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_control",
            Ty::Fn {
                params: vec![Ty::Char],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "regex",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(regex_ty()),
            },
        ),
        (
            "is_match",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "find_line",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice],
                ret: Box::new(Ty::Int),
            },
        ),
        (
            "regex_find",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Named {
                    name: "Match".into(),
                    args: vec![],
                }))),
            },
        ),
        (
            "match_line",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice],
                ret: Box::new(Ty::Int),
            },
        ),
        (
            "captures",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice],
                ret: Box::new(vec_of(Ty::Str)),
            },
        ),
        (
            "capture_name",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "char_len",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Int),
            },
        ),
        (
            "byte_len",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Int),
            },
        ),
        (
            "replace_all",
            Ty::Fn {
                params: vec![regex_ty(), Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "parse_json",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "get",
            Ty::Fn {
                params: vec![json_ty(), Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "to_json",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "to_json_pretty",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "json_escape",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "walk",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(vec_of(Ty::Str)),
            },
        ),
        (
            "walk_excluding",
            Ty::Fn {
                params: vec![Ty::StrSlice, vec_of(Ty::Str)],
                ret: Box::new(vec_of(Ty::Str)),
            },
        ),
        (
            "metadata",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "file_info",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Named {
                    name: "FileInfo".into(),
                    args: vec![],
                }))),
            },
        ),
        (
            "keys",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(vec_of(Ty::Str)),
            },
        ),
        (
            "values",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(vec_of(json_ty())),
            },
        ),
        (
            "get_index",
            Ty::Fn {
                params: vec![json_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "as_str",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "as_int",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "as_bool",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Option(Box::new(Ty::Bool))),
            },
        ),
        (
            "is_object",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_array",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_string",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_number",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_bool",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "is_null",
            Ty::Fn {
                params: vec![json_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "json_object",
            Ty::Fn {
                params: vec![vec_of(Ty::Str), vec_of(json_ty())],
                ret: Box::new(json_ty()),
            },
        ),
        (
            "json_array",
            Ty::Fn {
                params: vec![vec_of(json_ty())],
                ret: Box::new(json_ty()),
            },
        ),
        (
            "basename",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "extension",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "dirname",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "strip_prefix",
            Ty::Fn {
                params: vec![Ty::StrSlice, Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "canonicalize",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "normalize_slashes",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "argv",
            Ty::Fn {
                params: vec![],
                ret: Box::new(vec_of(Ty::Str)),
            },
        ),
        (
            "exit",
            Ty::Fn {
                params: vec![Ty::Int],
                ret: Box::new(Ty::Never),
            },
        ),
        (
            "eprint",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Unit),
            },
        ),
        (
            "pkg_version",
            Ty::Fn {
                params: vec![],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "run",
            Ty::Fn {
                params: vec![Ty::StrSlice, vec_of(Ty::StrSlice)],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "run_capped",
            Ty::Fn {
                params: vec![Ty::StrSlice, vec_of(Ty::StrSlice), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "hex",
            Ty::Fn {
                params: vec![Ty::Int, Ty::Int],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "parse_toml",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "parse_yaml",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(json_ty()))),
            },
        ),
        (
            "read_bytes",
            Ty::Fn {
                params: vec![Ty::StrSlice, Ty::Int],
                ret: Box::new(Ty::Option(Box::new(bytes_ty()))),
            },
        ),
        (
            "bytes_of",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(bytes_ty()),
            },
        ),
        (
            "utf8",
            Ty::Fn {
                params: vec![bytes_ty()],
                ret: Box::new(Ty::Option(Box::new(Ty::Str))),
            },
        ),
        (
            "utf8_lossy",
            Ty::Fn {
                params: vec![bytes_ty()],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "starts_with_bytes",
            Ty::Fn {
                params: vec![bytes_ty(), bytes_ty()],
                ret: Box::new(Ty::Bool),
            },
        ),
        (
            "find_bytes",
            Ty::Fn {
                params: vec![bytes_ty(), bytes_ty()],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u16_le",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u32_le",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u64_le",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u16_be",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u32_be",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "u64_be",
            Ty::Fn {
                params: vec![bytes_ty(), Ty::Int],
                ret: Box::new(Ty::Option(Box::new(Ty::Int))),
            },
        ),
        (
            "base64_encode",
            Ty::Fn {
                params: vec![bytes_ty()],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "base64_decode",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(bytes_ty()))),
            },
        ),
        (
            "hex_encode",
            Ty::Fn {
                params: vec![bytes_ty()],
                ret: Box::new(Ty::Str),
            },
        ),
        (
            "hex_decode",
            Ty::Fn {
                params: vec![Ty::StrSlice],
                ret: Box::new(Ty::Option(Box::new(bytes_ty()))),
            },
        ),
    ]
}

/// `set<T>` (#180).
fn set_of_ty(elem: Ty) -> Ty {
    Ty::Named {
        name: "set".into(),
        args: vec![elem],
    }
}

/// `map<K, V>` (#180).
fn map_of_ty(key: Ty, val: Ty) -> Ty {
    Ty::Named {
        name: "map".into(),
        args: vec![key, val],
    }
}

/// `(key, Some(value))` for `map<K, V>`, `(elem, None)` for `set<T>`.
pub fn coll_parts(ty: &Ty) -> Option<(Ty, Option<Ty>)> {
    match ty {
        Ty::Named { name, args } if name == "set" && args.len() == 1 => {
            Some((args[0].clone(), None))
        }
        Ty::Named { name, args } if name == "map" && args.len() == 2 => {
            Some((args[0].clone(), Some(args[1].clone())))
        }
        _ => None,
    }
}

fn normalize_coll_key(ty: Ty) -> Ty {
    match ty {
        Ty::StrSlice => Ty::Str,
        Ty::Ref { inner, .. } if matches!(*inner, Ty::Str | Ty::StrSlice) => Ty::Str,
        other => other,
    }
}

/// Hashable, ordered scalars only, so `keys` / `to_vec` can sort (#180).
fn coll_key_ok(ty: &Ty) -> bool {
    match ty {
        Ty::Var(_) | Ty::Str | Ty::Int | Ty::UInt | Ty::Bool | Ty::Char => true,
        Ty::Named { name, args } if args.is_empty() => matches!(
            name.as_str(),
            "u8" | "u16" | "u32" | "u64" | "u128" | "i8" | "i16" | "i32" | "i64" | "i128"
        ),
        _ => false,
    }
}

/// `bytes` is `vec<u8>` (#188).
fn bytes_ty() -> Ty {
    vec_of(Ty::Named {
        name: "u8".into(),
        args: vec![],
    })
}

fn regex_ty() -> Ty {
    Ty::Named {
        name: "Regex".into(),
        args: vec![],
    }
}

fn regex_literal_pattern(expr: &Expr) -> Result<Option<String>, TypeError> {
    match &expr.kind {
        ExprKind::Str(parts) if parts.0.iter().all(|p| matches!(p, StringPart::Lit(_))) => {
            let mut s = String::new();
            for p in &parts.0 {
                if let StringPart::Lit(l) = p {
                    s.push_str(l);
                }
            }
            Ok(Some(s))
        }
        ExprKind::RawStr(s) => Ok(Some(s.clone())),
        _ => Ok(None),
    }
}

/// Known Rust crate item stubs for typeck (Result Ok payload types).
fn rust_import_fn_type(crate_name: &str, item: &str) -> Option<(Vec<Ty>, Ty)> {
    let json_value = Ty::Named {
        name: "serde_json::Value".into(),
        args: vec![],
    };
    match (crate_name, item) {
        ("serde_json", "from_str") => Some((vec![Ty::Str], json_value)),
        ("serde_json", "to_string" | "to_string_pretty" | "to_vec") => {
            Some((vec![json_value], Ty::Str))
        }
        ("serde_json", "from_value") => Some((vec![json_value.clone()], json_value)),
        // Type-like imports (e.g. `Value as JsonValue`) — not callable; placeholder unit fn.
        ("serde_json", "Value") => Some((vec![], json_value)),
        ("ureq", "get") => Some((vec![Ty::Str], Ty::Str)),
        _ => None,
    }
}

fn rust_extern_scalar_ok(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Float | Ty::Int | Ty::UInt | Ty::Bool | Ty::Str | Ty::StrSlice | Ty::Unit
    )
}

/// `vec<float>` / `vec<int>` / `vec<str>` / `vec<bool>` cross `extern rust` as
/// `&[f64]` / `&[i64]` / `&[String]` / `&[bool]`; owned returns are `Vec<…>` (#153, #158).
pub fn rust_extern_vec(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Named { name, args }
            if name == "vec"
                && args.len() == 1
                && matches!(args[0], Ty::Float | Ty::Int | Ty::Bool | Ty::Str | Ty::StrSlice)
    )
}

/// Alias kept for callers that still name the 1.9.0 numeric-only helper.
pub fn rust_extern_numeric_vec(ty: &Ty) -> bool {
    rust_extern_vec(ty)
}

fn rust_extern_ty_ok(ty: &Ty) -> bool {
    rust_extern_scalar_ok(ty) || rust_extern_vec(ty) || is_json_ty(ty)
}

fn json_ty() -> Ty {
    Ty::Named {
        name: "serde_json::Value".into(),
        args: vec![],
    }
}

pub fn is_json_ty(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Named { name, args }
            if args.is_empty() && (name == "serde_json::Value" || name == "json")
    )
}

/// Whether a known `rust = true` import returns Rust `Result` and should lower via Crisp `?`
/// / ambient errors (spec §14.2) instead of panic `.expect`.
pub fn rust_import_returns_result(crate_name: &str, item: &str) -> bool {
    matches!(
        (crate_name, item),
        (
            "serde_json",
            "from_str" | "to_string" | "to_string_pretty" | "to_vec" | "from_value"
        ) | ("ureq", "get")
    )
}
