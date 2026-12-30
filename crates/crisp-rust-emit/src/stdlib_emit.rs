//! Rust shims for v1.15 stdlib (#187, #184, #191, #189, #190).

use crate::emit::{emit_call_arg, emit_expr};
use crate::source_map::EmitSourceMap;
use crisp_cir::{CirCallArg, CirCrate, CirExpr};
use crisp_ownership::OwnershipMode;
use std::fmt::Write;

pub fn emit_regex_statics(out: &mut String, statics: &[(String, String)]) {
    for (id, pat) in statics {
        let esc = pat.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = writeln!(
            out,
            "static {id}: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(\"{esc}\").expect(\"regex\"));"
        );
    }
    if !statics.is_empty() {
        let _ = writeln!(out);
    }
}

pub fn emit_std_prelude_extra(out: &mut String, cir: &CirCrate) {
    if cir.modules.len() == 1 && (cir.modules[0].path == "main" || cir.modules[0].path == "lib") {
        emit_regex_statics(out, &cir.modules[0].regex_statics);
    }
    if cir_has_regex_statics(cir) || cir.inject_rust_deps.contains("regex") {
        let _ = writeln!(out);
    }
}

pub fn cir_has_regex_statics(cir: &CirCrate) -> bool {
    cir.modules.iter().any(|m| !m.regex_statics.is_empty()) || !cir.regex_statics.is_empty()
}

