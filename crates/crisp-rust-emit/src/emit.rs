//! Pretty-print CIR to idiomatic Rust (spec §17.1).

use crate::source_map::EmitSourceMap;
use crisp_cir::{
    CirBinOp, CirBlock, CirCatchArm, CirConstStorage, CirCrate, CirExpr, CirFunction, CirItem,
    CirModule, CirParam, CirPat, CirShapeTrait, CirStmt, CirStruct, CirTy, CirUnaryOp, CirVariant,
    CirWithFn,
};
use crisp_errors::format_crisp_error_enum;
use crisp_ownership::OwnershipMode;
use crisp_resolve::stdlib::std_rust_path;
use std::collections::HashSet;
use std::fmt::Write;

pub struct EmitResult {
    pub lib_rs: String,
    /// When the crate has both `src/lib.crp` and `src/main.crp`, this is `[lib]`.
    pub lib_module_rs: Option<String>,
    /// `src/lib.crp` only — emit `[lib]`, no dummy `main` (#152).
    pub is_lib_only: bool,
    pub modules: Vec<(String, String)>,
    pub source_map: EmitSourceMap,
}

fn is_crate_root_path(path: &str) -> bool {
    path == "main" || path == "lib"
}

pub fn emit_crate(cir: &CirCrate) -> EmitResult {
    let mut map = EmitSourceMap::default();
    map.package_version = cir.package_version.clone();
    map.set_type_modules(collect_type_modules(cir));
    map.set_rust_extern_spans(cir.rust_extern_spans.clone());
    map.set_rust_extern_vec_params(cir.rust_extern_vec_params.clone());
    map.set_rust_extern_ref_params(cir.rust_extern_ref_params.clone());
    let mut modules = Vec::new();
    let has_main = cir.modules.iter().any(|m| m.path == "main");
    let has_lib = cir.modules.iter().any(|m| m.path == "lib");

    if cir.modules.len() == 1 && is_crate_root_path(&cir.modules[0].path) {
        let mut out = String::new();
        emit_prelude(&mut out, cir);
        emit_module_items(&mut out, &cir.modules[0], cir, &mut map, true);
        return EmitResult {
            lib_rs: out,
            lib_module_rs: None,
            is_lib_only: cir.modules[0].path == "lib",
            modules,
            source_map: map,
        };
    }

    let mut root_rs = String::new();
    emit_prelude(&mut root_rs, cir);

    // Leaf bodies keyed by dotted module path (`math.vector`).
    let mut leaf_bodies: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    for m in &cir.modules {
        if is_crate_root_path(&m.path) {
            continue;
        }
        let mut mod_src = String::new();
        if module_uses_crisp_error(m) {
            let _ = writeln!(mod_src, "use crate::CrispError;");
            let _ = writeln!(mod_src);
        }
        crate::stdlib_emit::emit_regex_statics(&mut mod_src, &m.regex_statics);
        emit_module_items(&mut mod_src, m, cir, &mut map, false);
        leaf_bodies.insert(m.path.clone(), mod_src);
    }

    // Build the full path tree (including intermediate parents) for nested emit (#35).
    let mut tree_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for path in leaf_bodies.keys() {
        let mut prefix = String::new();
        for seg in path.split('.') {
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(seg);
            tree_paths.insert(prefix.clone());
        }
    }

    for path in &tree_paths {
        let children = direct_child_segments(&tree_paths, path);
        let mut src = String::new();
        for child in &children {
            let _ = writeln!(src, "pub mod {child};");
            let _ = writeln!(src, "pub use {child}::*;");
        }
        if let Some(body) = leaf_bodies.get(path) {
            src.push_str(body);
        }
        modules.push((path.clone(), src));
    }

    // Crate root: declare only top-level modules (not `math.vector`).
    let top_level = direct_child_segments(&tree_paths, "");
    let crate_ident = cir.package_name.replace('-', "_");

    let write_root = |path: &str, as_bin_using_lib: bool, map: &mut EmitSourceMap| -> String {
        let mut out = String::new();
        emit_prelude(&mut out, cir);
        if as_bin_using_lib {
            let _ = writeln!(out, "use {crate_ident}::*;");
        } else {
            for top in &top_level {
                let _ = writeln!(out, "mod {top};");
                let _ = writeln!(out, "pub use {top}::*;");
            }
        }
        for m in &cir.modules {
            if m.path == path {
                emit_module_items(&mut out, m, cir, map, true);
            }
        }
        out
    };

    if has_main && has_lib {
        let lib_body = write_root("lib", false, &mut map);
        let main_body = write_root("main", true, &mut map);
        return EmitResult {
            lib_rs: main_body,
            lib_module_rs: Some(lib_body),
            is_lib_only: false,
            modules,
            source_map: map,
        };
    }

    let root_path = if has_lib { "lib" } else { "main" };
    for top in &top_level {
        let _ = writeln!(root_rs, "mod {top};");
        let _ = writeln!(root_rs, "pub use {top}::*;");
    }
    for m in &cir.modules {
        if m.path == root_path {
            emit_module_items(&mut root_rs, m, cir, &mut map, true);
        }
    }

    EmitResult {
        lib_rs: root_rs,
        lib_module_rs: None,
        is_lib_only: has_lib && !has_main,
        modules,
        source_map: map,
    }
}

/// Direct child path segments under `parent` (empty parent = crate-root children).
fn direct_child_segments(
    tree_paths: &std::collections::BTreeSet<String>,
    parent: &str,
) -> Vec<String> {
    let mut children = Vec::new();
    for path in tree_paths {
        let child = if parent.is_empty() {
            let mut parts = path.split('.');
            let first = parts.next().unwrap_or("");
            if parts.next().is_none() {
                Some(first.to_string())
            } else {
                None
            }
        } else {
            path.strip_prefix(parent)
                .and_then(|rest| rest.strip_prefix('.'))
                .and_then(|rest| {
                    if rest.contains('.') {
                        None
                    } else {
                        Some(rest.to_string())
                    }
                })
        };
        if let Some(c) = child {
            children.push(c);
        }
    }
    children.sort();
    children.dedup();
    children
}

fn expr_uses_crisp_error(e: &CirExpr) -> bool {
    match e {
        CirExpr::Call { fallible: true, .. } => true,
        CirExpr::Call { args, .. } => args.iter().any(|a| expr_uses_crisp_error(&a.expr)),
        CirExpr::Throw { .. } | CirExpr::Catch { .. } => true,
        CirExpr::Unary { expr, .. }
        | CirExpr::Clone { expr, .. }
        | CirExpr::Borrow { expr, .. }
        | CirExpr::Try { expr, .. }
        | CirExpr::Field { base: expr, .. }
        | CirExpr::Print { arg: expr, .. }
        | CirExpr::Await { expr, .. } => expr_uses_crisp_error(expr),
        CirExpr::BinOp { left, right, .. } => {
            expr_uses_crisp_error(left) || expr_uses_crisp_error(right)
        }
        CirExpr::Block(b) => {
            b.stmts.iter().any(|s| match s {
                CirStmt::Expr(e)
                | CirStmt::Let { value: e, .. }
                | CirStmt::Assign { value: e, .. } => expr_uses_crisp_error(e),
            }) || b.tail.as_ref().is_some_and(|t| expr_uses_crisp_error(t))
        }
        CirExpr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            expr_uses_crisp_error(cond)
                || expr_uses_crisp_error(then_branch)
                || else_branch
                    .as_ref()
                    .is_some_and(|e| expr_uses_crisp_error(e))
        }
        CirExpr::Return { value, .. } => value.as_ref().is_some_and(|v| expr_uses_crisp_error(v)),
        _ => false,
    }
}

fn module_uses_crisp_error(module: &CirModule) -> bool {
    module.items.iter().any(|item| match item {
        CirItem::Function(f) => {
            f.fallible
                || f.body.stmts.iter().any(|s| match s {
                    CirStmt::Expr(e)
                    | CirStmt::Let { value: e, .. }
                    | CirStmt::Assign { value: e, .. } => expr_uses_crisp_error(e),
                })
                || f.body
                    .tail
                    .as_ref()
                    .is_some_and(|t| expr_uses_crisp_error(t))
        }
        _ => false,
    })
}

fn crate_emits_crisp_error(cir: &CirCrate) -> bool {
    cir.modules.iter().any(module_uses_crisp_error)
}

fn emit_prelude(out: &mut String, cir: &CirCrate) {
    let _ = writeln!(out, "// Generated by crisp — do not edit");
    let _ = writeln!(out, "#![allow(dead_code, unused_variables, clippy::all)]");
    let _ = writeln!(out);
    if !cir.crisp_error.variants.is_empty() || crate_emits_crisp_error(cir) {
        if cir.crisp_error.variants.is_empty() {
            let _ = writeln!(
                out,
                "{}",
                format_crisp_error_enum(&crisp_errors::CrispErrorEnum {
                    variants: vec![crisp_errors::CrispErrorVariant {
                        name: "Thrown".into(),
                        payload_type: "String".into(),
                    }],
                })
            );
        } else {
            let _ = writeln!(out, "{}", format_crisp_error_enum(&cir.crisp_error));
        }
        let _ = writeln!(out);
    }
    emit_std_trait_shims(out, cir);
    crate::stdlib_emit::emit_std_prelude_extra(out, cir);
    let _ = write!(out, "{}", crate::stdlib_emit::stdlib_support_snippet(cir));
    for shape in &cir.shape_traits {
        emit_shape_trait(out, shape);
    }
}

/// Spec §15.4 — inject Show/Eq/Ord when the crate did not define them locally.
fn emit_std_trait_shims(out: &mut String, cir: &CirCrate) {
    let mut defined = std::collections::BTreeSet::new();
    for m in &cir.modules {
        for item in &m.items {
            if let CirItem::Trait(t) = item {
                defined.insert(t.name.as_str());
            }
        }
    }
    if !defined.contains("Show") {
        let _ = writeln!(out, "pub trait Show {{");
        let _ = writeln!(out, "    fn show(&self) -> String;");
        let _ = writeln!(out, "}}");
    }
    if !defined.contains("Eq") {
        // Method `equal` (not `eq`) avoids clashing with PartialEq::eq after the bridge.
        let _ = writeln!(out, "pub trait Eq {{");
        let _ = writeln!(out, "    fn equal(&self, other: &Self) -> bool;");
        let _ = writeln!(out, "}}");
    }
    if !defined.contains("Ord") {
        // Method `compare` (not `cmp`) avoids clashing with std::cmp::Ord::cmp.
        let _ = writeln!(out, "pub trait Ord {{");
        let _ = writeln!(out, "    fn compare(&self, other: &Self) -> i64;");
        let _ = writeln!(out, "}}");
    }
    if !defined.contains("Show") || !defined.contains("Eq") || !defined.contains("Ord") {
        let _ = writeln!(out);
    }
}

