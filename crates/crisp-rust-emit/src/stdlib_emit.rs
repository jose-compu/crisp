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
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_object()");
            true
        }
        "__crisp_json_is_array" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_array()");
            true
        }
        "__crisp_json_is_string" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_string()");
            true
        }
        "__crisp_json_is_number" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_number()");
            true
        }
        "__crisp_json_is_bool" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_bool()");
            true
        }
        "__crisp_json_is_null" if !args.is_empty() => {
            emit_expr(out, &args[0].expr, current_module, map);
            let _ = write!(out, ".is_null()");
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
        _ => false,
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