pub fn try_emit_stdlib_call(
    out: &mut String,
    path: &str,
    args: &[CirCallArg],
    current_module: &str,
    map: &mut EmitSourceMap,
    package_version: &str,
) -> bool {
    match path {
        "__crisp_chars" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_call_arg(
                out,
                &args[0].expr,
                OwnershipMode::Owned,
                current_module,
                map,
            );
            let _ = write!(out, ").chars().collect::<Vec<char>>()");
            true
        }
        "__crisp_code" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, " as u32 as i64");
            true
        }
        "__crisp_from_code" if !args.is_empty() => {
            let _ = write!(out, "char::from_u32((");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ") as u32)");
            true
        }
        "__crisp_char_is_ascii"
        | "__crisp_char_is_alphanumeric"
        | "__crisp_char_is_whitespace"
        | "__crisp_char_is_control"
            if !args.is_empty() =>
        {
            let meth = path.strip_prefix("__crisp_char_").unwrap();
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".{meth}()");
            true
        }
        "__crisp_regex_new" if !args.is_empty() => {
            let _ = write!(out, "regex::Regex::new(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string()).expect(\"regex\")");
            true
        }
        "__crisp_regex_is_match" if args.len() >= 2 => {
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_match(&(");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ").to_string())");
            true
        }
        "__crisp_regex_find_line" | "__crisp_regex_match_line" if args.len() >= 2 => {
            let _ = write!(out, "({{ let re = ");
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, "; let text = ");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(
                out,
                ".to_string(); let mut found: i64 = 0; if let Some(m) = re.find(&text) {{ found = text[..m.start()].bytes().filter(|b| *b == b'\\n').count() as i64 + 1; }} found }})"
            );
            true
        }
        "__crisp_regex_find" if args.len() >= 2 => {
            let _ = write!(out, "({{ let re = ");
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, "; let text = ");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(
                out,
                ".to_string(); re.find(&text).map(|m| Match {{ start: m.start() as i64, end: m.end() as i64, text: m.as_str().to_string() }}) }})"
            );
            true
        }
        "__crisp_regex_captures" if args.len() >= 2 => {
            let _ = write!(out, "({{ let re = ");
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, "; let text = ");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(
                out,
                ".to_string(); match re.captures(&text) {{ Some(c) => (0..c.len()).map(|i| c.get(i).map(|m| m.as_str().to_string()).unwrap_or_default()).collect(), None => Vec::new() }} }})"
            );
            true
        }
        "__crisp_regex_capture_name" if args.len() >= 3 => {
            let _ = write!(out, "({{ let re = ");
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, "; let text = ");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ".to_string(); let name = ");
            emit_call_arg(out, &args[2].expr, args[2].mode, current_module, map);
            let _ = write!(
                out,
                ".to_string(); re.captures(&text).and_then(|c| c.name(&name).map(|m| m.as_str().to_string())) }})"
            );
            true
        }
        "__crisp_char_len" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_call_arg(
                out,
                &args[0].expr,
                OwnershipMode::Owned,
                current_module,
                map,
            );
            let _ = write!(out, ").chars().count() as i64");
            true
        }
        "__crisp_byte_len" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_call_arg(
                out,
                &args[0].expr,
                OwnershipMode::Owned,
                current_module,
                map,
            );
            let _ = write!(out, ").len() as i64");
            true
        }
        "__crisp_regex_replace_all" if args.len() >= 3 => {
            emit_regex_receiver(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".replace_all(&(");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ").to_string(), ");
            emit_call_arg(out, &args[2].expr, args[2].mode, current_module, map);
            let _ = write!(out, ").into_owned()");
            true
        }
        "__crisp_json_parse" if !args.is_empty() => {
            let _ = write!(out, "serde_json::from_str::<serde_json::Value>(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string()).ok()");
            true
        }
        "__crisp_json_get" if args.len() >= 2 => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").get(&(");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ").to_string()).cloned()");
            true
        }
        "__crisp_json_set" if args.len() >= 3 => {
            let _ = write!(out, "({{ let mut v = (");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(
                out,
                ").clone(); if let Some(o) = v.as_object_mut() {{ o.insert(("
            );
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ").to_string(), ");
            let _ = write!(out, "serde_json::to_value(");
            emit_call_arg(out, &args[2].expr, args[2].mode, current_module, map);
            let _ = write!(out, ").unwrap_or(serde_json::Value::Null)); }} v }})");
            true
        }
        "__crisp_json_push" if args.len() >= 2 => {
            let _ = write!(out, "({{ let mut v = (");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(
                out,
                ").clone(); if let Some(a) = v.as_array_mut() {{ a.push(serde_json::to_value("
            );
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, ").unwrap_or(serde_json::Value::Null)); }} v }})");
            true
        }
        "__crisp_json_len" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").as_array().map(|a| a.len() as i64).unwrap_or(0)");
            true
        }
        "__crisp_json_to_string" if !args.is_empty() => {
            let _ = write!(out, "serde_json::to_string(&(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ")).unwrap_or_else(|_| \"null\".into())");
            true
        }
        "__crisp_json_to_string_pretty" if !args.is_empty() => {
            let _ = write!(out, "serde_json::to_string_pretty(&(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ")).unwrap_or_else(|_| \"null\".into())");
            true
        }
        "__crisp_json_escape" if !args.is_empty() => {
            let _ = write!(out, "serde_json::to_string(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).unwrap_or_default().trim_matches('\"').to_string()"
            );
            true
        }
        "__crisp_walk" if !args.is_empty() => {
            let _ = write!(out, "__crisp_walk_dir(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string(), &[])");
            true
        }
        "__crisp_walk_excluding" if args.len() >= 2 => {
            let _ = write!(out, "__crisp_walk_dir(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string(), &(");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, "))");
            true
        }
        "__crisp_metadata" if !args.is_empty() => {
            let _ = write!(out, "std::fs::symlink_metadata(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).ok().map(|m| serde_json::json!({{ \"len\": m.len() as i64, \"is_file\": m.is_file(), \"is_dir\": m.is_dir(), \"is_symlink\": m.file_type().is_symlink() }}))"
            );
            true
        }
        "__crisp_file_info" if !args.is_empty() => {
            let _ = write!(out, "std::fs::symlink_metadata(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).ok().map(|m| FileInfo {{ size: m.len() as i64, is_file: m.is_file(), is_dir: m.is_dir(), is_symlink: m.file_type().is_symlink() }})"
            );
            true
        }
        "__crisp_json_keys" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(
                out,
                ").as_object().map(|o| o.keys().map(|k| k.to_string()).collect::<Vec<_>>()).unwrap_or_default()"
            );
            true
        }
        "__crisp_json_values" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(
                out,
                ").as_object().map(|o| o.values().cloned().collect::<Vec<_>>()).unwrap_or_default()"
            );
            true
        }
        "__crisp_json_get_index" if args.len() >= 2 => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").get((");
            let idx_expr = match &args[1].expr {
                CirExpr::Borrow { expr, .. } => expr.as_ref(),
                other => other,
            };
            emit_expr(out, idx_expr, current_module, map);
            let _ = write!(out, ") as usize).cloned()");
            true
        }
        "__crisp_json_as_str" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").as_str().map(|s| s.to_string())");
            true
        }
        "__crisp_json_as_int" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").as_i64()");
            true
        }
        "__crisp_json_as_bool" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").as_bool()");
            true
        }
        "__crisp_json_is_object" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_object()");
            true
        }
        "__crisp_json_is_array" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_array()");
            true
        }
        "__crisp_json_is_string" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_string()");
            true
        }
        "__crisp_json_is_number" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_number()");
            true
        }
        "__crisp_json_is_bool" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_bool()");
            true
        }
        "__crisp_json_is_null" if !args.is_empty() => {
            // Parenthesize so a borrowed receiver gives a bool, not &bool.
            let _ = write!(out, "(");
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ").is_null()");
            true
        }
        "__crisp_json_object" if args.len() >= 2 => {
            let _ = write!(out, "({{ let keys = ");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, "; let vals = ");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(
                out,
                "; let mut m = serde_json::Map::new(); for (k, v) in keys.iter().zip(vals.iter()) {{ m.insert(k.clone(), v.clone()); }} serde_json::Value::Object(m) }})"
            );
            true
        }
        "__crisp_json_array" if !args.is_empty() => {
            let _ = write!(out, "serde_json::Value::Array((");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").iter().cloned().collect())");
            true
        }
        "__crisp_basename" if !args.is_empty() => {
            let _ = write!(out, "std::path::Path::new(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()"
            );
            true
        }
        "__crisp_extension" if !args.is_empty() => {
            let _ = write!(out, "std::path::Path::new(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).extension().map(|s| s.to_string_lossy().into_owned())"
            );
            true
        }
        "__crisp_dirname" if !args.is_empty() => {
            let _ = write!(out, "std::path::Path::new(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()"
            );
            true
        }
        "__crisp_strip_prefix" if args.len() >= 2 => {
            let _ = write!(out, "std::path::Path::new(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string()).strip_prefix((");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(
                out,
                ").to_string()).map(|p| p.to_string_lossy().into_owned())"
            );
            true
        }
        "__crisp_canonicalize" if !args.is_empty() => {
            let _ = write!(out, "std::fs::canonicalize(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string()).ok().map(|p| p.display().to_string())");
            true
        }
        "__crisp_normalize_slashes" if !args.is_empty() => {
            let _ = write!(out, "(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string().replace('\\\\', \"/\")");
            true
        }
        "__crisp_argv" => {
            let _ = write!(out, "std::env::args().skip(1).collect::<Vec<String>>()");
            true
        }
        "__crisp_exit" if !args.is_empty() => {
            let _ = write!(out, "std::process::exit((");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ") as i32)");
            true
        }
        "__crisp_eprint" if !args.is_empty() => {
            let _ = write!(out, "eprintln!(\"{{}}\", ");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ")");
            true
        }
        "__crisp_pkg_version" => {
            let _ = write!(out, "{package_version:?}.to_string()");
            true
        }
        "__crisp_run" if args.len() >= 2 => {
            let _ = write!(out, "__crisp_run_cmd(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string(), &(");
            emit_expr(out, &args[1].expr, current_module, map);
            let _ = write!(out, "), None)");
            true
        }
        "__crisp_run_capped" if args.len() >= 3 => {
            let _ = write!(out, "__crisp_run_cmd(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, ").to_string(), &(");
            emit_expr(out, &args[1].expr, current_module, map);
            let _ = write!(out, "), Some((");
            emit_expr(out, &args[2].expr, current_module, map);
            let _ = write!(out, ") as usize))");
            true
        }
        "__crisp_read_bytes" | "__crisp_u16_le" | "__crisp_u32_le" | "__crisp_u64_le"
        | "__crisp_u16_be" | "__crisp_u32_be" | "__crisp_u64_be"
            if args.len() >= 2 =>
        {
            let _ = write!(out, "{path}(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, "), (");
            emit_int_arg(out, &args[1].expr, current_module, map);
            let _ = write!(out, ") as i64)");
            true
        }
        "__crisp_starts_with_bytes" | "__crisp_find_bytes" if args.len() >= 2 => {
            let _ = write!(out, "{path}(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, "), &(");
            emit_call_arg(out, &args[1].expr, args[1].mode, current_module, map);
            let _ = write!(out, "))");
            true
        }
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
            let _ = write!(out, "{path}(&(");
            emit_call_arg(out, &args[0].expr, args[0].mode, current_module, map);
            let _ = write!(out, "))");
            true
        }
        _ => false,
    }
}