fn emit_module_items(
    out: &mut String,
    module: &CirModule,
    cir: &CirCrate,
    map: &mut EmitSourceMap,
    include_main: bool,
) {
    for item in &module.items {
        if let CirItem::Const {
            name,
            is_pub,
            ty,
            value,
            storage,
            span,
        } = item
        {
            emit_const(out, name, *is_pub, ty, value, *storage, *span, module, map);
        }
    }
    for item in &module.items {
        match item {
            CirItem::Const { .. } => {}
            CirItem::Struct(s) => emit_struct(out, s, map),
            CirItem::Enum(e) => emit_enum(out, e, map),
            CirItem::Alias {
                name,
                is_pub,
                ty,
                span,
            } => {
                map.record(out.len() as u32, *span);
                let vis = if *is_pub { "pub " } else { "" };
                let _ = writeln!(
                    out,
                    "{vis}type {name} = {};",
                    format_ty_in(ty, &module.path, &map.type_modules)
                );
            }
            CirItem::Function(f) => {
                if include_main || !f.is_main {
                    emit_function(out, f, &module.path, map, true, None, cir);
                }
            }
            CirItem::Trait(t) => emit_user_trait(out, t, map),
            CirItem::Impl(ib) => {
                let ty_name = qualify_type_name(&ib.ty_name, &module.path, &map.type_modules);
                if let Some(tn) = &ib.trait_name {
                    let args = format_ty_args_in(&ib.trait_args, &module.path, &map.type_modules);
                    let qtn = qualify_type_name(tn, &module.path, &map.type_modules);
                    let _ = writeln!(out, "impl {qtn}{args} for {ty_name} {{");
                } else {
                    let _ = writeln!(out, "impl {ty_name} {{");
                }
                // Trait impl methods must not carry `pub` (E0449).
                let allow_pub = ib.trait_name.is_none();
                for f in &ib.functions {
                    emit_function(
                        out,
                        f,
                        &module.path,
                        map,
                        allow_pub,
                        ib.trait_name.as_deref(),
                        cir,
                    );
                }
                let _ = writeln!(out, "}}");
                if let Some(tn) = &ib.trait_name {
                    emit_std_trait_rust_bridge(out, tn, &ty_name);
                }
            }
            CirItem::Extern(ext) => emit_extern_block(out, ext, map),
        }
    }
    let _ = cir;
}

#[allow(clippy::too_many_arguments)]
fn emit_const(
    out: &mut String,
    name: &str,
    is_pub: bool,
    ty: &CirTy,
    value: &CirExpr,
    storage: CirConstStorage,
    span: crisp_ast::Span,
    module: &CirModule,
    map: &mut EmitSourceMap,
) {
    map.record(out.len() as u32, span);
    let vis = if is_pub { "pub " } else { "" };
    match storage {
        CirConstStorage::RustConst => {
            let rust_ty = if matches!(ty, CirTy::Str) {
                "&str".to_string()
            } else {
                format_ty_in(ty, &module.path, &map.type_modules)
            };
            let _ = write!(out, "{vis}const {name}: {rust_ty} = ");
            if let CirExpr::Str { value, .. } = value {
                let _ = write!(out, "\"{}\"", escape_str(value));
            } else {
                emit_expr(out, value, &module.path, map);
            }
            let _ = writeln!(out, ";");
        }
        CirConstStorage::LazyLock => {
            let rust_ty = format_ty_in(ty, &module.path, &map.type_modules);
            let _ = write!(
                out,
                "{vis}static {name}: std::sync::LazyLock<{rust_ty}> = std::sync::LazyLock::new(|| "
            );
            emit_expr(out, value, &module.path, map);
            let _ = writeln!(out, ");");
        }
    }
}

fn emit_user_trait(out: &mut String, t: &crisp_cir::CirTrait, map: &mut EmitSourceMap) {
    map.record(out.len() as u32, t.span);
    let gens = format_ty_params(&t.generics);
    // Nested traits must be `pub` so `pub use child::*` and `crisp test` can see them (#102).
    let _ = writeln!(out, "pub trait {}{gens} {{", t.name);
    for m in &t.methods {
        let params: Vec<_> = m
            .params
            .iter()
            .map(|(n, ty)| {
                if n == "self" {
                    "&self".to_string()
                } else if matches!(t.name.as_str(), "Eq" | "Ord") {
                    format!("{n}: &Self")
                } else {
                    format!("{n}: {}", format_ty(ty))
                }
            })
            .collect();
        let ret = if matches!(m.ret, CirTy::Unit) {
            String::new()
        } else {
            format!(" -> {}", format_ty(&m.ret))
        };
        if let Some(body) = &m.default_body {
            let _ = write!(out, "    fn {}({}){} {{ ", m.name, params.join(", "), ret);
            emit_expr(out, body, "", map);
            let _ = writeln!(out, " }}");
        } else {
            let _ = writeln!(out, "    fn {}({}){};", m.name, params.join(", "), ret);
        }
    }
    let _ = writeln!(out, "}}");
}

/// Bridge Crisp Show/Eq/Ord impls to Rust Display / PartialEq+Eq / Ord (§15.4).
fn emit_std_trait_rust_bridge(out: &mut String, trait_name: &str, ty_name: &str) {
    match trait_name {
        "Show" => {
            let _ = writeln!(out, "impl std::fmt::Display for {ty_name} {{");
            let _ = writeln!(
                out,
                "    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {{"
            );
            let _ = writeln!(out, "        write!(f, \"{{}}\", Show::show(self))");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "}}");
        }
        "Eq" => {
            let _ = writeln!(out, "impl PartialEq for {ty_name} {{");
            let _ = writeln!(out, "    fn eq(&self, other: &Self) -> bool {{");
            let _ = writeln!(out, "        <{ty_name} as Eq>::equal(self, other)");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "}}");
            let _ = writeln!(out, "impl std::cmp::Eq for {ty_name} {{}}");
        }
        "Ord" => {
            let _ = writeln!(out, "impl std::cmp::Ord for {ty_name} {{");
            let _ = writeln!(
                out,
                "    fn cmp(&self, other: &Self) -> std::cmp::Ordering {{"
            );
            let _ = writeln!(
                out,
                "        match <{ty_name} as Ord>::compare(self, other) {{"
            );
            let _ = writeln!(out, "            n if n < 0 => std::cmp::Ordering::Less,");
            let _ = writeln!(out, "            0 => std::cmp::Ordering::Equal,");
            let _ = writeln!(out, "            _ => std::cmp::Ordering::Greater,");
            let _ = writeln!(out, "        }}");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "}}");
            let _ = writeln!(out, "impl PartialOrd for {ty_name} {{");
            let _ = writeln!(
                out,
                "    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {{"
            );
            let _ = writeln!(out, "        Some(std::cmp::Ord::cmp(self, other))");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "}}");
        }
        _ => {}
    }
}

fn emit_extern_block(out: &mut String, ext: &crisp_cir::CirExternBlock, map: &mut EmitSourceMap) {
    map.record(out.len() as u32, ext.span);
    let _ = writeln!(out, "extern \"{}\" {{", ext.abi);
    for f in &ext.functions {
        map.record(out.len() as u32, f.span);
        let params: Vec<_> = f.params.iter().map(format_extern_param).collect();
        let ret = if matches!(f.ret, CirTy::Unit) {
            String::new()
        } else {
            format!(" -> {}", format_extern_ty(&f.ret))
        };
        let _ = writeln!(out, "    fn {}({}){};", f.name, params.join(", "), ret);
    }
    let _ = writeln!(out, "}}");
}

fn emit_struct(out: &mut String, s: &CirStruct, map: &mut EmitSourceMap) {
    map.record(out.len() as u32, s.span);
    let vis = if s.is_pub { "pub " } else { "" };
    let gens = format_ty_params(&s.generics);
    if struct_fields_are_copy(s) {
        let _ = writeln!(out, "#[derive(Debug, Clone, Copy)]");
    } else {
        let _ = writeln!(out, "#[derive(Debug, Clone)]");
    }
    let _ = write!(out, "{vis}struct {}{gens} {{", s.name);
    for (i, f) in s.fields.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, ", ");
        }
        let _ = write!(out, "pub {}: {}", f.name, format_ty(&f.ty));
    }
    let _ = writeln!(out, "}}");
    if let Some(with_fn) = &s.with_fn {
        emit_with_fn(out, s, with_fn, map);
    }
}

fn cir_ty_is_copy(ty: &CirTy) -> bool {
    match ty {
        CirTy::Int
        | CirTy::UInt
        | CirTy::Float
        | CirTy::Bool
        | CirTy::Char
        | CirTy::Unit
        | CirTy::Never => true,
        CirTy::Tuple(ts) => ts.iter().all(cir_ty_is_copy),
        _ => false,
    }
}

fn struct_fields_are_copy(s: &CirStruct) -> bool {
    s.fields.iter().all(|f| cir_ty_is_copy(&f.ty))
}

fn emit_with_fn(out: &mut String, s: &CirStruct, with_fn: &CirWithFn, map: &mut EmitSourceMap) {
    map.record(out.len() as u32, with_fn.span);
    let _ = writeln!(out, "impl {} {{", s.name);
    let _ = write!(out, "    pub fn with(");
    for (i, name) in with_fn.fields.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, ", ");
        }
        let _ = write!(out, "{name}: Option<{}>", format_ty(&s.fields[i].ty));
    }
    let _ = writeln!(out, ") -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for (i, name) in with_fn.fields.iter().enumerate() {
        let default = with_fn.defaults[i]
            .as_ref()
            .map(emit_expr_inline)
            .unwrap_or_else(|| "Default::default()".into());
        let _ = writeln!(
            out,
            "            {name}: {name}.unwrap_or_else(|| {default}),"
        );
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
}

fn emit_enum(out: &mut String, e: &crisp_cir::CirEnum, map: &mut EmitSourceMap) {
    map.record(out.len() as u32, e.span);
    let vis = if e.is_pub { "pub " } else { "" };
    let _ = writeln!(out, "#[derive(Debug, Clone)]");
    let gens = if e.generics.is_empty() {
        String::new()
    } else {
        format!("<{}>", e.generics.join(", "))
    };
    let _ = writeln!(out, "{vis}enum {}{gens} {{", e.name);
    for v in &e.variants {
        emit_variant(out, v);
    }
    let _ = writeln!(out, "}}");
}

fn emit_variant(out: &mut String, v: &CirVariant) {
    if v.fields.is_empty() {
        let _ = writeln!(out, "    {},", v.name);
    } else {
        let tys: Vec<_> = v.fields.iter().map(format_ty).collect();
        let _ = writeln!(out, "    {}({}),", v.name, tys.join(", "));
    }
}

fn emit_shape_trait(out: &mut String, shape: &CirShapeTrait) {
    let gens = format_ty_params(&shape.generics);
    let _ = writeln!(out, "trait {}{gens} {{", shape.name);
    for (name, ty) in &shape.fields {
        let _ = writeln!(out, "    fn {name}(&self) -> {};", format_ty(ty));
    }
    for m in &shape.methods {
        let params: Vec<_> = m
            .params
            .iter()
            .map(|(n, t)| format!("{n}: {}", format_ty(t)))
            .collect();
        let _ = writeln!(
            out,
            "    fn {}({}) -> {};",
            m.name,
            params.join(", "),
            format_ty(&m.ret)
        );
    }
    let _ = writeln!(out, "}}");
    for imp in &shape.impls {
        let impl_gens = format_ty_params_bounded(&imp.ty_generics, "Clone");
        let args = format_ty_args(&imp.args);
        let ty = if imp.ty_generics.is_empty() {
            imp.ty_name.clone()
        } else {
            format!("{}<{}>", imp.ty_name, imp.ty_generics.join(", "))
        };
        let _ = writeln!(out, "impl{impl_gens} {}{args} for {ty} {{", shape.name);
        for (name, ty) in &shape.fields {
            let field_ty = subst_shape_field_ty(ty, &shape.generics, &imp.args);
            let body = shape_accessor_body(name, &field_ty);
            let _ = writeln!(
                out,
                "    fn {name}(&self) -> {} {{ {body} }}",
                format_ty(&field_ty)
            );
        }
        let _ = writeln!(out, "}}");
    }
    let _ = writeln!(out);
}

