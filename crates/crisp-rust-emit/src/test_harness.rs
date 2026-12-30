//! Emit and run `test` / `test_compile_fail` items (spec §19).

use crate::cargo::{CargoError, cargo_test};
use crate::emit::emit_crate;
use crate::pipeline::{PipelineError, analyze_and_build_cir};
use crate::project::{with_emit_dir_lock, write_cargo_project_unlocked};
use crate::seal::verify_sealed_api;
use anyhow::{Context, Result};
use crisp_ast::Span;
use crisp_ast::expr::{Block, Expr, ExprKind, Stmt};
use crisp_ast::item::{Item, TestDef};
use crisp_ast::pat::PatKind;
use crisp_cir::{CirConstStorage, CirCrate, CirFunction, CirItem, CirTy};
use crisp_manifest::{read_manifest, resolve_dependencies};
use crisp_ownership::OwnershipMode;
use crisp_resolve::module::load_module_graph;
use crisp_resolve::stdlib::std_functions;
use crisp_typeck::{Ty, TypeChecker};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TestHarnessError {
    #[error("{0}")]
    Pipeline(#[from] PipelineError),
    #[error("{0}")]
    Cargo(#[from] CargoError),
    #[error("[E0081] runtime test `{name}` failed: {output}")]
    RuntimeFailed { name: String, output: String },
    #[error("[E0082] compile-fail test `{name}` passed but should have failed analysis")]
    CompileFailPassed { name: String },
    #[error("[E0083] compile-fail test `{name}` failed for wrong reason: {reason}")]
    CompileFailWrongReason { name: String, reason: String },
    #[error("{0}")]
    Other(#[from] anyhow::Error),
}

#[derive(Debug, Clone)]
pub struct CollectedTest {
    pub module: String,
    pub name: String,
    pub compile_fail: bool,
    pub body: Block,
}

pub struct TestRunReport {
    pub runtime_passed: usize,
    pub compile_fail_passed: usize,
    pub emitted_tests: String,
}

pub fn collect_tests(crate_root: &Path) -> Result<Vec<CollectedTest>> {
    let graph = load_module_graph(crate_root)?;
    let mut tests = Vec::new();
    for (module_path, node) in &graph.modules {
        for item in &node.ast.items {
            match item {
                Item::Test(t) => tests.push(collected_from(module_path, t, false)),
                Item::TestCompileFail(t) => tests.push(collected_from(module_path, t, true)),
                _ => {}
            }
        }
    }
    Ok(tests)
}

fn collected_from(module: &str, t: &TestDef, compile_fail: bool) -> CollectedTest {
    CollectedTest {
        module: module.to_string(),
        name: t.name.clone(),
        compile_fail,
        body: t.body.clone(),
    }
}

pub fn emit_test_module(tests: &[CollectedTest]) -> String {
    emit_test_module_with_cir(Path::new("."), tests, None)
}

/// Same as [`emit_test_module`], but argument `&` follows CIR ownership modes
/// (`emit_call_arg`) instead of the old AST heuristic (#114).
pub fn emit_test_module_with_cir(
    crate_root: &Path,
    tests: &[CollectedTest],
    cir: Option<&CirCrate>,
) -> String {
    emit_tests_by_module(crate_root, tests, cir)
        .into_values()
        .collect::<Vec<_>>()
        .join("")
}

fn emit_tests_by_module(
    crate_root: &Path,
    tests: &[CollectedTest],
    cir: Option<&CirCrate>,
) -> BTreeMap<String, String> {
    let typed = TypeChecker::check_crate(crate_root).ok();
    let graph = load_module_graph(crate_root).ok();
    let mut grouped: BTreeMap<String, Vec<&CollectedTest>> = BTreeMap::new();
    for t in tests.iter().filter(|t| !t.compile_fail) {
        grouped.entry(t.module.clone()).or_default().push(t);
    }
    let mut out = BTreeMap::new();
    for (module, runtime) in grouped {
        if runtime.is_empty() {
            continue;
        }
        let mut src = String::from(
            "\n#[cfg(test)]\nmod crisp_tests {\n    use super::*;\n    #[allow(unused_imports)]\n    use crate::Show;\n    #[allow(unused_imports)]\n    use crate::Eq;\n    #[allow(unused_imports)]\n    use crate::Ord;\n",
        );
        // Re-import Crisp `use` items visible in this module so submodule tests can call
        // cross-module helpers directly (#224).
        if let Some(ref g) = graph
            && let Some(node) = g.modules.get(&module)
        {
            for item in &node.ast.items {
                let Item::Use(u) = item else {
                    continue;
                };
                if u.path
                    .first()
                    .is_some_and(|p| matches!(p.name.as_str(), "std" | "rust"))
                {
                    continue;
                }
                let mod_key = u
                    .path
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(".");
                if !g.modules.contains_key(&mod_key) {
                    continue;
                }
                let rust_mod = if mod_key == "main" {
                    "crate".to_string()
                } else {
                    format!("crate::{}", mod_key.replace('.', "::"))
                };
                if let Some(imports) = &u.imports {
                    for imp in imports {
                        let _ = writeln!(src, "    #[allow(unused_imports)]");
                        if let Some(alias) = &imp.alias {
                            let _ = writeln!(
                                src,
                                "    use {rust_mod}::{} as {};",
                                imp.name.name, alias.name
                            );
                        } else {
                            let _ = writeln!(src, "    use {rust_mod}::{};", imp.name.name);
                        }
                    }
                } else {
                    let _ = writeln!(src, "    #[allow(unused_imports)]");
                    let _ = writeln!(src, "    use {rust_mod}::*;");
                }
            }
        }
        src.push('\n');
        let mut used = HashSet::new();
        for t in runtime {
            let fn_name = unique_test_fn_name(&mut used, &t.module, &t.name);
            let ctx = HarnessCtx {
                cir,
                module: &t.module,
                typed: typed.as_ref(),
            };
            let _ = writeln!(src, "    #[test]");
            let _ = writeln!(src, "    fn {fn_name}() {{");
            emit_block(&mut src, &t.body, 2, &ctx);
            let _ = writeln!(src, "    }}\n");
        }
        src.push_str("}\n");
        out.insert(module, src);
    }
    out
}

struct HarnessCtx<'a> {
    cir: Option<&'a CirCrate>,
    module: &'a str,
    typed: Option<&'a crisp_typeck::TypedCrate>,
}

impl HarnessCtx<'_> {
    fn expr_ty(&self, span: Span) -> Option<&Ty> {
        self.typed.and_then(|t| t.expr_ty_in(self.module, span))
    }

    fn fn_is_fallible(&self, name: &str) -> bool {
        let Some(cir) = self.cir else {
            return false;
        };
        cir_fn_fallible(cir, self.module, name)
    }
    fn ident_param_mode(&self, callee: &str, index: usize) -> OwnershipMode {
        if self.rust_crate_for(callee).is_some() {
            return OwnershipMode::Owned;
        }
        match self.cir {
            None => OwnershipMode::Owned,
            Some(cir) => cir_fn_param_mode(cir, self.module, callee, index, false)
                .unwrap_or(OwnershipMode::Borrow),
        }
    }

    /// Read of a module constant from a `#[test]` body (#185).
    fn const_read(&self, name: &str) -> Option<String> {
        let cir = self.cir?;
        let module = cir.modules.iter().find(|m| m.path == self.module)?;
        module.items.iter().find_map(|item| match item {
            CirItem::Const {
                name: n,
                ty,
                storage,
                ..
            } if n == name => Some(match (ty, storage) {
                (CirTy::Str, _) => format!("{name}.to_string()"),
                (
                    CirTy::Int | CirTy::UInt | CirTy::Float | CirTy::Bool | CirTy::Char,
                    CirConstStorage::LazyLock,
                ) => format!("(*{name})"),
                _ => name.to_string(),
            }),
            _ => None,
        })
    }

    fn rust_crate_for(&self, local: &str) -> Option<&str> {
        self.cir
            .and_then(|c| c.rust_import_crates.get(local))
            .map(String::as_str)
    }

    fn rust_extern_ref_param(&self, crate_name: &str, item: &str, i: usize) -> bool {
        self.cir
            .and_then(|c| {
                c.rust_extern_ref_params
                    .get(&(crate_name.to_string(), item.to_string()))
            })
            .and_then(|v| v.get(i).copied())
            .unwrap_or(false)
    }

    fn rust_extern_vec_param(&self, crate_name: &str, item: &str, i: usize) -> bool {
        self.cir
            .and_then(|c| {
                c.rust_extern_vec_params
                    .get(&(crate_name.to_string(), item.to_string()))
            })
            .and_then(|v| v.get(i).copied())
            .unwrap_or(false)
    }

    fn method_param_mode(&self, method: &str, index: usize, instance: bool) -> OwnershipMode {
        match self.cir {
            None => OwnershipMode::Owned,
            Some(cir) => cir_fn_param_mode(cir, self.module, method, index, instance)
                .unwrap_or(OwnershipMode::Borrow),
        }
    }
}

fn cir_fn_param_mode(
    cir: &CirCrate,
    prefer_module: &str,
    name: &str,
    index: usize,
    skip_self: bool,
) -> Option<OwnershipMode> {
    let mut fallback: Option<&CirFunction> = None;
    for m in &cir.modules {
        for item in &m.items {
            let candidates: Vec<&CirFunction> = match item {
                CirItem::Function(f) if f.name == name => vec![f],
                CirItem::Impl(imp) => imp.functions.iter().filter(|f| f.name == name).collect(),
                CirItem::Extern(ext) => {
                    if let Some(ef) = ext.functions.iter().find(|f| f.name == name) {
                        let offset = if skip_self { 1 } else { 0 };
                        return ef.params.get(index + offset).map(|p| p.mode);
                    }
                    Vec::new()
                }
                _ => Vec::new(),
            };
            for f in candidates {
                if m.path == prefer_module {
                    return param_mode_at(f, index, skip_self);
                }
                fallback = Some(f);
            }
        }
    }
    fallback.and_then(|f| param_mode_at(f, index, skip_self))
}

fn cir_fn_fallible(cir: &CirCrate, prefer_module: &str, name: &str) -> bool {
    let mut fallback: Option<bool> = None;
    for m in &cir.modules {
        for item in &m.items {
            if let CirItem::Function(f) = item
                && f.name == name
            {
                if m.path == prefer_module {
                    return f.fallible;
                }
                fallback = Some(f.fallible);
            }
        }
    }
    fallback.unwrap_or(false)
}

fn param_mode_at(f: &CirFunction, index: usize, skip_self: bool) -> Option<OwnershipMode> {
    let offset = if skip_self { 1 } else { 0 };
    f.params.get(index + offset).map(|p| p.mode)
}

fn unique_test_fn_name(used: &mut HashSet<String>, module: &str, name: &str) -> String {
    let base = sanitize_test_name(module, name);
    if used.insert(base.clone()) {
        return base;
    }
    let mut i = 2u32;
    loop {
        let candidate = format!("{base}_{i}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        i += 1;
    }
}

fn sanitize_ident_part(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch.is_whitespace() || ch == '-' || ch == '_' || ch == '.')
            && !out.ends_with('_')
            && !out.is_empty()
        {
            out.push('_');
        }
    }
    out
}