/// Integer argument passed by value even when lowered as a borrow (#188).
fn emit_int_arg(out: &mut String, expr: &CirExpr, current_module: &str, map: &mut EmitSourceMap) {
    if let CirExpr::Borrow { expr: inner, .. } = expr {
        emit_expr(out, inner, current_module, map);
    } else {
        emit_expr(out, expr, current_module, map);
    }
}

/// `LazyLock<Regex>` static or owned `Regex` — parenthesize so `.` binds correctly.
fn emit_regex_receiver(
    out: &mut String,
    expr: &CirExpr,
    current_module: &str,
    map: &mut EmitSourceMap,
) {
    if let CirExpr::Clone { expr: inner, .. } = expr
        && let Some(name) = regex_static_ident(inner)
    {
        let _ = write!(out, "({name}).clone()");
        return;
    }
    if let Some(name) = regex_static_ident(expr) {
        // `LazyLock<Regex>`: use method call via `Deref` without moving the static.
        let _ = write!(out, "{name}");
    } else {
        emit_expr(out, expr, current_module, map);
    }
}

pub(crate) fn regex_static_ident(expr: &CirExpr) -> Option<&str> {
    match expr {
        CirExpr::Ident { name, .. } if name.starts_with("__CRISP_RE_") => Some(name.as_str()),
        CirExpr::Clone { expr, .. } | CirExpr::Borrow { expr, .. } => regex_static_ident(expr),
        CirExpr::Unary {
            op: crisp_cir::CirUnaryOp::Deref,
            expr: inner,
            ..
        } => regex_static_ident(inner),
        _ => None,
    }
}