fn shape_accessor_body(name: &str, ty: &CirTy) -> String {
    match ty {
        CirTy::Int | CirTy::UInt | CirTy::Float | CirTy::Bool | CirTy::Char => {
            format!("self.{name}")
        }
        _ => format!("self.{name}.clone()"),
    }
}

fn emit_function(
    out: &mut String,
    f: &CirFunction,
    current_module: &str,
    map: &mut EmitSourceMap,
    allow_pub: bool,
    trait_impl: Option<&str>,
    cir: &CirCrate,
) {
    map.record(out.len() as u32, f.span);
    let vis = if allow_pub && f.is_pub { "pub " } else { "" };
    if f.is_main && f.is_async {
        let _ = writeln!(out, "#[tokio::main]");
    }
    let async_kw = if f.is_async { "async " } else { "" };
    let mut_names = index_assign_idents(&f.body);
    let saved = std::mem::replace(&mut map.index_mut_names, mut_names.clone());
    let sig = format_fn_sig(
        f,
        trait_impl,
        cir,
        current_module,
        &map.type_modules,
        &mut_names,
    );
    let _ = write!(out, "{vis}{async_kw}fn {}{sig} ", f.name);
    emit_block_body(out, &f.body, f.fallible, &f.ret, current_module, 0, map);
    let _ = writeln!(out);
    map.index_mut_names = saved;
}