fn sanitize_test_name(module: &str, name: &str) -> String {
    let mod_s = sanitize_ident_part(module);
    let name_s = sanitize_ident_part(name);
    let combined = if mod_s.is_empty() {
        name_s
    } else if name_s.is_empty() {
        mod_s
    } else {
        format!("{mod_s}_{name_s}")
    };
    // Prefix so generated `fn` names cannot shadow `use super::*` items
    // (e.g. test "proxy demo" vs `pub fn proxy_demo`).
    if combined.is_empty() {
        "test_unnamed".into()
    } else if combined.starts_with("test_") {
        combined
    } else {
        format!("test_{combined}")
    }
}

fn emit_block(out: &mut String, block: &Block, indent: usize, ctx: &HarnessCtx<'_>) {
    let pad = " ".repeat(indent);
    let index_mut = harness_index_assign_names(block);
    for stmt in &block.stmts {
        match stmt {
            Stmt::Expr(e) => {
                let _ = writeln!(out, "{pad}{};", emit_expr(ctx, e));
            }
            Stmt::Bind {
                pat,
                value,
                mutable,
                ..
            } => {
                let name = pat_name(pat);
                let rhs = emit_expr(ctx, value);
                let mut_kw = if *mutable
                    || matches!(&value.kind, ExprKind::Array(_))
                    || index_mut.contains(&name)
                {
                    "mut "
                } else {
                    ""
                };
                let _ = writeln!(out, "{pad}let {mut_kw}{name} = {rhs};");
            }
            Stmt::Assign { target, value } => {
                let _ = writeln!(
                    out,
                    "{pad}let mut {name} = {rhs};",
                    name = target.name,
                    rhs = emit_expr(ctx, value)
                );
            }
        }
    }
    if let Some(tail) = &block.tail {
        let _ = writeln!(out, "{pad}{};", emit_expr(ctx, tail));
    }
}

fn pat_name(pat: &crisp_ast::pat::Pat) -> String {
    match &pat.kind {
        PatKind::Ident(id) => id.name.clone(),
        _ => "_".into(),
    }
}