/// Qualify calls to crate-root runtime helpers (__crisp_*) with crate:: so code in
/// submodules and in test blocks resolves them (#230). Definitions (fn __crisp_*) and
/// already qualified names are left alone.
pub fn qualify_runtime_helpers(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len() + 64);
    let mut i = 0;
    while let Some(pos) = src[i..].find("__crisp_") {
        let at = i + pos;
        out.push_str(&src[i..at]);
        let mut end = at;
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        let prev_ident = at > 0
            && (bytes[at - 1].is_ascii_alphanumeric()
                || bytes[at - 1] == b'_'
                || bytes[at - 1] == b':');
        let before = src[..at].trim_end();
        let is_def = before.ends_with("fn");
        let is_call = bytes.get(end) == Some(&b'(');
        if !prev_ident && !is_def && is_call {
            out.push_str("crate::");
        }
        out.push_str(&src[at..end]);
        i = end;
    }
    out.push_str(&src[i..]);
    out
}

pub fn stdlib_support_snippet(cir: &CirCrate) -> String {
    let _ = cir;
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"
#[derive(Clone)]
pub struct Match {{
    pub start: i64,
    pub end: i64,
    pub text: String,
}}

#[derive(Clone)]
pub struct FileInfo {{
    pub size: i64,
    pub is_file: bool,
    pub is_dir: bool,
    pub is_symlink: bool,
}}

fn __crisp_char_slice(s: &str, lo: i64, hi: i64) -> String {{
    let len = s.chars().count() as i64;
    let lo = lo.clamp(0, len);
    let hi = hi.clamp(lo, len);
  let mut out = String::new();
    let mut i = 0i64;
    for ch in s.chars() {{
        if i >= lo && i < hi {{
            out.push(ch);
        }}
        i += 1;
        if i >= hi {{
            break;
        }}
    }}
    out
}}

fn __crisp_walk_dir(root: &str, exclude: &[String]) -> Vec<String> {{
    let mut out = Vec::new();
    let mut stack = vec![root.to_string()];
    while let Some(dir) = stack.pop() {{
        let rd = match std::fs::read_dir(&dir) {{
            Ok(r) => r,
            Err(_) => continue,
        }};
        for ent in rd.flatten() {{
            let path = ent.path();
            let meta = match std::fs::symlink_metadata(&path) {{
                Ok(m) => m,
                Err(_) => continue,
            }};
            if meta.is_symlink() {{
                continue;
            }}
            let s = path.to_string_lossy().into_owned();
            if meta.is_dir() {{
                let base = std::path::Path::new(&s)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if exclude.iter().any(|e| e == &base) {{
                    continue;
                }}
                stack.push(s);
            }} else if meta.is_file() {{
                out.push(s);
            }}
        }}
    }}
    out.sort();
    out
}}
"#
    );
    if cir.bytes_used
        || cir.inject_rust_deps.contains("toml")
        || cir.inject_rust_deps.contains("serde_yaml_ng")
    {
        s.push_str(BYTES_SUPPORT);
    }
    if cir.inject_rust_deps.contains("toml") {
        s.push_str(TOML_SUPPORT);
    }
    if cir.inject_rust_deps.contains("serde_yaml_ng") {
        s.push_str(YAML_SUPPORT);
    }
    if cir.inject_rust_deps.contains("serde_json") {
        let _ = writeln!(
            s,
            r#"
fn __crisp_run_cmd(cmd: &str, args: &[String], cap: Option<usize>) -> Option<serde_json::Value> {{
    use std::io::Read;
    use std::process::Stdio;
    let mut child = std::process::Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let stderr_handle = child.stderr.take().map(|mut pipe| {{
        std::thread::spawn(move || {{
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        }})
    }});
    let mut stdout = String::new();
    if let Some(mut pipe) = child.stdout.take() {{
        if let Some(n) = cap {{
            let mut buf = Vec::new();
            let _ = pipe.take(n as u64).read_to_end(&mut buf);
            stdout.push_str(&String::from_utf8_lossy(&buf));
            let _ = child.kill();
        }} else {{
            let mut buf = Vec::new();
            pipe.read_to_end(&mut buf).ok()?;
            stdout.push_str(&String::from_utf8_lossy(&buf));
        }}
    }}
    let status = child.wait().ok()?;
    let stderr = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    Some(serde_json::json!({{
        "status": status.code().unwrap_or(-1),
        "stdout": stdout,
        "stderr": stderr
    }}))
}}
"#
        );
    }
    s
}