fn format_fn_sig(
    f: &CirFunction,
    trait_impl: Option<&str>,
    cir: &CirCrate,
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
    mut_names: &HashSet<String>,
) -> String {
    let shape_names: std::collections::HashSet<&str> =
        cir.shape_traits.iter().map(|s| s.name.as_str()).collect();
    let mut type_params: Vec<String> = f
        .generics
        .iter()
        .map(|g| {
            let extras: Vec<String> = f
                .params
                .iter()
                .filter(|p| matches!(&p.ty, CirTy::Named { name, .. } if name == g))
                .flat_map(|p| p.extra_bounds.iter().cloned())
                .collect();
            format!(
                "{g}: Clone{}{}",
                extra_bounds_suffix(&extras),
                rust_ops_suffix(g, &f.op_bounds)
            )
        })
        .collect();
    let mut params = Vec::new();
    let mut shape_i = 0usize;
    for p in &f.params {
        if let CirTy::Named { name, args } = &p.ty
            && shape_names.contains(name.as_str())
            && p.name != "self"
        {
            let tp = format!("S{shape_i}");
            shape_i += 1;
            let bound = if args.is_empty() {
                name.clone()
            } else {
                format!(
                    "{name}<{}>",
                    args.iter()
                        .map(|a| format_ty_in(a, current_module, type_modules))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            };
            type_params.push(format!(
                "{tp}: {bound}{}",
                extra_bounds_suffix(&p.extra_bounds)
            ));
            params.push(format_param_with_ty(p, &tp, trait_impl));
        } else {
            params.push(format_param(
                p,
                trait_impl,
                current_module,
                type_modules,
                mut_names,
            ));
        }
    }
    let generics = if type_params.is_empty() {
        String::new()
    } else {
        format!("<{}>", type_params.join(", "))
    };
    if f.is_async {
        return format!("{generics}({})", params.join(", "));
    }
    let ret = format_ret(&f.ret, f.fallible, current_module, type_modules);
    format!("{generics}({}){}", params.join(", "), ret)
}

fn extra_bounds_suffix(bounds: &[String]) -> String {
    if bounds.is_empty() {
        String::new()
    } else {
        format!(" + {}", bounds.join(" + "))
    }
}

fn rust_ops_suffix(
    generic: &str,
    op_bounds: &std::collections::BTreeMap<String, Vec<String>>,
) -> String {
    let Some(ops) = op_bounds.get(generic) else {
        return String::new();
    };
    if ops.is_empty() {
        return String::new();
    }
    let mut extra = Vec::new();
    if ops.iter().any(|op| crisp_typeck::is_arith_bound(op)) {
        extra.push("Copy".to_string());
    }
    extra.extend(
        ops.iter()
            .map(|op| crisp_typeck::rust_op_bound(generic, op)),
    );
    extra_bounds_suffix(&extra)
}

fn format_extern_param(p: &CirParam) -> String {
    format!("{}: {}", p.name, format_extern_ty(&p.ty))
}

fn format_extern_ty(ty: &CirTy) -> String {
    match ty {
        CirTy::Int | CirTy::UInt => "i32".into(),
        CirTy::Float => "f32".into(),
        CirTy::Bool => "bool".into(),
        other => format_ty(other),
    }
}

fn format_param(
    p: &CirParam,
    trait_impl: Option<&str>,
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
    mut_names: &HashSet<String>,
) -> String {
    if p.name == "self" {
        if trait_impl.is_some() {
            return match p.mode {
                OwnershipMode::MutBorrow => "&mut self".into(),
                _ => "&self".into(),
            };
        }
        return match p.mode {
            OwnershipMode::Borrow => "&self".into(),
            OwnershipMode::MutBorrow => "&mut self".into(),
            OwnershipMode::Owned => "self".into(),
        };
    }
    if matches!(trait_impl, Some("Eq") | Some("Ord")) {
        return format!("{}: &Self", p.name);
    }
    if matches!(p.ty, CirTy::Fn { .. }) {
        return format!(
            "{}: {}",
            p.name,
            format_ty_in(&p.ty, current_module, type_modules)
        );
    }
    let lt = p
        .lifetime
        .as_ref()
        .map(|l| format!("{l} "))
        .unwrap_or_default();
    let ty = match p.mode {
        OwnershipMode::Borrow
            if p.ty.is_stringish() || matches!(p.ty, CirTy::Str | CirTy::Var(_)) =>
        {
            format!("&{lt}str")
        }
        OwnershipMode::Borrow => {
            format!("&{lt}{}", format_ty_in(&p.ty, current_module, type_modules))
        }
        OwnershipMode::MutBorrow => format!(
            "&{lt}mut {}",
            format_ty_in(&p.ty, current_module, type_modules)
        ),
        OwnershipMode::Owned => format_ty_in(&p.ty, current_module, type_modules),
    };
    let mut_kw = if matches!(p.mode, OwnershipMode::Owned) && mut_names.contains(&p.name) {
        "mut "
    } else {
        ""
    };
    format!("{mut_kw}{}: {ty}", p.name)
}

fn format_param_with_ty(p: &CirParam, ty_name: &str, _trait_impl: Option<&str>) -> String {
    if p.name == "self" {
        return match p.mode {
            OwnershipMode::Borrow => "&self".into(),
            OwnershipMode::MutBorrow => "&mut self".into(),
            OwnershipMode::Owned => "self".into(),
        };
    }
    let lt = p
        .lifetime
        .as_ref()
        .map(|l| format!("{l} "))
        .unwrap_or_default();
    let ty = match p.mode {
        OwnershipMode::Borrow => format!("&{lt}{ty_name}"),
        OwnershipMode::MutBorrow => format!("&{lt}mut {ty_name}"),
        OwnershipMode::Owned => ty_name.to_string(),
    };
    format!("{}: {ty}", p.name)
}

fn format_ret(
    ret: &CirTy,
    fallible: bool,
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
) -> String {
    if fallible {
        let inner = match ret {
            CirTy::Result { ok, .. } => format_ty_in(ok, current_module, type_modules),
            other => format_ty_in(other, current_module, type_modules),
        };
        format!(" -> Result<{inner}, CrispError>")
    } else if matches!(ret, CirTy::Unit) {
        String::new()
    } else {
        format!(" -> {}", format_ty_in(ret, current_module, type_modules))
    }
}

fn emit_block_body(
    out: &mut String,
    block: &CirBlock,
    fn_fallible: bool,
    ret: &CirTy,
    current_module: &str,
    indent: usize,
    map: &mut EmitSourceMap,
) {
    let _ = writeln!(out, "{{");
    for stmt in &block.stmts {
        emit_stmt(out, stmt, current_module, indent + 1, map);
    }
    if let Some(tail) = &block.tail {
        let pad = "    ".repeat(indent + 1);
        if matches!(tail.as_ref(), CirExpr::Throw { .. }) {
            let _ = write!(out, "{pad}");
            emit_throw_stmt(out, tail, current_module, map);
            let _ = writeln!(out);
        } else if matches!(tail.as_ref(), CirExpr::Return { .. }) {
            let _ = write!(out, "{pad}");
            emit_expr(out, tail, current_module, map);
            let _ = writeln!(out);
        } else if fn_fallible {
            let _ = write!(out, "{pad}Ok(");
            emit_expr(out, tail, current_module, map);
            let _ = writeln!(out, ")");
        } else if matches!(ret, CirTy::Unit) || tail_is_effect(tail) {
            let _ = write!(out, "{pad}");
            emit_expr(out, tail, current_module, map);
            let _ = writeln!(out, ";");
        } else {
            let _ = write!(out, "{pad}");
            emit_expr(out, tail, current_module, map);
            let _ = writeln!(out);
        }
    } else if fn_fallible {
        let pad = "    ".repeat(indent + 1);
        let _ = writeln!(out, "{pad}Ok(())");
    }
    let _ = write!(out, "}}");
}

fn emit_stmt(
    out: &mut String,
    stmt: &CirStmt,
    current_module: &str,
    indent: usize,
    map: &mut EmitSourceMap,
) {
    let pad = "    ".repeat(indent);
    match stmt {
        CirStmt::Let {
            name,
            mutable,
            value,
            span,
        } => {
            map.record(out.len() as u32, *span);
            let mut_kw = if *mutable
                || is_vec_new_expr(value)
                || cir_expr_is_vec(value)
                || map.index_mut_names.contains(name)
            {
                "mut "
            } else {
                ""
            };
            let _ = write!(out, "{pad}let {mut_kw}{name} = ");
            emit_expr(out, value, current_module, map);
            let _ = writeln!(out, ";");
        }
        CirStmt::Expr(e) => {
            let _ = write!(out, "{pad}");
            if matches!(e, CirExpr::Throw { .. }) {
                emit_throw_stmt(out, e, current_module, map);
            } else {
                emit_expr(out, e, current_module, map);
            }
            let _ = writeln!(out, ";");
        }
        CirStmt::Assign {
            target,
            value,
            span,
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{pad}{target} = ");
            emit_expr(out, value, current_module, map);
            let _ = writeln!(out, ";");
        }
    }
}

pub(crate) fn emit_expr(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    match expr {
        CirExpr::Unit { span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "()");
        }
        CirExpr::Int { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{value}");
        }
        CirExpr::UInt { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{value}u128");
        }
        CirExpr::Bool { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{value}");
        }
        CirExpr::Char { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{:?}", *value);
        }
        CirExpr::Float { value, span } => {
            map.record(out.len() as u32, *span);
            write_float_lit(out, *value);
        }
        CirExpr::Str { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "\"{}\".to_string()", escape_str(value));
        }
        CirExpr::Ident { name, span, .. } => {
            map.record(out.len() as u32, *span);
            if name.starts_with("__CRISP_RE_") {
                let _ = write!(out, "({name})");
            } else if name == "none" {
                let _ = write!(out, "None");
            } else {
                let _ = write!(out, "{name}");
            }
        }
        CirExpr::BinOp {
            op,
            left,
            right,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            if *op == CirBinOp::Concat {
                let _ = write!(out, "format!(\"{{}}{{}}\", ");
                emit_expr(out, left, current_module, map);
                let _ = write!(out, ", ");
                emit_expr(out, right, current_module, map);
                let _ = write!(out, ")");
            } else if *op == CirBinOp::Pow {
                // Crisp `float` is f64; suffix/cast so rustc does not see `{float}.powf` (E0689, #94).
                let _ = write!(out, "((");
                emit_expr(out, left, current_module, map);
                let _ = write!(out, ") as f64).powf((");
                emit_expr(out, right, current_module, map);
                let _ = write!(out, ") as f64)");
            } else if matches!(
                *op,
                CirBinOp::WrappingAdd | CirBinOp::WrappingSub | CirBinOp::WrappingMul
            ) {
                let (left_e, right_e, method) = match op {
                    CirBinOp::WrappingAdd => (left, right, "wrapping_add"),
                    CirBinOp::WrappingSub => (left, right, "wrapping_sub"),
                    CirBinOp::WrappingMul => (left, right, "wrapping_mul"),
                    _ => unreachable!(),
                };
                let _ = write!(out, "((");
                emit_expr(out, left_e, current_module, map);
                let _ = write!(out, ")).{method}((");
                emit_expr(out, right_e, current_module, map);
                let _ = write!(out, "))");
            } else if *op == CirBinOp::In {
                let coll = coll_expr_ty(right).and_then(|t| {
                    crate::coll_emit::coll_ty(t, &|x| {
                        format_ty_in(x, current_module, &map.type_modules)
                    })
                });
                if let Some(c) = coll
                    && let Some(t) = crate::coll_emit::coll_template("contains", 2, &c)
                {
                    let ops = [
                        (right.as_ref(), crisp_ownership::OwnershipMode::Borrow),
                        (left.as_ref(), crisp_ownership::OwnershipMode::Borrow),
                    ];
                    emit_coll_template(out, &t, &ops, current_module, map);
                } else if expr_is_vec_container(right) {
                    emit_vec_receiver(out, right, current_module, map);
                    let _ = write!(out, ".iter().any(|e| e == &(");
                    emit_expr(out, left, current_module, map);
                    let _ = write!(out, "))");
                } else {
                    emit_str_receiver(out, right, current_module, map);
                    let _ = write!(out, ".contains(");
                    emit_call_arg(
                        out,
                        left,
                        crisp_ownership::OwnershipMode::Borrow,
                        current_module,
                        map,
                    );
                    let _ = write!(out, ")");
                }
            } else {
                emit_binop_operand(out, left, *op, false, current_module, map);
                let _ = write!(out, " {} ", binop_rust(*op));
                emit_binop_operand(out, right, *op, true, current_module, map);
            }
        }
        CirExpr::Unary {
            op,
            expr: inner,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            if matches!(op, CirUnaryOp::Deref)
                && crate::stdlib_emit::regex_static_ident(inner).is_some()
            {
                let _ = write!(out, "(");
                emit_expr(out, inner, current_module, map);
                let _ = write!(out, ")");
            } else {
                let op_s = match op {
                    CirUnaryOp::Neg => "-",
                    CirUnaryOp::Not | CirUnaryOp::BitNot => "!",
                    CirUnaryOp::Deref => "*",
                };
                let _ = write!(out, "{op_s}");
                emit_unary_operand(out, inner, current_module, map);
            }
        }
        CirExpr::Cast {
            expr: inner,
            ty,
            span,
        } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, inner, current_module, map);
            match ty {
                CirTy::Float => {
                    let _ = write!(out, " as f64");
                }
                CirTy::Int | CirTy::UInt => {
                    let _ = write!(out, " as i64");
                }
                CirTy::Named { name, args } if args.is_empty() => {
                    if matches!(
                        name.as_str(),
                        "u8" | "u16"
                            | "u32"
                            | "u64"
                            | "u128"
                            | "i8"
                            | "i16"
                            | "i32"
                            | "i64"
                            | "i128"
                    ) {
                        let _ = write!(out, " as {name}");
                    }
                }
                _ => {}
            }
        }
        CirExpr::Call {
            callee,
            module: callee_module,
            args,
            fallible,
            propagate_error,
            is_extern,
            ty,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            emit_call_expr(
                out,
                callee,
                callee_module,
                args,
                ty,
                *fallible,
                *propagate_error,
                *is_extern,
                current_module,
                map,
            );
        }
        CirExpr::ObjectLit { fields, span, .. } => {
            map.record(out.len() as u32, *span);
            emit_json_object(out, fields, current_module, map);
        }
        CirExpr::StructLit {
            name,
            fields,
            all_fields,
            use_with,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            if *use_with {
                let qname = qualify_type_name(name, current_module, &map.type_modules);
                let _ = write!(out, "{qname}::with(");
                let provided: std::collections::BTreeMap<_, _> = fields.iter().cloned().collect();
                for (i, fname) in all_fields.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    if let Some(val) = provided.get(fname) {
                        let _ = write!(out, "Some(");
                        emit_expr(out, val, current_module, map);
                        let _ = write!(out, ")");
                    } else {
                        let _ = write!(out, "None");
                    }
                }
                let _ = write!(out, ")");
            } else {
                let qname = qualify_type_name(name, current_module, &map.type_modules);
                let _ = write!(out, "{qname} {{ ");
                for (i, (fname, val)) in fields.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    let _ = write!(out, "{fname}: ");
                    emit_expr(out, val, current_module, map);
                }
                let _ = write!(out, " }}");
            }
        }
        CirExpr::Throw { payload, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "return Err(");
            emit_throw(out, payload, map);
            let _ = write!(out, ")");
        }
        CirExpr::Try { expr, span } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, expr, current_module, map);
            let _ = write!(out, "?");
        }
        CirExpr::Catch {
            expr, arms, span, ..
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "match ");
            emit_expr(out, expr, current_module, map);
            let _ = write!(out, " {{ Ok(v) => v,");
            for arm in arms {
                emit_catch_arm(out, arm, current_module, map);
            }
            let _ = write!(out, " }}");
        }
        CirExpr::Field {
            base, field, span, ..
        } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, base, current_module, map);
            let _ = write!(out, ".{field}");
        }
        CirExpr::EnumVariant {
            ty_name,
            variant,
            args,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            let qname = qualify_type_name(ty_name, current_module, &map.type_modules);
            let _ = write!(out, "{qname}::{variant}");
            if !args.is_empty() {
                let _ = write!(out, "(");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_expr(out, arg, current_module, map);
                }
                let _ = write!(out, ")");
            }
        }
        CirExpr::AssocCall {
            ty_name,
            method,
            args,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            let qname = qualify_type_name(ty_name, current_module, &map.type_modules);
            let _ = write!(out, "{qname}::{method}(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                emit_expr(out, arg, current_module, map);
            }
            let _ = write!(out, ")");
        }
        CirExpr::MethodCall {
            receiver,
            method,
            args,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, receiver, current_module, map);
            let _ = write!(out, ".{method}(");
            // Eq.equal / Ord.compare take `&Self`; auto-borrow args.
            let borrow_args = matches!(method.as_str(), "equal" | "compare");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                if borrow_args && !matches!(arg, CirExpr::Borrow { .. }) {
                    let _ = write!(out, "&");
                }
                emit_expr(out, arg, current_module, map);
            }
            let _ = write!(out, ")");
        }
        CirExpr::Format { parts, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "format!(\"");
            let mut args = Vec::new();
            for p in parts {
                match p {
                    crisp_cir::CirFormatPart::Lit(l) => {
                        let _ = write!(out, "{}", escape_format_lit(l));
                    }
                    crisp_cir::CirFormatPart::Expr(e) => {
                        let _ = write!(out, "{{}}");
                        args.push(e);
                    }
                }
            }
            let _ = write!(out, "\"");
            for e in args {
                let _ = write!(out, ", ");
                emit_expr(out, e, current_module, map);
            }
            let _ = write!(out, ")");
        }
        CirExpr::Clone { expr, span } => {
            map.record(out.len() as u32, *span);
            if let Some(name) = crate::stdlib_emit::regex_static_ident(expr) {
                let _ = write!(out, "({name}).clone()");
            } else {
                emit_expr(out, expr, current_module, map);
                let _ = write!(out, ".clone()");
            }
        }
        CirExpr::Borrow {
            expr,
            mutable,
            span,
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "&");
            if *mutable {
                let _ = write!(out, "mut ");
            }
            emit_expr(out, expr, current_module, map);
        }
        CirExpr::Print { arg, debug, span } => {
            map.record(out.len() as u32, *span);
            let fmt = if *debug { "{:?}" } else { "{}" };
            let _ = write!(out, "println!(\"{fmt}\", ");
            emit_expr(out, arg, current_module, map);
            let _ = write!(out, ")");
        }
        CirExpr::If {
            cond,
            then_branch,
            else_branch,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "if ");
            emit_expr(out, cond, current_module, map);
            let _ = write!(out, " {{ ");
            emit_expr(out, then_branch, current_module, map);
            if let Some(e) = else_branch {
                let _ = write!(out, " }} else {{ ");
                emit_expr(out, e, current_module, map);
            }
            let _ = write!(out, " }}");
        }
        CirExpr::Match {
            scrutinee,
            arms,
            span,
            ..
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "match ");
            if arms.iter().any(|a| matches!(a.pat, CirPat::Str { .. })) {
                // Crisp `str` may be `String` or `&str`; `str::as_str` is unstable (E0658).
                let _ = write!(out, "::std::convert::AsRef::<str>::as_ref(&(");
                emit_expr(out, scrutinee, current_module, map);
                let _ = write!(out, "))");
            } else {
                emit_expr(out, scrutinee, current_module, map);
            }
            let _ = write!(out, " {{");
            for arm in arms {
                emit_match_arm(out, arm, current_module, map);
            }
            let _ = write!(out, " }}");
        }
        CirExpr::While { cond, body, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "while ");
            emit_expr(out, cond, current_module, map);
            let _ = write!(out, " ");
            emit_expr_block(out, body, current_module, map);
        }
        CirExpr::For {
            pat,
            iter,
            body,
            elem_ty,
            span,
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "for ");
            emit_pat(out, pat, current_module, map);
            let _ = write!(out, " in (");
            emit_expr(out, iter, current_module, map);
            if cir_ty_is_copy(elem_ty) {
                let _ = write!(out, ").iter().copied() ");
            } else {
                let _ = write!(out, ").iter().cloned() ");
            }
            emit_expr_block(out, body, current_module, map);
        }
        CirExpr::Array { elems, ty, span } => {
            map.record(out.len() as u32, *span);
            if cir_ty_is_json(ty) {
                emit_json_array(out, elems, current_module, map);
            } else if matches!(ty, CirTy::Array { .. }) {
                // Fixed `[T; N]` (#167).
                let _ = write!(out, "[");
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_expr(out, e, current_module, map);
                }
                let _ = write!(out, "]");
            } else if elems.is_empty() {
                let _ = write!(
                    out,
                    "Vec::<{}>::new()",
                    vec_elem_rust(ty, current_module, map)
                );
            } else {
                let _ = write!(out, "vec![");
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_expr(out, e, current_module, map);
                }
                let _ = write!(out, "]");
            }
        }
        CirExpr::Index {
            base,
            index,
            ty,
            span,
        } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, base, current_module, map);
            let _ = write!(out, "[(");
            emit_expr(out, index, current_module, map);
            let _ = write!(out, ") as usize]");
            if !cir_ty_is_copy(ty) {
                let _ = write!(out, ".clone()");
            }
        }
        CirExpr::Slice {
            base,
            lo,
            hi,
            ty,
            span,
        } => {
            map.record(out.len() as u32, *span);
            if cir_ty_is_vec(ty) {
                let _ = write!(out, "({{ let __v = &(");
                emit_expr(out, base, current_module, map);
                let _ = write!(out, "); let __n = __v.len(); let __lo = ");
                match lo {
                    Some(lo) => {
                        let _ = write!(out, "(");
                        emit_expr(out, lo, current_module, map);
                        let _ = write!(out, ") as usize");
                    }
                    None => {
                        let _ = write!(out, "0usize");
                    }
                }
                let _ = write!(out, "; let __hi = ");
                match hi {
                    Some(hi) => {
                        let _ = write!(out, "(");
                        emit_expr(out, hi, current_module, map);
                        let _ = write!(out, ") as usize");
                    }
                    None => {
                        let _ = write!(out, "__n");
                    }
                }
                let _ = write!(
                    out,
                    "; if __lo > __hi || __hi > __n {{ panic!(\"slice bounds\"); }} __v[__lo..__hi].to_vec() }})"
                );
            } else {
                let _ = write!(out, "({{ let __s = ");
                emit_str_expr(out, base, current_module, map);
                let _ = write!(out, "; let __len = __s.chars().count() as i64; let __lo = ");
                match lo {
                    Some(lo) => emit_expr(out, lo, current_module, map),
                    None => {
                        let _ = write!(out, "0");
                    }
                }
                let _ = write!(out, "; let __hi = ");
                match hi {
                    Some(hi) => emit_expr(out, hi, current_module, map),
                    None => {
                        let _ = write!(out, "__len");
                    }
                }
                let _ = write!(
                    out,
                    "; if __lo < 0 || __hi < 0 || __lo > __hi || __hi > __len {{ return Err(CrispError::Thrown(\"str slice bounds\".into())); }} __crisp_char_slice(&__s, __lo, __hi) }})"
                );
            }
        }
        CirExpr::IndexAssign {
            base,
            index,
            value,
            span,
        } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, base, current_module, map);
            let _ = write!(out, "[(");
            emit_expr(out, index, current_module, map);
            let _ = write!(out, ") as usize] = ");
            emit_expr(out, value, current_module, map);
            if matches!(
                value.as_ref(),
                CirExpr::Ident { .. } | CirExpr::Borrow { .. }
            ) {
                let _ = write!(out, ".clone()");
            }
        }
        CirExpr::Loop { body, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "loop ");
            emit_expr_block(out, body, current_module, map);
        }
        CirExpr::Break { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "break");
            if let Some(v) = value {
                let _ = write!(out, " ");
                emit_expr(out, v, current_module, map);
            }
        }
        CirExpr::Continue { span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "continue");
        }
        CirExpr::Return {
            value,
            wrap_ok,
            span,
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "return");
            if *wrap_ok {
                if let Some(v) = value {
                    let _ = write!(out, " Ok(");
                    emit_expr(out, v, current_module, map);
                    let _ = write!(out, ")");
                } else {
                    let _ = write!(out, " Ok(())");
                }
            } else if let Some(v) = value {
                let _ = write!(out, " ");
                emit_expr(out, v, current_module, map);
            }
        }
        CirExpr::Unsafe { body, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "unsafe ");
            emit_expr_block(out, body, current_module, map);
        }
        CirExpr::Async { body, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "async ");
            emit_expr(out, body, current_module, map);
        }
        CirExpr::Await { expr, span, .. } => {
            map.record(out.len() as u32, *span);
            emit_expr(out, expr, current_module, map);
            let _ = write!(out, ".await");
        }
        CirExpr::Spawn { expr, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "tokio::spawn(");
            emit_expr(out, expr, current_module, map);
            let _ = write!(out, ")");
        }
        CirExpr::Lambda {
            params, body, span, ..
        } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "move |{}| ", params.join(", "));
            emit_expr(out, body, current_module, map);
        }
        CirExpr::Apply {
            func, args, span, ..
        } => {
            map.record(out.len() as u32, *span);
            let wrap = !matches!(
                func.as_ref(),
                CirExpr::Ident { .. } | CirExpr::Lambda { .. }
            );
            if wrap {
                let _ = write!(out, "(");
            }
            emit_expr(out, func, current_module, map);
            if wrap {
                let _ = write!(out, ")");
            }
            let _ = write!(out, "(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                emit_expr(out, arg, current_module, map);
            }
            let _ = write!(out, ")");
        }
        CirExpr::Block(b) => {
            emit_expr_block(out, &CirExpr::Block(b.clone()), current_module, map);
        }
    }
}