fn harness_index_assign_names(block: &Block) -> HashSet<String> {
    let mut names = HashSet::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Expr(e) | Stmt::Bind { value: e, .. } | Stmt::Assign { value: e, .. } => {
                harness_walk_index_assign(e, &mut names);
            }
        }
    }
    if let Some(t) = &block.tail {
        harness_walk_index_assign(t, &mut names);
    }
    names
}

fn harness_walk_index_assign(expr: &Expr, names: &mut HashSet<String>) {
    match &expr.kind {
        ExprKind::IndexAssign { base, .. } => {
            if let ExprKind::Ident(id) = &base.kind {
                names.insert(id.name.clone());
            }
            harness_walk_index_assign(base, names);
        }
        ExprKind::Block(b) => {
            names.extend(harness_index_assign_names(b));
        }
        ExprKind::If {
            then_branch,
            else_branch,
            cond,
            ..
        } => {
            harness_walk_index_assign(cond, names);
            harness_walk_index_assign(then_branch, names);
            if let Some(e) = else_branch {
                harness_walk_index_assign(e, names);
            }
        }
        ExprKind::Binary { left, right, .. } => {
            harness_walk_index_assign(left, names);
            harness_walk_index_assign(right, names);
        }
        ExprKind::Call { args, func, .. } => {
            // `insert` / `remove` on a `set` / `map` mutate their first argument (#180).
            if let ExprKind::Ident(f) = &func.kind
                && matches!(f.name.as_str(), "insert" | "remove")
                && let Some(ExprKind::Ident(recv)) = args.first().map(|a| &a.kind)
            {
                names.insert(recv.name.clone());
            }
            harness_walk_index_assign(func, names);
            for a in args {
                harness_walk_index_assign(a, names);
            }
        }
        _ => {}
    }
}

fn prelude_rust_path(name: &str) -> Option<&'static str> {
    std_functions()
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.rust_path)
}

fn emit_pat_for_test(ctx: &HarnessCtx<'_>, pat: &crisp_ast::pat::Pat) -> String {
    match &pat.kind {
        PatKind::Wildcard => "_".into(),
        PatKind::Ident(id) => id.name.clone(),
        PatKind::OptionSome(inner) => format!("Some({})", emit_pat_for_test(ctx, inner)),
        PatKind::OptionNone => "None".into(),
        PatKind::Literal(e) => emit_expr(ctx, e),
        _ => "_".into(),
    }
}

/// `set` / `map` prelude calls in `test` blocks (#180).
fn emit_coll_call_for_test(
    ctx: &HarnessCtx<'_>,
    name: &str,
    args: &[Expr],
    span: Span,
) -> Option<String> {
    let ty = if crate::coll_emit::COLL_CTORS.contains(&name) {
        ctx.expr_ty(span)?
    } else if crate::coll_emit::COLL_OPS.contains(&name) {
        ctx.expr_ty(args.first()?.span)?
    } else {
        return None;
    };
    let c = crate::coll_emit::coll_ty(&crisp_cir::CirTy::from_ty(ty), &crate::emit::format_ty)?;
    let t = crate::coll_emit::coll_template(name, args.len(), &c)?;
    let ops: Vec<&Expr> = args.iter().collect();
    Some(fill_coll_for_test(ctx, &t, &ops))
}

fn fill_coll_for_test(ctx: &HarnessCtx<'_>, template: &str, ops: &[&Expr]) -> String {
    use crate::coll_emit::Piece;
    let mut out = String::new();
    for piece in crate::coll_emit::pieces(template) {
        match piece {
            Piece::Lit(s) => out.push_str(&s),
            Piece::Recv | Piece::MutRecv => out.push_str(&emit_expr(ctx, ops[0])),
            Piece::Arg(i) => out.push_str(&emit_expr(ctx, ops[i])),
            Piece::OwnedArg(i) => {
                out.push_str(&emit_call_arg_for_test(ctx, ops[i], OwnershipMode::Owned))
            }
        }
    }
    out
}