const BYTES_SUPPORT: &str = r#"
/// Largest TOML / YAML document `parse_toml` / `parse_yaml` accept (#192).
#[allow(dead_code)]
const __CRISP_CONFIG_TEXT_CAP: usize = 16 * 1024 * 1024;

#[allow(dead_code)]
fn __crisp_read_bytes(path: &str, cap: i64) -> Option<Vec<u8>> {
    use std::io::Read;
    if cap < 0 {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let want = usize::try_from(meta.len().min(cap as u64)).ok()?;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; want];
    let mut n = 0usize;
    while n < want {
        match file.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    buf.truncate(n);
    Some(buf)
}

#[allow(dead_code)]
fn __crisp_bytes_of(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

#[allow(dead_code)]
fn __crisp_utf8(b: &[u8]) -> Option<String> {
    std::str::from_utf8(b).ok().map(|s| s.to_string())
}

#[allow(dead_code)]
fn __crisp_utf8_lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[allow(dead_code)]
fn __crisp_starts_with_bytes<N: AsRef<[u8]> + ?Sized>(b: &[u8], needle: &N) -> bool {
    b.starts_with(needle.as_ref())
}

#[allow(dead_code)]
fn __crisp_find_bytes<N: AsRef<[u8]> + ?Sized>(b: &[u8], needle: &N) -> Option<i64> {
    let n = needle.as_ref();
    if n.is_empty() {
        return Some(0);
    }
    if n.len() > b.len() {
        return None;
    }
    b.windows(n.len()).position(|w| w == n).map(|i| i as i64)
}

#[allow(dead_code)]
fn __crisp_read_uint(b: &[u8], off: i64, width: usize, little: bool) -> Option<i64> {
    let off = usize::try_from(off).ok()?;
    let end = off.checked_add(width)?;
    let s = b.get(off..end)?;
    let mut v: u64 = 0;
    if little {
        for (i, x) in s.iter().enumerate() {
            v |= (*x as u64) << (8 * i);
        }
    } else {
        for x in s {
            v = (v << 8) | *x as u64;
        }
    }
    i64::try_from(v).ok()
}

#[allow(dead_code)]
fn __crisp_u16_le(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 2, true)
}

#[allow(dead_code)]
fn __crisp_u32_le(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 4, true)
}

#[allow(dead_code)]
fn __crisp_u64_le(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 8, true)
}

#[allow(dead_code)]
fn __crisp_u16_be(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 2, false)
}

#[allow(dead_code)]
fn __crisp_u32_be(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 4, false)
}

#[allow(dead_code)]
fn __crisp_u64_be(b: &[u8], off: i64) -> Option<i64> {
    __crisp_read_uint(b, off, 8, false)
}