fn emit_expr_block(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    if let CirExpr::Block(block) = expr {
        if let Some(tail) = &block.tail {
            let _ = write!(out, "{{ ");
            for stmt in &block.stmts {
                emit_stmt(out, stmt, current_module, 1, map);
            }
            emit_expr(out, tail, current_module, map);
            let _ = write!(out, " }}");
            return;
        }
        if block.stmts.len() == 1
            && let CirStmt::Expr(inner) = &block.stmts[0]
        {
            let _ = write!(out, "{{ ");
            emit_expr(out, inner, current_module, map);
            let _ = write!(out, " }}");
            return;
        }
        emit_block_body(out, block, false, &CirTy::Unit, current_module, 0, map);
        return;
    }
    emit_expr(out, expr, current_module, map);
}

fn is_vec_new_expr(expr: &CirExpr) -> bool {
    matches!(expr, CirExpr::Array { .. })
        || matches!(
            expr,
            CirExpr::Call {
                callee,
                module,
                ..
            } if callee == "new" && module.starts_with("std.vec")
        )
}

fn cir_ty_is_vec(ty: &CirTy) -> bool {
    match ty {
        CirTy::Named { name, .. } if name == "vec" => true,
        CirTy::Ref { inner, .. } => cir_ty_is_vec(inner),
        _ => false,
    }
}

fn cir_ty_is_json(ty: &CirTy) -> bool {
    matches!(
        ty,
        CirTy::Named { name, args }
            if args.is_empty() && (name == "serde_json::Value" || name == "json")
    )
}

fn emit_json_null_or_expr(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    match expr {
        CirExpr::Ident { name, .. } if name == "none" => {
            let _ = write!(out, "null");
        }
        CirExpr::ObjectLit { fields, .. } => {
            emit_json_object(out, fields, current_module, map);
        }
        CirExpr::Array { elems, ty, .. } if cir_ty_is_json(ty) => {
            emit_json_array(out, elems, current_module, map);
        }
        other => emit_expr(out, other, current_module, map),
    }
}

fn emit_json_object(
    out: &mut String,
    fields: &[(String, CirExpr)],
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    let _ = write!(out, "serde_json::json!({{");
    for (i, (name, val)) in fields.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, ", ");
        }
        let _ = write!(out, "\"{}\": ", escape_str(name));
        emit_json_null_or_expr(out, val, current_module, map);
    }
    let _ = write!(out, "}})");
}

fn emit_json_array(
    out: &mut String,
    elems: &[CirExpr],
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    let _ = write!(out, "serde_json::json!([");
    for (i, e) in elems.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, ", ");
        }
        emit_json_null_or_expr(out, e, current_module, map);
    }
    let _ = write!(out, "])");
}

fn cir_expr_is_vec(expr: &CirExpr) -> bool {
    match expr {
        CirExpr::Ident { ty, .. }
        | CirExpr::Call { ty, .. }
        | CirExpr::Array { ty, .. }
        | CirExpr::Slice { ty, .. } => cir_ty_is_vec(ty),
        CirExpr::Clone { expr, .. } | CirExpr::Borrow { expr, .. } => cir_expr_is_vec(expr),
        _ => false,
    }
}

fn index_assign_idents(block: &CirBlock) -> HashSet<String> {
    let mut names = HashSet::new();
    walk_block_index_assign(block, &mut names);
    names
}

fn walk_block_index_assign(block: &CirBlock, names: &mut HashSet<String>) {
    for s in &block.stmts {
        match s {
            CirStmt::Let { value, .. } | CirStmt::Assign { value, .. } => {
                walk_expr_index_assign(value, names);
            }
            CirStmt::Expr(e) => walk_expr_index_assign(e, names),
        }
    }
    if let Some(t) = &block.tail {
        walk_expr_index_assign(t, names);
    }
}