fn emit_prelude_call_for_test(ctx: &HarnessCtx<'_>, name: &str, args: &[Expr]) -> Option<String> {
    if name == "some" && args.len() == 1 {
        return Some(format!("Some({})", emit_expr(ctx, &args[0])));
    }
    if name == "none" && args.is_empty() {
        return Some("None".into());
    }
    let path = prelude_rust_path(name)?;
    Some(match path {
        "__crisp_starts_with" if args.len() >= 2 => format!(
            "{}.starts_with({})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_ends_with" if args.len() >= 2 => format!(
            "{}.ends_with({})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_contains" if args.len() >= 2 => {
            let a0 = &args[0];
            let vecish = matches!(a0.kind, ExprKind::Array(_))
                || matches!(
                    &a0.kind,
                    ExprKind::Call { func, .. }
                        if matches!(&func.kind, ExprKind::Ident(id) if id.name == "new")
                )
                || ctx
                    .expr_ty(a0.span)
                    .is_some_and(|t| matches!(t, Ty::Named { name, .. } if name == "vec"));
            if vecish {
                format!(
                    "{}.iter().any(|e| e == &({}))",
                    emit_expr(ctx, a0),
                    emit_expr(ctx, &args[1])
                )
            } else {
                format!(
                    "{}.contains({})",
                    emit_expr(ctx, a0),
                    emit_call_arg_for_test(ctx, &args[1], OwnershipMode::Borrow)
                )
            }
        }
        "__crisp_find" if args.len() >= 2 => format!(
            "{}.find({}).map(|i| i as i64)",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_replace" if args.len() >= 3 => format!(
            "{}.replace({}, {})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1]),
            emit_expr(ctx, &args[2])
        ),
        "__crisp_trim" if !args.is_empty() => {
            format!("{}.trim().to_string()", emit_expr(ctx, &args[0]))
        }
        "__crisp_split" if args.len() >= 2 => format!(
            "{}.split({}).map(|s| s.to_string()).collect::<Vec<_>>()",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_split_whitespace" if !args.is_empty() => format!(
            "{}.split_whitespace().map(|s| s.to_string()).collect::<Vec<_>>()",
            emit_expr(ctx, &args[0])
        ),
        "__crisp_lines" if !args.is_empty() => format!(
            "{}.lines().map(|s| s.to_string()).collect::<Vec<_>>()",
            emit_expr(ctx, &args[0])
        ),
        "__crisp_to_lower" if !args.is_empty() => {
            format!("{}.to_ascii_lowercase()", emit_expr(ctx, &args[0]))
        }
        "__crisp_to_upper" if !args.is_empty() => {
            format!("{}.to_ascii_uppercase()", emit_expr(ctx, &args[0]))
        }
        "__crisp_eq_ignore_case" if args.len() >= 2 => format!(
            "{}.eq_ignore_ascii_case({})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_join" if args.len() >= 2 => format!(
            "{}.join({})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_sort" if !args.is_empty() => format!("{}.sort()", emit_expr(ctx, &args[0])),
        "__crisp_dedup" if !args.is_empty() => format!("{}.dedup()", emit_expr(ctx, &args[0])),
        "__crisp_windows" if args.len() >= 2 => format!(
            "{}.windows({} as usize).map(|w| w.to_vec()).collect::<Vec<_>>()",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "Vec::new" => "Vec::new()".into(),
        "Vec::push" if args.len() >= 2 => format!(
            "{}.push({})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "Vec::len" if !args.is_empty() => {
            format!("{}.len() as i64", emit_expr(ctx, &args[0]))
        }
        "__crisp_chars" if !args.is_empty() => format!(
            "{}.chars().collect::<Vec<char>>()",
            emit_expr(ctx, &args[0])
        ),
        "__crisp_code" if !args.is_empty() => {
            format!("({}) as u32 as i64", emit_expr(ctx, &args[0]))
        }
        "__crisp_from_code" if !args.is_empty() => {
            format!("char::from_u32(({}) as u32)", emit_expr(ctx, &args[0]))
        }
        "__crisp_char_is_ascii"
        | "__crisp_char_is_alphanumeric"
        | "__crisp_char_is_whitespace"
        | "__crisp_char_is_control"
            if !args.is_empty() =>
        {
            let meth = path.strip_prefix("__crisp_char_").unwrap();
            format!("{}.{}()", emit_expr(ctx, &args[0]), meth)
        }
        "__crisp_regex_new" if !args.is_empty() => format!(
            "regex::Regex::new(&{}).expect(\"regex\")",
            emit_expr(ctx, &args[0])
        ),
        "__crisp_regex_is_match" if args.len() >= 2 => format!(
            "{}.is_match(&{})",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_regex_find_line" if args.len() >= 2 => format!(
            "{{ let re = {}; let text = {}.to_string(); let mut found: i64 = 0; for (i, line) in text.lines().enumerate() {{ if re.is_match(line) {{ found = (i as i64) + 1; break; }} }} found }}",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_regex_replace_all" if args.len() >= 3 => format!(
            "{}.replace_all(&{}, {}).into_owned()",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1]),
            emit_expr(ctx, &args[2])
        ),
        "__crisp_read_bytes" | "__crisp_u16_le" | "__crisp_u32_le" | "__crisp_u64_le"
        | "__crisp_u16_be" | "__crisp_u32_be" | "__crisp_u64_be"
            if args.len() >= 2 =>
        {
            format!(
                "{path}(&({}), ({}) as i64)",
                emit_expr(ctx, &args[0]),
                emit_expr(ctx, &args[1])
            )
        }
        "__crisp_starts_with_bytes" | "__crisp_find_bytes" if args.len() >= 2 => format!(
            "{path}(&({}), &({}))",
            emit_expr(ctx, &args[0]),
            emit_expr(ctx, &args[1])
        ),
        "__crisp_parse_toml"
        | "__crisp_parse_yaml"
        | "__crisp_bytes_of"
        | "__crisp_utf8"
        | "__crisp_utf8_lossy"
        | "__crisp_base64_encode"
        | "__crisp_base64_decode"
        | "__crisp_hex_encode"
        | "__crisp_hex_decode"
            if !args.is_empty() =>
        {
            format!("{path}(&({}))", emit_expr(ctx, &args[0]))
        }
        "std::fs::read_to_string"
        | "std::fs::write"
        | "std::fs::create_dir_all"
        | "std::env::var"
        | "std::env::current_dir" => {
            let arg_strs: Vec<_> = args.iter().map(|a| emit_expr(ctx, a)).collect();
            format!(
                "{}({}).map_err(|e| CrispError::Thrown(e.to_string())).expect(\"crisp\")",
                path,
                arg_strs.join(", ")
            )
        }
        _ => return None,
    })
}

fn emit_expr(ctx: &HarnessCtx<'_>, expr: &Expr) -> String {
    if let Some(lifted) = crisp_ast::lift_holes(expr) {
        return emit_expr(ctx, &lifted);
    }
    match &expr.kind {
        ExprKind::Int(n) => n.to_string(),
        ExprKind::UInt(n) => format!("{n}u128"),
        ExprKind::Float(f) => {
            if f.fract() == 0.0 {
                format!("{f}.0_f64")
            } else {
                format!("{f}_f64")
            }
        }
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Char(c) => {
            if c.is_ascii() && !['\\', '\''].contains(c) {
                format!("'{c}'")
            } else {
                format!("'\\u{{{}}}'", *c as u32)
            }
        }
        ExprKind::Str(parts) => {
            let has_interp = parts
                .0
                .iter()
                .any(|p| matches!(p, crisp_ast::expr::StringPart::Expr(_)));
            if !has_interp {
                let mut s = String::from("\"");
                for p in &parts.0 {
                    if let crisp_ast::expr::StringPart::Lit(l) = p {
                        s.push_str(&crate::emit::escape_str(l));
                    }
                }
                s.push('"');
                s
            } else {
                let mut fmt = String::new();
                let mut args = Vec::new();
                for p in &parts.0 {
                    match p {
                        crisp_ast::expr::StringPart::Lit(l) => {
                            let esc = crate::emit::escape_str(l)
                                .replace('{', "{{")
                                .replace('}', "}}");
                            fmt.push_str(&esc);
                        }
                        crisp_ast::expr::StringPart::Expr(e) => {
                            fmt.push_str("{}");
                            args.push(emit_expr(ctx, e));
                        }
                    }
                }
                format!("format!(\"{fmt}\", {})", args.join(", "))
            }
        }
        ExprKind::RawStr(s) => format!("{s:?}"),
        ExprKind::Ident(id) if id.name == "none" => "None".into(),
        ExprKind::Ident(id) => ctx.const_read(&id.name).unwrap_or_else(|| id.name.clone()),
        ExprKind::Call { func, args } => {
            // Associated fn / enum ctor / instance method: Field under Call.
            if let ExprKind::Field { base, field } = &func.kind {
                if let ExprKind::Ident(ty) = &base.kind
                    && ty
                        .name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                {
                    let arg_strs: Vec<_> = args
                        .iter()
                        .enumerate()
                        .map(|(i, a)| {
                            emit_call_arg_for_test(
                                ctx,
                                a,
                                ctx.method_param_mode(&field.name, i, false),
                            )
                        })
                        .collect();
                    return format!("{}::{}({})", ty.name, field.name, arg_strs.join(", "));
                }
                // Instance: recv.method(args) — including chained AssocCall receivers.
                // Eq.equal / Ord.compare take `&Self`.
                let args_fmt = if matches!(field.name.as_str(), "equal" | "compare") {
                    args.iter()
                        .map(|a| format!("&{}", emit_expr(ctx, a)))
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    args.iter()
                        .enumerate()
                        .map(|(i, a)| {
                            emit_call_arg_for_test(
                                ctx,
                                a,
                                ctx.method_param_mode(&field.name, i, true),
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                return format!("{}.{}({})", emit_expr(ctx, base), field.name, args_fmt);
            }
            let callee = match &func.kind {
                ExprKind::Ident(id) => {
                    if let Some(crate_name) = ctx.rust_crate_for(&id.name) {
                        format!("{crate_name}::{}", id.name)
                    } else {
                        id.name.clone()
                    }
                }
                _ => format!("({})", emit_expr(ctx, func)),
            };
            if callee == "assert_eq" {
                let arg_strs: Vec<_> = args.iter().map(|a| emit_expr(ctx, a)).collect();
                return emit_assert_eq(args, &arg_strs);
            }
            if let ExprKind::Ident(id) = &func.kind
                && let Some(out) = emit_coll_call_for_test(ctx, &id.name, args, expr.span)
            {
                return out;
            }
            if let ExprKind::Ident(id) = &func.kind
                && let Some(out) = emit_prelude_call_for_test(ctx, &id.name, args)
            {
                return out;
            }
            // Known serde_json stubs (#55 / #166): match production emit (&Value, absorb Result).
            if let ExprKind::Ident(id) = &func.kind
                && ctx.rust_crate_for(&id.name) == Some("serde_json")
            {
                match id.name.as_str() {
                    "from_str" if args.len() == 1 => {
                        return format!(
                            "serde_json::from_str::<serde_json::Value>(&{}).expect(\"serde_json\")",
                            emit_expr(ctx, &args[0])
                        );
                    }
                    "to_string" | "to_string_pretty" if args.len() == 1 => {
                        return format!(
                            "serde_json::{}(&{}).expect(\"serde_json\")",
                            id.name,
                            emit_expr(ctx, &args[0])
                        );
                    }
                    _ => {}
                }
            }
            let local_name = match &func.kind {
                ExprKind::Ident(id) => id.name.as_str(),
                _ => "",
            };
            let arg_strs: Vec<_> = args
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    if let Some(crate_name) = ctx.rust_crate_for(local_name) {
                        if ctx.rust_extern_vec_param(crate_name, local_name, i) {
                            return format!("{}.as_slice()", emit_expr(ctx, a));
                        }
                        if ctx.rust_extern_ref_param(crate_name, local_name, i) {
                            return format!("&({})", emit_expr(ctx, a));
                        }
                        if matches!(a.kind, ExprKind::Str(_) | ExprKind::RawStr(_)) {
                            return emit_call_arg_for_test(ctx, a, OwnershipMode::Borrow);
                        }
                    }
                    emit_call_arg_for_test(ctx, a, ctx.ident_param_mode(local_name, i))
                })
                .collect();
            let call = format!("{}({})", callee, arg_strs.join(", "));
            if !local_name.is_empty()
                && ctx.rust_crate_for(local_name).is_none()
                && ctx.fn_is_fallible(local_name)
            {
                format!("{call}.expect(\"crisp\")")
            } else {
                call
            }
        }
        ExprKind::Binary { op, left, right } => {
            let op_str = match op {
                crisp_ast::expr::BinaryOp::Add => "+",
                crisp_ast::expr::BinaryOp::Sub => "-",
                crisp_ast::expr::BinaryOp::Mul => "*",
                crisp_ast::expr::BinaryOp::Div => "/",
                crisp_ast::expr::BinaryOp::Pow => ".powf",
                crisp_ast::expr::BinaryOp::Concat => "+",
                crisp_ast::expr::BinaryOp::Eq => "==",
                crisp_ast::expr::BinaryOp::Ne => "!=",
                crisp_ast::expr::BinaryOp::Lt => "<",
                crisp_ast::expr::BinaryOp::Le => "<=",
                crisp_ast::expr::BinaryOp::Gt => ">",
                crisp_ast::expr::BinaryOp::Ge => ">=",
                crisp_ast::expr::BinaryOp::And => "&&",
                crisp_ast::expr::BinaryOp::Or => "||",
                crisp_ast::expr::BinaryOp::In => "in",
                _ => "+",
            };
            if matches!(op, crisp_ast::expr::BinaryOp::Concat) {
                return format!(
                    "format!(\"{{}}{{}}\", {}, {})",
                    emit_expr(ctx, left),
                    emit_expr(ctx, right)
                );
            }
            if matches!(op, crisp_ast::expr::BinaryOp::In)
                && let Some(c) = ctx
                    .expr_ty(right.span)
                    .map(crisp_cir::CirTy::from_ty)
                    .and_then(|t| crate::coll_emit::coll_ty(&t, &crate::emit::format_ty))
                && let Some(t) = crate::coll_emit::coll_template("contains", 2, &c)
            {
                return fill_coll_for_test(ctx, &t, &[right.as_ref(), left.as_ref()]);
            }
            if matches!(op, crisp_ast::expr::BinaryOp::In) {
                let rhs = right.as_ref();
                if ctx
                    .expr_ty(rhs.span)
                    .is_some_and(|t| matches!(t, Ty::Named { name, .. } if name == "vec"))
                {
                    return format!(
                        "{}.iter().any(|e| e == &({}))",
                        emit_expr(ctx, right),
                        emit_expr(ctx, left)
                    );
                }
                return format!(
                    "{}.contains({})",
                    emit_expr(ctx, right),
                    emit_call_arg_for_test(ctx, left, OwnershipMode::Borrow)
                );
            }
            if matches!(op, crisp_ast::expr::BinaryOp::Pow) {
                format!(
                    "(({}) as f64).powf(({}) as f64)",
                    emit_expr(ctx, left),
                    emit_expr(ctx, right)
                )
            } else {
                format!(
                    "{} {} {}",
                    emit_binop_operand(ctx, left, *op, false),
                    op_str,
                    emit_binop_operand(ctx, right, *op, true)
                )
            }
        }
        ExprKind::Unary { op, expr: inner } => {
            let op_s = match op {
                crisp_ast::expr::UnaryOp::Neg => "-",
                crisp_ast::expr::UnaryOp::Not | crisp_ast::expr::UnaryOp::BitNot => "!",
            };
            let inner_s = emit_expr(ctx, inner);
            if matches!(inner.kind, ExprKind::Binary { .. }) {
                format!("{op_s}({inner_s})")
            } else {
                format!("{op_s}{inner_s}")
            }
        }
        ExprKind::Cast { expr: inner, ty } => {
            let rust_ty = match &ty.kind {
                crisp_ast::ty::TypeKind::Named(id) if id.name == "float" => "f64",
                crisp_ast::ty::TypeKind::Named(id) if id.name == "int" || id.name == "uint" => {
                    "i64"
                }
                _ => "f64",
            };
            format!("({}) as {rust_ty}", emit_expr(ctx, inner))
        }
        ExprKind::Block(b) => {
            let mut inner = String::new();
            emit_block(&mut inner, b, 0, ctx);
            format!("{{ {inner} }}")
        }
        ExprKind::Field { base, field } => {
            // Unit enum variant: Color.Red
            if let ExprKind::Ident(ty) = &base.kind
                && ty
                    .name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
            {
                format!("{}::{}", ty.name, field.name)
            } else {
                format!("{}.{}", emit_expr(ctx, base), field.name)
            }
        }
        ExprKind::StructLit { name, fields } => {
            if fields.is_empty() {
                format!("{} {{}}", name.name)
            } else {
                let parts: Vec<_> = fields
                    .iter()
                    .map(|f| {
                        let val = emit_expr(ctx, &f.value);
                        let val = if matches!(f.value.kind, ExprKind::Str(_) | ExprKind::RawStr(_))
                        {
                            format!("{val}.to_string()")
                        } else {
                            val
                        };
                        format!("{}: {val}", f.name.name)
                    })
                    .collect();
                format!("{} {{ {} }}", name.name, parts.join(", "))
            }
        }
        ExprKind::ObjectLit { fields } => {
            let parts: Vec<_> = fields
                .iter()
                .map(|f| {
                    let val = if matches!(f.value.kind, ExprKind::Ident(ref id) if id.name == "none")
                    {
                        "null".into()
                    } else {
                        emit_expr(ctx, &f.value)
                    };
                    format!("\"{}\": {val}", f.name.name)
                })
                .collect();
            format!("serde_json::json!({{{}}})", parts.join(", "))
        }
        ExprKind::Array(elems) => {
            if elems.is_empty() {
                "Vec::new()".into()
            } else {
                let parts: Vec<_> = elems.iter().map(|e| emit_expr(ctx, e)).collect();
                format!("vec![{}]", parts.join(", "))
            }
        }
        ExprKind::Index { base, index } => {
            format!(
                "{}[({}) as usize]",
                emit_expr(ctx, base),
                emit_expr(ctx, index)
            )
        }
        ExprKind::Slice { base, lo, hi } => {
            let lo_s = lo
                .as_ref()
                .map(|e| emit_expr(ctx, e))
                .unwrap_or_else(|| "0".into());
            let hi_s = hi
                .as_ref()
                .map(|e| emit_expr(ctx, e))
                .unwrap_or_else(|| "__n".into());
            if ctx
                .expr_ty(expr.span)
                .is_some_and(|t| matches!(t, Ty::Str | Ty::StrSlice))
            {
                format!(
                    "__crisp_char_slice(&{}, {}, {})",
                    emit_expr(ctx, base),
                    lo_s,
                    hi_s.replace("__n", "__len")
                )
            } else {
                format!(
                    "({{ let __v = {}; let __n = __v.len(); let __lo = {} as usize; let __hi = {} as usize; __v[__lo..__hi].to_vec() }})",
                    emit_expr(ctx, base),
                    lo_s,
                    hi_s
                )
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            let mut s = format!("match {} {{", emit_expr(ctx, scrutinee));
            for arm in arms {
                s.push(' ');
                s.push_str(&emit_pat_for_test(ctx, &arm.pat));
                s.push_str(" => ");
                s.push_str(&emit_expr(ctx, &arm.body));
                s.push(',');
            }
            s.push_str(" }");
            s
        }
        ExprKind::IndexAssign { base, index, value } => format!(
            "{}[({}) as usize] = {}",
            emit_expr(ctx, base),
            emit_expr(ctx, index),
            emit_expr(ctx, value)
        ),
        ExprKind::Lambda { params, body } => {
            let names: Vec<_> = params.iter().map(|p| p.name.name.as_str()).collect();
            format!("move |{}| {}", names.join(", "), emit_expr(ctx, body))
        }
        _ => "()".into(),
    }
}

fn emit_binop_operand(
    ctx: &HarnessCtx<'_>,
    expr: &Expr,
    parent: crisp_ast::expr::BinaryOp,
    is_right: bool,
) -> String {
    let inner = emit_expr(ctx, expr);
    if ast_binop_needs_parens(expr, parent, is_right) {
        format!("({inner})")
    } else {
        inner
    }
}

fn ast_binop_needs_parens(expr: &Expr, parent: crisp_ast::expr::BinaryOp, is_right: bool) -> bool {
    let ExprKind::Binary { op, .. } = &expr.kind else {
        return false;
    };
    if matches!(
        op,
        crisp_ast::expr::BinaryOp::Pow | crisp_ast::expr::BinaryOp::Concat
    ) {
        return false;
    }
    let cp = op.rust_prec();
    let pp = parent.rust_prec();
    cp < pp || (cp == pp && is_right)
}

fn emit_assert_eq(args: &[Expr], emitted: &[String]) -> String {
    // Epsilon only for numeric floats. A nested float must not force `.abs()` on
    // bool / str / comparison (`assert_eq(ignites(1.2, 0.8), true)`, #102).
    if emitted.len() >= 2
        && args.iter().any(contains_float_literal)
        && !args.iter().any(is_non_numeric_eq_side)
    {
        format!("assert!(({} - ({})).abs() < 1e-9)", emitted[0], emitted[1])
    } else {
        format!("assert_eq!({})", emitted.join(", "))
    }
}

fn is_non_numeric_eq_side(expr: &Expr) -> bool {
    matches!(
        &expr.kind,
        ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::RawStr(_)
            | ExprKind::Char(_)
            | ExprKind::Binary {
                op: crisp_ast::expr::BinaryOp::Eq
                    | crisp_ast::expr::BinaryOp::Ne
                    | crisp_ast::expr::BinaryOp::Lt
                    | crisp_ast::expr::BinaryOp::Le
                    | crisp_ast::expr::BinaryOp::Gt
                    | crisp_ast::expr::BinaryOp::Ge
                    | crisp_ast::expr::BinaryOp::And
                    | crisp_ast::expr::BinaryOp::Or,
                ..
            }
    )
}

fn contains_float_literal(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Float(_) => true,
        ExprKind::Call { args, .. } => args.iter().any(contains_float_literal),
        ExprKind::Unary { expr: inner, .. } | ExprKind::Cast { expr: inner, .. } => {
            contains_float_literal(inner)
        }
        ExprKind::Binary { left, right, .. } => {
            contains_float_literal(left) || contains_float_literal(right)
        }
        ExprKind::Field { base, .. } => contains_float_literal(base),
        ExprKind::Block(b) => {
            b.tail.as_ref().is_some_and(|t| contains_float_literal(t))
                || b.stmts.iter().any(|s| match s {
                    Stmt::Expr(e) | Stmt::Bind { value: e, .. } | Stmt::Assign { value: e, .. } => {
                        contains_float_literal(e)
                    }
                })
        }
        _ => false,
    }
}

fn emit_call_arg_for_test(ctx: &HarnessCtx<'_>, expr: &Expr, mode: OwnershipMode) -> String {
    match &expr.kind {
        // Copy scalars emit by value in CIR/Rust (Owned); do not borrow int/bool/char lits.
        ExprKind::Int(n) => n.to_string(),
        ExprKind::UInt(n) => format!("{n}u128"),
        ExprKind::Float(f) => {
            let s = if f.fract() == 0.0 {
                format!("{f}.0_f64")
            } else {
                format!("{f}_f64")
            };
            if matches!(mode, OwnershipMode::Borrow) {
                format!("&{s}")
            } else {
                s
            }
        }
        ExprKind::Bool(_) | ExprKind::Char(_) => emit_expr(ctx, expr),
        // String literals type as `&str`, while interpolated strings emit `format!(...)` (`String`).
        ExprKind::Str(parts) => {
            let has_interp = parts
                .0
                .iter()
                .any(|p| matches!(p, crisp_ast::expr::StringPart::Expr(_)));
            let emitted = emit_expr(ctx, expr);
            if has_interp {
                if matches!(mode, OwnershipMode::Borrow) {
                    format!("&{emitted}")
                } else {
                    emitted
                }
            } else if matches!(mode, OwnershipMode::Owned) {
                format!("{emitted}.to_string()")
            } else {
                emitted
            }
        }
        ExprKind::RawStr(_) => {
            let emitted = emit_expr(ctx, expr);
            if matches!(mode, OwnershipMode::Owned) {
                format!("{emitted}.to_string()")
            } else {
                emitted
            }
        }
        _ => {
            let inner = emit_expr(ctx, expr);
            if matches!(mode, OwnershipMode::MutBorrow) {
                format!("&mut {inner}")
            } else if matches!(mode, OwnershipMode::Borrow) {
                format!("&{inner}")
            } else {
                inner
            }
        }
    }
}

pub fn run_tests(crate_root: &Path) -> Result<TestRunReport, TestHarnessError> {
    verify_sealed_api(crate_root).map_err(|e| TestHarnessError::Other(e.into()))?;

    let tests = collect_tests(crate_root)?;
    let compile_fail: Vec<_> = tests.iter().filter(|t| t.compile_fail).collect();
    for t in &compile_fail {
        run_compile_fail_test(t)?;
    }

    let runtime_count = tests.iter().filter(|t| !t.compile_fail).count();

    if runtime_count == 0 {
        return Ok(TestRunReport {
            runtime_passed: 0,
            compile_fail_passed: compile_fail.len(),
            emitted_tests: emit_test_module(&tests),
        });
    }

    with_emit_dir_lock(crate_root, || {
        let cir = analyze_and_build_cir(crate_root)?;
        let tests_by_module = emit_tests_by_module(crate_root, &tests, Some(&cir));
        let emitted_tests = tests_by_module
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("");
        let manifest = read_manifest(crate_root).context("read crisp.toml")?;
        let mut deps = resolve_dependencies(&manifest);
        crate::pipeline::merge_cir_deps(&mut deps, &cir);
        let emitted = emit_crate(&cir);
        write_cargo_project_unlocked(
            crate_root,
            &emitted,
            &manifest,
            &deps,
            Some(&tests_by_module),
        )
        .context("write target/rust with tests")?;

        match cargo_test(crate_root) {
            Err(CargoError::NotFound) => Err(TestHarnessError::Other(anyhow::anyhow!(
                "cargo not on PATH"
            ))),
            Err(CargoError::BuildFailed(output)) => Err(TestHarnessError::RuntimeFailed {
                name: "cargo test".into(),
                output,
            }),
            Err(e) => Err(TestHarnessError::Cargo(e)),
            Ok(()) => Ok(TestRunReport {
                runtime_passed: runtime_count,
                compile_fail_passed: compile_fail.len(),
                emitted_tests,
            }),
        }
    })
}

fn run_compile_fail_test(test: &CollectedTest) -> Result<(), TestHarnessError> {
    let temp = tempfile::TempDir::new().map_err(|e| TestHarnessError::Other(e.into()))?;
    write_probe_crate(temp.path(), test)?;

    match TypeChecker::check_crate(temp.path()) {
        Ok(_) => Err(TestHarnessError::CompileFailPassed {
            name: test.name.clone(),
        }),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("E00") || msg.contains("unknown") || msg.contains("unification") {
                Ok(())
            } else {
                Err(TestHarnessError::CompileFailWrongReason {
                    name: test.name.clone(),
                    reason: msg,
                })
            }
        }
    }
}

fn write_probe_crate(dir: &Path, test: &CollectedTest) -> Result<(), TestHarnessError> {
    std::fs::write(
        dir.join("crisp.toml"),
        r#"[package]
name = "probe"
version = "0.1.0"
edition = "2026"
"#,
    )
    .map_err(|e| TestHarnessError::Other(e.into()))?;
    let src_dir = dir.join("src");
    std::fs::create_dir_all(&src_dir).map_err(|e| TestHarnessError::Other(e.into()))?;
    let body = block_to_crisp(&test.body);
    let main = format!("probe() = {{\n{body}\n}}\n\npub main() = probe()\n");
    std::fs::write(src_dir.join("main.crp"), main)
        .map_err(|e| TestHarnessError::Other(e.into()))?;
    Ok(())
}

fn block_to_crisp(block: &Block) -> String {
    let mut lines = Vec::new();
    for stmt in &block.stmts {
        match stmt {
            Stmt::Expr(e) => lines.push(emit_crisp_expr(e)),
            Stmt::Bind { pat, value, .. } => {
                lines.push(format!("{} := {}", pat_name(pat), emit_crisp_expr(value)));
            }
            Stmt::Assign { target, value } => {
                lines.push(format!("{} := {}", target.name, emit_crisp_expr(value)));
            }
        }
    }
    if let Some(tail) = &block.tail {
        lines.push(emit_crisp_expr(tail));
    }
    lines
        .into_iter()
        .map(|l| format!("    {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn emit_crisp_expr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Int(n) => n.to_string(),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Str(parts) => {
            let mut s = String::from("\"");
            for p in &parts.0 {
                if let crisp_ast::expr::StringPart::Lit(l) = p {
                    s.push_str(l);
                }
            }
            s.push('"');
            s
        }
        ExprKind::RawStr(s) => format!("r\"{s}\""),
        ExprKind::Ident(id) => id.name.clone(),
        ExprKind::Call { func, args } => {
            let name = match &func.kind {
                ExprKind::Ident(id) => id.name.clone(),
                _ => "unknown".into(),
            };
            let arg_strs: Vec<_> = args.iter().map(emit_crisp_expr).collect();
            format!("{}({})", name, arg_strs.join(", "))
        }
        ExprKind::Binary { op, left, right } => match op {
            crisp_ast::expr::BinaryOp::Concat => {
                format!("{} ++ {}", emit_crisp_expr(left), emit_crisp_expr(right))
            }
            _ => format!("{} + {}", emit_crisp_expr(left), emit_crisp_expr(right)),
        },
        _ => "()".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_names() {
        assert_eq!(
            sanitize_test_name("main", "greet works"),
            "test_main_greet_works"
        );
        assert_eq!(sanitize_test_name("main", "A-B"), "test_main_a_b");
        assert_eq!(
            sanitize_test_name("main", "proxy demo"),
            "test_main_proxy_demo"
        );
        assert_eq!(
            sanitize_test_name("analysis.ignition", "wide kernel ignites"),
            "test_analysis_ignition_wide_kernel_ignites"
        );
        assert_eq!(
            sanitize_test_name("main", "test_already"),
            "test_main_test_already"
        );
    }

    #[test]
    fn emit_assert_eq_test() {
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "addition".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![Stmt::Expr(Expr {
                    kind: ExprKind::Call {
                        func: Box::new(Expr {
                            kind: ExprKind::Ident(crisp_ast::ident::Ident {
                                name: "assert_eq".into(),
                                span: Default::default(),
                            }),
                            span: Default::default(),
                        }),
                        args: vec![
                            Expr {
                                kind: ExprKind::Int(2),
                                span: Default::default(),
                            },
                            Expr {
                                kind: ExprKind::Int(2),
                                span: Default::default(),
                            },
                        ],
                    },
                    span: Default::default(),
                })],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(out.contains("assert_eq!"));
        assert!(out.contains("fn test_main_addition"));
    }

    #[test]
    fn emit_float_assert_uses_epsilon() {
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "float add".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![Stmt::Expr(Expr {
                    kind: ExprKind::Call {
                        func: Box::new(Expr {
                            kind: ExprKind::Ident(crisp_ast::ident::Ident {
                                name: "assert_eq".into(),
                                span: Default::default(),
                            }),
                            span: Default::default(),
                        }),
                        args: vec![
                            Expr {
                                kind: ExprKind::Float(1.5),
                                span: Default::default(),
                            },
                            Expr {
                                kind: ExprKind::Float(1.5),
                                span: Default::default(),
                            },
                        ],
                    },
                    span: Default::default(),
                })],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(out.contains(".abs() < 1e-9"));
        assert!(out.contains("fn test_main_float_add"));
    }

    fn ident_expr(name: &str) -> Expr {
        Expr {
            kind: ExprKind::Ident(crisp_ast::ident::Ident {
                name: name.into(),
                span: Default::default(),
            }),
            span: Default::default(),
        }
    }

    fn call_assert_eq(args: Vec<Expr>) -> Stmt {
        Stmt::Expr(Expr {
            kind: ExprKind::Call {
                func: Box::new(ident_expr("assert_eq")),
                args,
            },
            span: Default::default(),
        })
    }

    #[test]
    fn duplicate_titles_get_module_prefixed_names() {
        let tests = vec![
            CollectedTest {
                module: "analysis.ignition".into(),
                name: "wide kernel ignites".into(),
                compile_fail: false,
                body: Block {
                    stmts: vec![],
                    tail: None,
                    span: Default::default(),
                },
            },
            CollectedTest {
                module: "failure.relight".into(),
                name: "wide kernel ignites".into(),
                compile_fail: false,
                body: Block {
                    stmts: vec![],
                    tail: None,
                    span: Default::default(),
                },
            },
        ];
        let out = emit_test_module(&tests);
        assert!(out.contains("fn test_analysis_ignition_wide_kernel_ignites"));
        assert!(out.contains("fn test_failure_relight_wide_kernel_ignites"));
    }

    #[test]
    fn assert_eq_bool_with_nested_float_is_not_epsilon() {
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "bool".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![call_assert_eq(vec![
                    Expr {
                        kind: ExprKind::Call {
                            func: Box::new(ident_expr("ignites")),
                            args: vec![
                                Expr {
                                    kind: ExprKind::Float(1.2),
                                    span: Default::default(),
                                },
                                Expr {
                                    kind: ExprKind::Float(0.8),
                                    span: Default::default(),
                                },
                            ],
                        },
                        span: Default::default(),
                    },
                    Expr {
                        kind: ExprKind::Bool(true),
                        span: Default::default(),
                    },
                ])],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(out.contains("assert_eq!"), "{out}");
        assert!(!out.contains(".abs()"), "{out}");
    }

    #[test]
    fn assert_eq_str_is_not_epsilon() {
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "str".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![call_assert_eq(vec![
                    ident_expr("s"),
                    Expr {
                        kind: ExprKind::Str(crisp_ast::expr::StringParts(vec![
                            crisp_ast::expr::StringPart::Lit("FLASHBACK".into()),
                        ])),
                        span: Default::default(),
                    },
                ])],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(out.contains("assert_eq!"), "{out}");
        assert!(!out.contains(".abs()"), "{out}");
    }

    fn float_lit(v: f64) -> Expr {
        Expr {
            kind: ExprKind::Float(v),
            span: Default::default(),
        }
    }

    #[test]
    fn assert_eq_float_rhs_binop_is_parenthesized() {
        let rhs = Expr {
            kind: ExprKind::Binary {
                op: crisp_ast::expr::BinaryOp::Sub,
                left: Box::new(float_lit(0.0)),
                right: Box::new(float_lit(2.0)),
            },
            span: Default::default(),
        };
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "paren rhs".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![call_assert_eq(vec![ident_expr("a"), rhs])],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(
            out.contains("(a - (0.0_f64 - 2.0_f64)).abs()"),
            "RHS must be parenthesized (#113):\n{out}"
        );
    }

    #[test]
    fn assert_eq_float_unary_minus_uses_epsilon() {
        let rhs = Expr {
            kind: ExprKind::Unary {
                op: crisp_ast::expr::UnaryOp::Neg,
                expr: Box::new(float_lit(2.0)),
            },
            span: Default::default(),
        };
        let tests = vec![CollectedTest {
            module: "main".into(),
            name: "unary".into(),
            compile_fail: false,
            body: Block {
                stmts: vec![call_assert_eq(vec![ident_expr("a"), rhs])],
                tail: None,
                span: Default::default(),
            },
        }];
        let out = emit_test_module(&tests);
        assert!(out.contains(".abs() < 1e-9"), "{out}");
        assert!(out.contains("-2.0_f64"), "{out}");
    }
}