#[allow(dead_code)]
const __CRISP_B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[allow(dead_code)]
fn __crisp_base64_encode(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for chunk in b.chunks(3) {
        let n = match chunk.len() {
            3 => (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8 | chunk[2] as u32,
            2 => (chunk[0] as u32) << 16 | (chunk[1] as u32) << 8,
            _ => (chunk[0] as u32) << 16,
        };
        out.push(__CRISP_B64[(n >> 18 & 63) as usize] as char);
        out.push(__CRISP_B64[(n >> 12 & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(__CRISP_B64[(n >> 6 & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(__CRISP_B64[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[allow(dead_code)]
fn __crisp_base64_decode(s: &str) -> Option<Vec<u8>> {
    let raw = s.as_bytes();
    let body = match raw {
        [rest @ .., b'=', b'='] => rest,
        [rest @ .., b'='] => rest,
        _ => raw,
    };
    if body.len() % 4 == 1 || (body.len() != raw.len() && raw.len() % 4 != 0) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in body {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if acc != 0 {
        return None;
    }
    Some(out)
}

#[allow(dead_code)]
fn __crisp_hex_encode(b: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(b.len() * 2);
    for x in b {
        out.push(HEX[(x >> 4) as usize] as char);
        out.push(HEX[(x & 15) as usize] as char);
    }
    out
}

#[allow(dead_code)]
fn __crisp_hex_decode(s: &str) -> Option<Vec<u8>> {
    let raw = s.as_bytes();
    if raw.len() % 2 != 0 {
        return None;
    }
    let nib = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    raw.chunks(2)
        .map(|p| Some(nib(p[0])? << 4 | nib(p[1])?))
        .collect()
}
"#;

const TOML_SUPPORT: &str = r#"
fn __crisp_toml_to_json(v: toml::Value) -> serde_json::Value {
    match v {
        toml::Value::String(s) => serde_json::Value::String(s),
        toml::Value::Integer(i) => serde_json::Value::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        toml::Value::Boolean(b) => serde_json::Value::Bool(b),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
        toml::Value::Array(a) => {
            serde_json::Value::Array(a.into_iter().map(__crisp_toml_to_json).collect())
        }
        toml::Value::Table(t) => serde_json::Value::Object(
            t.into_iter()
                .map(|(k, v)| (k, __crisp_toml_to_json(v)))
                .collect(),
        ),
    }
}

#[allow(dead_code)]
fn __crisp_parse_toml(s: &str) -> Option<serde_json::Value> {
    if s.len() > __CRISP_CONFIG_TEXT_CAP {
        return None;
    }
    let table = s.parse::<toml::Table>().ok()?;
    Some(__crisp_toml_to_json(toml::Value::Table(table)))
}
"#;

const YAML_SUPPORT: &str = r#"
fn __crisp_yaml_to_json(v: serde_yaml_ng::Value) -> Option<serde_json::Value> {
    use serde_yaml_ng::Value as Y;
    Some(match v {
        Y::Null => serde_json::Value::Null,
        Y::Bool(b) => serde_json::Value::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                serde_json::Value::from(i)
            } else if let Some(u) = n.as_u64() {
                serde_json::Value::from(u)
            } else {
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null)
            }
        }
        Y::String(s) => serde_json::Value::String(s),
        Y::Sequence(a) => serde_json::Value::Array(
            a.into_iter()
                .map(__crisp_yaml_to_json)
                .collect::<Option<Vec<_>>>()?,
        ),
        Y::Mapping(m) => {
            let mut o = serde_json::Map::new();
            for (k, v) in m {
                let key = match k {
                    Y::String(s) => s,
                    Y::Number(n) => n.to_string(),
                    Y::Bool(b) => b.to_string(),
                    Y::Null => "null".to_string(),
                    _ => return None,
                };
                o.insert(key, __crisp_yaml_to_json(v)?);
            }
            serde_json::Value::Object(o)
        }
        Y::Tagged(t) => __crisp_yaml_to_json(t.value)?,
    })
}

#[allow(dead_code)]
fn __crisp_parse_yaml(s: &str) -> Option<serde_json::Value> {
    if s.len() > __CRISP_CONFIG_TEXT_CAP {
        return None;
    }
    let mut v: serde_yaml_ng::Value = serde_yaml_ng::from_str(s).ok()?;
    v.apply_merge().ok()?;
    __crisp_yaml_to_json(v)
}
"#;