fn walk_expr_index_assign(expr: &CirExpr, names: &mut HashSet<String>) {
    if let CirExpr::IndexAssign { base, .. } = expr
        && let CirExpr::Ident { name, .. } = base.as_ref()
    {
        names.insert(name.clone());
    }
    match expr {
        CirExpr::BinOp { left, right, .. } => {
            walk_expr_index_assign(left, names);
            walk_expr_index_assign(right, names);
        }
        CirExpr::Unary { expr, .. }
        | CirExpr::Cast { expr, .. }
        | CirExpr::Throw { payload: expr, .. }
        | CirExpr::Try { expr, .. }
        | CirExpr::Clone { expr, .. }
        | CirExpr::Borrow { expr, .. }
        | CirExpr::Field { base: expr, .. }
        | CirExpr::Print { arg: expr, .. }
        | CirExpr::Await { expr, .. }
        | CirExpr::Spawn { expr, .. }
        | CirExpr::Lambda { body: expr, .. }
        | CirExpr::Async { body: expr, .. }
        | CirExpr::Unsafe { body: expr, .. }
        | CirExpr::Loop { body: expr, .. } => walk_expr_index_assign(expr, names),
        CirExpr::Call { callee, args, .. } => {
            // `insert` / `remove` on a local `set` / `map` need `let mut` (#180).
            if matches!(callee.as_str(), "insert" | "remove")
                && let Some(first) = args.first()
            {
                let inner = match &first.expr {
                    CirExpr::Borrow { expr, .. } => expr.as_ref(),
                    other => other,
                };
                if let CirExpr::Ident { name, ty, .. } = inner
                    && crate::coll_emit::coll_ty(ty, &format_ty).is_some()
                {
                    names.insert(name.clone());
                }
            }
            for a in args {
                walk_expr_index_assign(&a.expr, names);
            }
        }
        CirExpr::StructLit { fields, .. } | CirExpr::ObjectLit { fields, .. } => {
            for (_, e) in fields {
                walk_expr_index_assign(e, names);
            }
        }
        CirExpr::Catch { expr, arms, .. } => {
            walk_expr_index_assign(expr, names);
            for a in arms {
                walk_expr_index_assign(&a.body, names);
            }
        }
        CirExpr::EnumVariant { args, .. } | CirExpr::AssocCall { args, .. } => {
            for a in args {
                walk_expr_index_assign(a, names);
            }
        }
        CirExpr::MethodCall { receiver, args, .. } => {
            walk_expr_index_assign(receiver, names);
            for a in args {
                walk_expr_index_assign(a, names);
            }
        }
        CirExpr::Format { parts, .. } => {
            for p in parts {
                if let crisp_cir::CirFormatPart::Expr(e) = p {
                    walk_expr_index_assign(e, names);
                }
            }
        }
        CirExpr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            walk_expr_index_assign(cond, names);
            walk_expr_index_assign(then_branch, names);
            if let Some(e) = else_branch {
                walk_expr_index_assign(e, names);
            }
        }
        CirExpr::Match {
            scrutinee, arms, ..
        } => {
            walk_expr_index_assign(scrutinee, names);
            for a in arms {
                if let Some(g) = &a.guard {
                    walk_expr_index_assign(g, names);
                }
                walk_expr_index_assign(&a.body, names);
            }
        }
        CirExpr::For { iter, body, .. } => {
            walk_expr_index_assign(iter, names);
            walk_expr_index_assign(body, names);
        }
        CirExpr::Array { elems, .. } => {
            for e in elems {
                walk_expr_index_assign(e, names);
            }
        }
        CirExpr::Index { base, index, .. } | CirExpr::IndexAssign { base, index, .. } => {
            walk_expr_index_assign(base, names);
            walk_expr_index_assign(index, names);
            if let CirExpr::IndexAssign { value, .. } = expr {
                walk_expr_index_assign(value, names);
            }
        }
        CirExpr::Slice { base, lo, hi, .. } => {
            walk_expr_index_assign(base, names);
            if let Some(lo) = lo {
                walk_expr_index_assign(lo, names);
            }
            if let Some(hi) = hi {
                walk_expr_index_assign(hi, names);
            }
        }
        CirExpr::While { cond, body, .. } => {
            walk_expr_index_assign(cond, names);
            walk_expr_index_assign(body, names);
        }
        CirExpr::Break { value, .. } | CirExpr::Return { value, .. } => {
            if let Some(v) = value {
                walk_expr_index_assign(v, names);
            }
        }
        CirExpr::Block(b) => walk_block_index_assign(b, names),
        CirExpr::Apply { func, args, .. } => {
            walk_expr_index_assign(func, names);
            for a in args {
                walk_expr_index_assign(a, names);
            }
        }
        CirExpr::Unit { .. }
        | CirExpr::Int { .. }
        | CirExpr::UInt { .. }
        | CirExpr::Float { .. }
        | CirExpr::Str { .. }
        | CirExpr::Bool { .. }
        | CirExpr::Char { .. }
        | CirExpr::Ident { .. }
        | CirExpr::Continue { .. } => {}
    }
}

fn emit_vec_receiver(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    match expr {
        CirExpr::Borrow { expr: inner, .. } => emit_vec_receiver(out, inner, current_module, map),
        CirExpr::Ident { name, span, .. } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{name}");
        }
        _ => emit_expr(out, expr, current_module, map),
    }
}

fn emit_mut_vec_receiver(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    match expr {
        CirExpr::Borrow {
            expr: inner,
            mutable: true,
            ..
        } => emit_mut_vec_receiver(out, inner, current_module, map),
        CirExpr::Borrow { expr: inner, .. } => {
            let _ = write!(out, "&mut *");
            emit_vec_receiver(out, inner, current_module, map);
        }
        CirExpr::Ident { name, span, .. } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "{name}");
        }
        _ => emit_expr(out, expr, current_module, map),
    }
}

fn emit_str_receiver(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    match expr {
        CirExpr::Borrow { expr: inner, .. } => emit_str_receiver(out, inner, current_module, map),
        _ => emit_str_expr(out, expr, current_module, map),
    }
}

fn emit_str_expr(out: &mut String, expr: &CirExpr, current_module: &str, map: &mut EmitSourceMap) {
    match expr {
        CirExpr::Str { value, span } => {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "\"{}\"", escape_str(value));
        }
        _ => {
            let _ = write!(out, "::std::convert::AsRef::<str>::as_ref(&(");
            emit_expr(out, expr, current_module, map);
            let _ = write!(out, "))");
        }
    }
}

fn cir_expr_value_ty(expr: &CirExpr) -> Option<&CirTy> {
    match expr {
        CirExpr::Ident { ty, .. }
        | CirExpr::BinOp { ty, .. }
        | CirExpr::Call { ty, .. }
        | CirExpr::Field { ty, .. }
        | CirExpr::MethodCall { ty, .. }
        | CirExpr::AssocCall { ty, .. }
        | CirExpr::If { ty, .. }
        | CirExpr::Match { ty, .. } => Some(ty),
        CirExpr::Clone { expr, .. } => cir_expr_value_ty(expr),
        CirExpr::Borrow { expr, .. } => cir_expr_value_ty(expr),
        _ => None,
    }
}

fn expr_is_vec_container(expr: &CirExpr) -> bool {
    cir_expr_value_ty(expr).is_some_and(cir_ty_is_vec)
}

fn cir_call_first_arg_is_vec(args: &[crisp_cir::CirCallArg]) -> bool {
    args.first()
        .map(|a| expr_is_vec_container(&a.expr))
        .unwrap_or(false)
}

/// Value type of a `set` / `map` receiver, including `xs[i]` and `match` results (#180).
fn coll_expr_ty(expr: &CirExpr) -> Option<&CirTy> {
    match expr {
        CirExpr::Index { ty, .. } => Some(ty),
        CirExpr::Clone { expr, .. } | CirExpr::Borrow { expr, .. } => coll_expr_ty(expr),
        other => cir_expr_value_ty(other),
    }
}

/// Fill a `set` / `map` template (#180); `ops[0]` is the receiver.
fn emit_coll_template(
    out: &mut String,
    template: &str,
    ops: &[(&CirExpr, crisp_ownership::OwnershipMode)],
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    use crate::coll_emit::Piece;
    for piece in crate::coll_emit::pieces(template) {
        match piece {
            Piece::Lit(s) => out.push_str(&s),
            Piece::Recv => emit_vec_receiver(out, ops[0].0, current_module, map),
            Piece::MutRecv => emit_mut_vec_receiver(out, ops[0].0, current_module, map),
            Piece::Arg(i) => {
                let e = match ops[i].0 {
                    CirExpr::Borrow { expr, .. } => expr.as_ref(),
                    other => other,
                };
                if let CirExpr::Str { value, span } = e {
                    map.record(out.len() as u32, *span);
                    let _ = write!(out, "\"{}\"", escape_str(value));
                } else {
                    emit_expr(out, e, current_module, map);
                }
            }
            Piece::OwnedArg(i) => emit_call_arg(out, ops[i].0, ops[i].1, current_module, map),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_call_expr(
    out: &mut String,
    callee: &str,
    callee_module: &str,
    args: &[crisp_cir::CirCallArg],
    ty: &CirTy,
    fallible: bool,
    propagate_error: bool,
    is_extern: bool,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    if callee == "some" && args.len() == 1 {
        // some(x) stores an owned payload: drop borrows and turn &str into String.
        let inner = match ty {
            CirTy::Option(inner) => Some(inner.as_ref()),
            _ => None,
        };
        let arg = match &args[0].expr {
            CirExpr::Borrow { expr, .. } => expr.as_ref(),
            other => other,
        };
        let _ = write!(out, "Some(");
        if matches!(inner, Some(CirTy::Str)) {
            let _ = write!(out, "(");
            emit_expr(out, arg, current_module, map);
            let _ = write!(out, ").to_string()");
        } else if inner.is_some_and(|t| !matches!(t, CirTy::Ref { .. })) {
            let _ = write!(out, "(");
            emit_expr(out, arg, current_module, map);
            let _ = write!(out, ").clone()");
        } else {
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
        }
        let _ = write!(out, ")");
        return;
    }
    if callee == "none" && args.is_empty() {
        let _ = write!(out, "None");
        return;
    }
    if !is_extern && callee_module.starts_with("std.") {
        let fmt = |x: &CirTy| format_ty_in(x, current_module, &map.type_modules);
        let coll = if crate::coll_emit::COLL_CTORS.contains(&callee) {
            crate::coll_emit::coll_ty(ty, &fmt)
        } else if crate::coll_emit::COLL_OPS.contains(&callee) {
            args.first()
                .and_then(|a| coll_expr_ty(&a.expr))
                .and_then(|t| crate::coll_emit::coll_ty(t, &fmt))
        } else {
            None
        };
        if let Some(c) = coll
            && let Some(t) = crate::coll_emit::coll_template(callee, args.len(), &c)
        {
            let ops: Vec<(&CirExpr, crisp_ownership::OwnershipMode)> =
                args.iter().map(|a| (&a.expr, a.mode)).collect();
            emit_coll_template(out, &t, &ops, current_module, map);
            return;
        }
    }
    if is_extern {
        let _ = write!(out, "{callee}(");
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            emit_expr(out, &arg.expr, current_module, map);
            let _ = write!(out, " as i32");
        }
        let _ = write!(out, ") as i64");
        return;
    }
    if let Some(path) = std_rust_path(callee_module, callee) {
        if path.starts_with("__crisp_") {
            let pv = map.package_version.clone();
            if crate::stdlib_emit::try_emit_stdlib_call(out, path, args, current_module, map, &pv) {
                return;
            }
        }
        match path {
            "Vec::new" => {
                let _ = write!(
                    out,
                    "Vec::<{}>::new()",
                    vec_elem_rust(ty, current_module, map)
                );
            }
            "Vec::push" if args.len() >= 2 => {
                emit_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".push(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "Vec::len" if !args.is_empty() => {
                emit_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".len() as i64");
            }
            "__crisp_starts_with" if args.len() >= 2 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".starts_with(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "__crisp_ends_with" if args.len() >= 2 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".ends_with(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "__crisp_contains" if args.len() >= 2 => {
                if cir_call_first_arg_is_vec(args) {
                    emit_vec_receiver(out, &args[0].expr, current_module, map);
                    let _ = write!(out, ".iter().any(|e| e == &(");
                    emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                    let _ = write!(out, "))");
                } else {
                    emit_str_receiver(out, &args[0].expr, current_module, map);
                    let _ = write!(out, ".contains(");
                    emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                    let _ = write!(out, ")");
                }
            }
            "__crisp_find" if args.len() >= 2 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".find(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ").map(|i| i as i64)");
            }
            "__crisp_replace" if args.len() >= 3 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".replace(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ", ");
                emit_call_arg(out, &args[2].expr, args[2].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "__crisp_trim" if !args.is_empty() => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".trim().to_string()");
            }
            "__crisp_split" if args.len() >= 2 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".split(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ").map(|s| s.to_string()).collect::<Vec<_>>()");
            }
            "__crisp_split_whitespace" if !args.is_empty() => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(
                    out,
                    ".split_whitespace().map(|s| s.to_string()).collect::<Vec<_>>()"
                );
            }
            "__crisp_lines" if !args.is_empty() => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".lines().map(|s| s.to_string()).collect::<Vec<_>>()");
            }
            "__crisp_to_lower" if !args.is_empty() => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".to_ascii_lowercase()");
            }
            "__crisp_to_upper" if !args.is_empty() => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".to_ascii_uppercase()");
            }
            "__crisp_eq_ignore_case" if args.len() >= 2 => {
                emit_str_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".eq_ignore_ascii_case(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "__crisp_join" if args.len() >= 2 => {
                emit_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".join(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ")");
            }
            "__crisp_sort" if !args.is_empty() => {
                emit_mut_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".sort()");
            }
            "__crisp_dedup" if !args.is_empty() => {
                emit_mut_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".dedup()");
            }
            "__crisp_windows" if args.len() >= 2 => {
                emit_vec_receiver(out, &args[0].expr, current_module, map);
                let _ = write!(out, ".windows((");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ") as usize).map(|w| w.to_vec()).collect::<Vec<_>>()");
            }
            "__crisp_hex" if args.len() >= 2 => {
                let _ = write!(out, "format!(\"{{:0width$x}}\", (");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ") as u128, width = (");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ") as usize)");
            }
            "tokio::time::sleep" if !args.is_empty() => {
                let _ = write!(
                    out,
                    "tokio::time::sleep(tokio::time::Duration::from_millis("
                );
                emit_expr(out, &args[0].expr, current_module, map);
                let _ = write!(out, "))");
            }
            "std::net::parse_ip" if !args.is_empty() => {
                let _ = write!(out, "({{ match ");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(
                    out,
                    ".parse::<std::net::IpAddr>() {{ Ok(a) => a.to_string(), Err(_) => \"invalid\".to_string() }} }})"
                );
            }
            "std::env::var" if !args.is_empty() => {
                let _ = write!(out, "std::env::var(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ")");
                emit_rust_result_absorb(out, fallible, propagate_error);
                return;
            }
            "std::env::var_or" if args.len() >= 2 => {
                let _ = write!(out, "({{ match std::env::var(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ") {{ Ok(v) => v, Err(_) => (");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ").to_string() }} }})");
            }
            "std::env::current_dir" => {
                let _ = write!(
                    out,
                    "std::env::current_dir().map(|p| p.display().to_string())"
                );
                emit_rust_result_absorb(out, fallible, propagate_error);
                return;
            }
            "std::path::Path::join" if args.len() >= 2 => {
                let _ = write!(out, "std::path::Path::new(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ").join(");
                emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
                let _ = write!(out, ").to_string_lossy().into_owned()");
            }
            "std::path::Path::parent" if !args.is_empty() => {
                let _ = write!(out, "std::path::Path::new(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(
                    out,
                    ").parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()"
                );
            }
            "std::path::Path::is_file" if !args.is_empty() => {
                let _ = write!(out, "std::path::Path::new(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ").is_file()");
            }
            "std::path::Path::is_dir" if !args.is_empty() => {
                let _ = write!(out, "std::path::Path::new(");
                emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
                let _ = write!(out, ").is_dir()");
            }
            "std::fs::read_to_string" | "std::fs::write" | "std::fs::create_dir_all" => {
                let _ = write!(out, "{path}(");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
                }
                let _ = write!(out, ")");
                emit_rust_result_absorb(out, fallible, propagate_error);
                return;
            }
            other => {
                let _ = write!(out, "{other}(");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
                }
                let _ = write!(out, ")");
                if fallible && propagate_error {
                    let _ = write!(out, "?");
                }
                return;
            }
        }
    } else if let Some(crate_name) = callee_module.strip_prefix("rust.") {
        emit_rust_crate_call(
            out,
            crate_name,
            callee,
            args,
            current_module,
            map,
            fallible,
            propagate_error,
        );
        return;
    } else {
        if callee_module != current_module && !callee_module.starts_with("std.") {
            // Intra-crate paths need `crate::` so nested modules do not look up
            // an external crate named `math` (rustc E0433, #93).
            let rust_path = callee_module.replace('.', "::");
            let _ = write!(out, "crate::{rust_path}::");
        }
        let _ = write!(out, "{callee}(");
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
        }
        let _ = write!(out, ")");
    }
    if fallible && propagate_error {
        let _ = write!(out, "?");
    }
}

/// Emit a call into a `rust = true` Cargo dependency (spec §14.2).
/// Known Result-returning APIs map into `CrispError::Thrown` and use `?` when propagating.
#[allow(clippy::too_many_arguments)]
fn emit_rust_crate_call(
    out: &mut String,
    crate_name: &str,
    callee: &str,
    args: &[crisp_cir::CirCallArg],
    current_module: &str,
    map: &mut EmitSourceMap,
    fallible: bool,
    propagate_error: bool,
) {
    if let Some(span) = map.rust_extern_span(crate_name, callee) {
        map.record(out.len() as u32, span);
    }
    match (crate_name, callee) {
        ("serde_json", "from_str") => {
            let _ = write!(out, "serde_json::from_str::<serde_json::Value>(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
            }
            let _ = write!(out, ")");
            emit_rust_result_absorb(out, fallible, propagate_error);
        }
        ("serde_json", "to_string" | "to_string_pretty") => {
            let _ = write!(out, "serde_json::{callee}(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
            }
            let _ = write!(out, ")");
            emit_rust_result_absorb(out, fallible, propagate_error);
        }
        ("ureq", "get") => {
            // ureq::Error and io::Error differ — map each step into CrispError.
            let _ = write!(out, "({{ let __resp = ureq::get(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
            }
            if fallible && propagate_error {
                let _ = write!(
                    out,
                    ").call().map_err(|e| CrispError::Thrown(e.to_string()))?; __resp.into_string().map_err(|e| CrispError::Thrown(e.to_string()))? }})"
                );
            } else if fallible {
                let _ = write!(
                    out,
                    ").call(); match __resp {{ Ok(r) => r.into_string().map_err(|e| CrispError::Thrown(e.to_string())), Err(e) => Err(CrispError::Thrown(e.to_string())) }} }})"
                );
            } else {
                let _ = write!(
                    out,
                    ").call().expect(\"ureq::get\").into_string().expect(\"ureq::get body\") }})"
                );
            }
        }
        _ => {
            let _ = write!(out, "{crate_name}::{callee}(");
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                if map.rust_extern_vec_param(crate_name, callee, i) {
                    emit_rust_vec_arg(out, &arg.expr, current_module, map);
                } else if map.rust_extern_ref_param(crate_name, callee, i) {
                    let inner = match &arg.expr {
                        CirExpr::Borrow { expr, .. } | CirExpr::Clone { expr, .. } => expr.as_ref(),
                        other => other,
                    };
                    let _ = write!(out, "&(");
                    emit_expr(out, inner, current_module, map);
                    let _ = write!(out, ")");
                } else {
                    emit_call_arg(out, &arg.expr, arg.mode, current_module, map);
                }
            }
            let _ = write!(out, ")");
            if fallible {
                emit_rust_result_absorb(out, fallible, propagate_error);
            }
        }
    }
}

fn emit_rust_vec_arg(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    let inner = match expr {
        CirExpr::Borrow { expr, .. } => expr.as_ref(),
        other => other,
    };
    emit_expr(out, inner, current_module, map);
    let _ = write!(out, ".as_slice()");
}

fn emit_rust_result_absorb(out: &mut String, fallible: bool, propagate_error: bool) {
    if fallible {
        let _ = write!(out, ".map_err(|e| CrispError::Thrown(e.to_string()))");
        if propagate_error {
            let _ = write!(out, "?");
        }
    } else {
        // Defensive fallback if CIR failed to mark the call fallible.
        let _ = write!(out, ".expect(\"rust Result\")");
    }
}

fn emit_throw_stmt(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    if let CirExpr::Throw { payload, .. } = expr {
        let _ = write!(out, "return Err(");
        emit_throw(out, payload, map);
        let _ = write!(out, ")");
    } else {
        emit_expr(out, expr, current_module, map);
    }
}

fn emit_match_arm(
    out: &mut String,
    arm: &crisp_cir::CirMatchArm,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    map.record(out.len() as u32, arm.span);
    let _ = write!(out, " ");
    emit_pat(out, &arm.pat, current_module, map);
    if let Some(g) = &arm.guard {
        let _ = write!(out, " if ");
        emit_expr(out, g, current_module, map);
    }
    let _ = write!(out, " => ");
    emit_expr(out, &arm.body, current_module, map);
    let _ = write!(out, ",");
}

fn emit_pat(out: &mut String, pat: &CirPat, current_module: &str, map: &mut EmitSourceMap) {
    match pat {
        CirPat::Wildcard { .. } => {
            let _ = write!(out, "_");
        }
        CirPat::Ident { name, .. } => {
            let _ = write!(out, "{name}");
        }
        CirPat::Int { value, .. } => {
            let _ = write!(out, "{value}");
        }
        CirPat::Bool { value, .. } => {
            let _ = write!(out, "{value}");
        }
        CirPat::Str { value, .. } => {
            let _ = write!(out, "\"{}\"", escape_str(value));
        }
        CirPat::Struct { name, fields, .. } => {
            let qname = qualify_type_name(name, current_module, &map.type_modules);
            let _ = write!(out, "{qname} {{ ");
            for (i, (fname, fp)) in fields.iter().enumerate() {
                if i > 0 {
                    let _ = write!(out, ", ");
                }
                let _ = write!(out, "{fname}");
                if !matches!(fp, CirPat::Wildcard { .. }) {
                    let _ = write!(out, ": ");
                    emit_pat(out, fp, current_module, map);
                }
            }
            let _ = write!(out, " }}");
        }
        CirPat::Enum {
            ty_name,
            variant,
            args,
            ..
        } => {
            let qname = qualify_type_name(ty_name, current_module, &map.type_modules);
            let _ = write!(out, "{qname}::{variant}");
            if !args.is_empty() {
                let _ = write!(out, "(");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, ", ");
                    }
                    emit_pat(out, arg, current_module, map);
                }
                let _ = write!(out, ")");
            }
        }
        CirPat::Some { inner, .. } => {
            let _ = write!(out, "Some(");
            emit_pat(out, inner, current_module, map);
            let _ = write!(out, ")");
        }
        CirPat::None { .. } => {
            let _ = write!(out, "None");
        }
    }
}

fn tail_is_effect(tail: &CirExpr) -> bool {
    matches!(tail, CirExpr::Print { .. })
}

pub(crate) fn emit_call_arg(
    out: &mut String,
    expr: &CirExpr,
    mode: crisp_ownership::OwnershipMode,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    if matches!(mode, crisp_ownership::OwnershipMode::Borrow) {
        if matches!(expr, CirExpr::Borrow { .. }) {
            emit_expr(out, expr, current_module, map);
            return;
        }
        if let CirExpr::Str { value, span } = expr {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "\"{}\"", escape_str(value));
            return;
        }
        if let CirExpr::Float { value, span } = expr {
            map.record(out.len() as u32, *span);
            let _ = write!(out, "&");
            write_float_lit(out, *value);
            return;
        }
        let _ = write!(out, "&");
    } else if matches!(mode, crisp_ownership::OwnershipMode::MutBorrow) {
        if matches!(expr, CirExpr::Borrow { mutable: true, .. }) {
            emit_expr(out, expr, current_module, map);
            return;
        }
        let _ = write!(out, "&mut ");
    }
    emit_expr(out, expr, current_module, map);
}

fn emit_catch_arm(
    out: &mut String,
    arm: &CirCatchArm,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    map.record(out.len() as u32, arm.span);
    if arm.wildcard {
        let _ = write!(out, " Err(_) => ");
    } else {
        let _ = write!(out, " Err(e) => ");
    }
    emit_expr(out, &arm.body, current_module, map);
    let _ = write!(out, ",");
}

fn emit_throw(out: &mut String, payload: &CirExpr, map: &mut EmitSourceMap) {
    if let CirExpr::StructLit { name, fields, .. } = payload {
        let _ = write!(out, "CrispError::{name}({name} {{ ");
        for (i, (fname, val)) in fields.iter().enumerate() {
            if i > 0 {
                let _ = write!(out, ", ");
            }
            let _ = write!(out, "{fname}: ");
            emit_expr_inline_to(out, val);
        }
        let _ = write!(out, " }})");
    } else {
        let _ = write!(out, "CrispError::Thrown(\"error\".into())");
    }
    let _ = map;
}

fn emit_expr_inline(e: &CirExpr) -> String {
    let mut s = String::new();
    emit_expr_inline_to(&mut s, e);
    s
}

fn emit_expr_inline_to(out: &mut String, expr: &CirExpr) {
    match expr {
        CirExpr::Str { value, .. } => {
            let _ = write!(out, "\"{value}\".into()");
        }
        CirExpr::Int { value, .. } => {
            let _ = write!(out, "{value}");
        }
        CirExpr::Bool { value, .. } => {
            let _ = write!(out, "{value}");
        }
        CirExpr::Float { value, .. } => {
            write_float_lit(out, *value);
        }
        _ => {
            let _ = write!(out, "Default::default()");
        }
    }
}

fn write_float_lit(out: &mut String, value: f64) {
    if value.fract() == 0.0 {
        let _ = write!(out, "{value}.0_f64");
    } else {
        let _ = write!(out, "{value}_f64");
    }
}

fn binop_rust(op: CirBinOp) -> &'static str {
    match op {
        CirBinOp::Add => "+",
        CirBinOp::Sub => "-",
        CirBinOp::Mul => "*",
        CirBinOp::Div => "/",
        CirBinOp::Mod => "%",
        CirBinOp::Shl => "<<",
        CirBinOp::Shr => ">>",
        CirBinOp::BitAnd => "&",
        CirBinOp::BitXor => "^",
        CirBinOp::BitOr => "|",
        CirBinOp::Eq => "==",
        CirBinOp::Ne => "!=",
        CirBinOp::Lt => "<",
        CirBinOp::Le => "<=",
        CirBinOp::Gt => ">",
        CirBinOp::Ge => ">=",
        CirBinOp::And => "&&",
        CirBinOp::Or => "||",
        CirBinOp::Pow => ".powf",
        CirBinOp::Concat => "+",
        CirBinOp::In => "in",
        CirBinOp::WrappingAdd | CirBinOp::WrappingSub | CirBinOp::WrappingMul => {
            unreachable!("wrapping ops use method emit")
        }
    }
}

fn format_ty_params(gens: &[String]) -> String {
    if gens.is_empty() {
        String::new()
    } else {
        format!("<{}>", gens.join(", "))
    }
}

fn format_ty_params_bounded(gens: &[String], bound: &str) -> String {
    if gens.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            gens.iter()
                .map(|g| format!("{g}: {bound}"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn format_ty_args(args: &[CirTy]) -> String {
    format_ty_args_in(args, "main", &std::collections::BTreeMap::new())
}

fn format_ty_args_in(
    args: &[CirTy],
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
) -> String {
    if args.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            args.iter()
                .map(|a| format_ty_in(a, current_module, type_modules))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn subst_shape_field_ty(ty: &CirTy, gens: &[String], args: &[CirTy]) -> CirTy {
    match ty {
        CirTy::Named { name, args: inner } if inner.is_empty() => gens
            .iter()
            .position(|g| g == name)
            .and_then(|i| args.get(i).cloned())
            .unwrap_or_else(|| ty.clone()),
        CirTy::Named { name, args: inner } => CirTy::Named {
            name: name.clone(),
            args: inner
                .iter()
                .map(|a| subst_shape_field_ty(a, gens, args))
                .collect(),
        },
        other => other.clone(),
    }
}

pub fn format_ty(ty: &CirTy) -> String {
    format_ty_in(ty, "main", &std::collections::BTreeMap::new())
}

fn collect_type_modules(cir: &CirCrate) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for m in &cir.modules {
        for item in &m.items {
            match item {
                CirItem::Struct(s) => {
                    map.insert(s.name.clone(), m.path.clone());
                }
                CirItem::Enum(e) => {
                    map.insert(e.name.clone(), m.path.clone());
                }
                CirItem::Alias { name, .. } => {
                    map.insert(name.clone(), m.path.clone());
                }
                CirItem::Trait(t) => {
                    map.insert(t.name.clone(), m.path.clone());
                }
                _ => {}
            }
        }
    }
    map
}

fn qualify_type_name(
    name: &str,
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
) -> String {
    let Some(def) = type_modules.get(name) else {
        return name.to_string();
    };
    if def == current_module {
        return name.to_string();
    }
    // Crate root re-exports nested `pub use child::*`; keep snapshots stable (#93).
    if current_module == "main" {
        return name.to_string();
    }
    if def == "main" {
        return format!("crate::{name}");
    }
    format!("crate::{}::{name}", def.replace('.', "::"))
}

fn cir_expr_emits_trailing_as_i64(expr: &CirExpr) -> bool {
    match expr {
        CirExpr::Cast { .. } => true,
        CirExpr::Call { callee, module, .. } => std_rust_path(module, callee).is_some_and(|path| {
            matches!(
                path,
                "Vec::len" | "__crisp_byte_len" | "__crisp_char_len" | "__crisp_json_len"
            )
        }),
        _ => false,
    }
}

fn binop_needs_parens(child: &CirExpr, parent: CirBinOp, is_right: bool) -> bool {
    if matches!(parent, CirBinOp::Lt) && !is_right && cir_expr_emits_trailing_as_i64(child) {
        return true;
    }
    match child {
        CirExpr::BinOp { op, .. } => {
            if matches!(*op, CirBinOp::Pow | CirBinOp::Concat) {
                return false;
            }
            let cp = op.rust_prec();
            let pp = parent.rust_prec();
            cp < pp || (cp == pp && is_right)
        }
        // `as` binds looser than `+`/`*` in Rust.
        CirExpr::Cast { .. } => true,
        _ => false,
    }
}

fn emit_unary_operand(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    let paren = matches!(expr, CirExpr::BinOp { .. } | CirExpr::Cast { .. });
    if paren {
        let _ = write!(out, "(");
    }
    emit_expr(out, expr, current_module, map);
    if paren {
        let _ = write!(out, ")");
    }
}

fn emit_binop_operand(
    out: &mut String,
    expr: &CirExpr,
    parent: CirBinOp,
    is_right: bool,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    let paren = binop_needs_parens(expr, parent, is_right);
    if paren {
        let _ = write!(out, "(");
    }
    emit_expr(out, expr, current_module, map);
    if paren {
        let _ = write!(out, ")");
    }
}

fn format_ty_in(
    ty: &CirTy,
    current_module: &str,
    type_modules: &std::collections::BTreeMap<String, String>,
) -> String {
    match ty {
        CirTy::Never => "!".into(),
        CirTy::Unit => "()".into(),
        CirTy::Bool => "bool".into(),
        CirTy::Int => "i64".into(),
        CirTy::UInt => "u64".into(),
        CirTy::Float => "f64".into(),
        CirTy::Char => "char".into(),
        CirTy::Str => "String".into(),
        CirTy::Var(_) => "String".into(),
        CirTy::Named { name, args } if name == "vec" => {
            let inner = args
                .first()
                .map(|a| format_ty_in(a, current_module, type_modules))
                .unwrap_or_else(|| "i64".into());
            format!("Vec<{inner}>")
        }
        CirTy::Array { elem, len } => {
            format!(
                "[{}; {len}]",
                format_ty_in(elem, current_module, type_modules)
            )
        }
        CirTy::Named { name, args } if args.is_empty() => match name.as_str() {
            "vec" => "Vec<i64>".into(),
            "json" | "serde_json::Value" => "serde_json::Value".into(),
            "bytes" => "Vec<u8>".into(),
            "Regex" => "regex::Regex".into(),
            "map" => "std::collections::HashMap<String, i64>".into(),
            "set" => "std::collections::HashSet<i64>".into(),
            other => qualify_type_name(other, current_module, type_modules),
        },
        CirTy::Named { name, args }
            if (name == "set" && args.len() == 1) || (name == "map" && args.len() == 2) =>
        {
            let parts: Vec<String> = args
                .iter()
                .map(|a| format_ty_in(a, current_module, type_modules))
                .collect();
            crate::coll_emit::coll_rust_ty(name, &parts).unwrap_or_default()
        }
        CirTy::Named { name, args } => format!(
            "{}<{}>",
            qualify_type_name(name, current_module, type_modules),
            args.iter()
                .map(|a| format_ty_in(a, current_module, type_modules))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        CirTy::Option(inner) => format!(
            "Option<{}>",
            format_ty_in(inner, current_module, type_modules)
        ),
        CirTy::Result { ok, err } => format!(
            "Result<{}, {err}>",
            format_ty_in(ok, current_module, type_modules)
        ),
        CirTy::Ref { mutable, inner } => {
            if *mutable {
                format!("&mut {}", format_ty_in(inner, current_module, type_modules))
            } else {
                format!("&{}", format_ty_in(inner, current_module, type_modules))
            }
        }
        CirTy::Boxed(inner) => {
            format!("Box<{}>", format_ty_in(inner, current_module, type_modules))
        }
        CirTy::Tuple(ts) => format!(
            "({})",
            ts.iter()
                .map(|t| format_ty_in(t, current_module, type_modules))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        CirTy::Fn { params, ret } => format!(
            "impl Fn({}) -> {}",
            params
                .iter()
                .map(|p| format_ty_in(p, current_module, type_modules))
                .collect::<Vec<_>>()
                .join(", "),
            format_ty_in(ret, current_module, type_modules)
        ),
        CirTy::Error => "_".into(),
    }
}

fn vec_elem_rust(ty: &CirTy, current_module: &str, map: &EmitSourceMap) -> String {
    match ty {
        CirTy::Named { name, args } if name == "vec" => match args.first() {
            Some(CirTy::Var(_)) => "i64".into(),
            Some(a) => format_ty_in(a, current_module, &map.type_modules),
            None => "i64".into(),
        },
        CirTy::Var(_) => "i64".into(),
        other if cir_ty_is_json(other) => "serde_json::Value".into(),
        _ => format_ty_in(ty, current_module, &map.type_modules),
    }
}

pub(crate) fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:04x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn escape_format_lit(s: &str) -> String {
    s.replace('{', "{{").replace('}', "}}").replace('"', "\\\"")
}
