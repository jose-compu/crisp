//! Virtual `std.*` module symbols (spec §15).

use crate::symbols::{Symbol, SymbolKey, SymbolKind, Visibility};
use crisp_ast::Span;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy)]
pub struct StdFn {
    pub module: &'static str,
    pub name: &'static str,
    pub rust_path: &'static str,
}

/// Std functions that lower to Rust paths in emit.
pub fn std_functions() -> &'static [StdFn] {
    &[
        StdFn {
            module: "std.vec",
            name: "new",
            rust_path: "Vec::new",
        },
        StdFn {
            module: "std.vec",
            name: "push",
            rust_path: "Vec::push",
        },
        StdFn {
            module: "std.vec",
            name: "len",
            rust_path: "Vec::len",
        },
        StdFn {
            module: "std.fs",
            name: "read_to_string",
            rust_path: "std::fs::read_to_string",
        },
        StdFn {
            module: "std.fs",
            name: "fs_write",
            rust_path: "std::fs::write",
        },
        StdFn {
            module: "std.fs",
            name: "create_dir_all",
            rust_path: "std::fs::create_dir_all",
        },
        StdFn {
            module: "std.env",
            name: "env_var",
            rust_path: "std::env::var",
        },
        StdFn {
            module: "std.env",
            name: "env_or",
            rust_path: "std::env::var_or",
        },
        StdFn {
            module: "std.env",
            name: "cwd",
            rust_path: "std::env::current_dir",
        },
        StdFn {
            module: "std.path",
            name: "path_join",
            rust_path: "std::path::Path::join",
        },
        StdFn {
            module: "std.path",
            name: "path_parent",
            rust_path: "std::path::Path::parent",
        },
        StdFn {
            module: "std.path",
            name: "path_is_file",
            rust_path: "std::path::Path::is_file",
        },
        StdFn {
            module: "std.path",
            name: "path_is_dir",
            rust_path: "std::path::Path::is_dir",
        },
        StdFn {
            module: "std.io",
            name: "stdin_line",
            rust_path: "std::io::stdin",
        },
        StdFn {
            module: "std.sync",
            name: "sleep_ms",
            rust_path: "tokio::time::sleep",
        },
        StdFn {
            module: "std.atomic",
            name: "new_int",
            rust_path: "std::sync::atomic::AtomicI64::new",
        },
        StdFn {
            module: "std.net",
            name: "parse_ip",
            rust_path: "std::net::parse_ip",
        },
        StdFn {
            module: "std.math",
            name: "exp",
            rust_path: "f64::exp",
        },
        StdFn {
            module: "std.math",
            name: "sin",
            rust_path: "f64::sin",
        },
        StdFn {
            module: "std.math",
            name: "cos",
            rust_path: "f64::cos",
        },
        StdFn {
            module: "std.math",
            name: "tanh",
            rust_path: "f64::tanh",
        },
        StdFn {
            module: "std.math",
            name: "sqrt",
            rust_path: "f64::sqrt",
        },
        StdFn {
            module: "std.string",
            name: "contains",
            rust_path: "__crisp_contains",
        },
        StdFn {
            module: "std.string",
            name: "starts_with",
            rust_path: "__crisp_starts_with",
        },
        StdFn {
            module: "std.string",
            name: "ends_with",
            rust_path: "__crisp_ends_with",
        },
        StdFn {
            module: "std.string",
            name: "find",
            rust_path: "__crisp_find",
        },
        StdFn {
            module: "std.string",
            name: "replace",
            rust_path: "__crisp_replace",
        },
        StdFn {
            module: "std.string",
            name: "trim",
            rust_path: "__crisp_trim",
        },
        StdFn {
            module: "std.string",
            name: "split",
            rust_path: "__crisp_split",
        },
        StdFn {
            module: "std.string",
            name: "split_whitespace",
            rust_path: "__crisp_split_whitespace",
        },
        StdFn {
            module: "std.string",
            name: "lines",
            rust_path: "__crisp_lines",
        },
        StdFn {
            module: "std.string",
            name: "to_lower",
            rust_path: "__crisp_to_lower",
        },
        StdFn {
            module: "std.string",
            name: "to_upper",
            rust_path: "__crisp_to_upper",
        },
        StdFn {
            module: "std.string",
            name: "eq_ignore_case",
            rust_path: "__crisp_eq_ignore_case",
        },
        StdFn {
            module: "std.vec",
            name: "join",
            rust_path: "__crisp_join",
        },
        StdFn {
            module: "std.vec",
            name: "sort",
            rust_path: "__crisp_sort",
        },
        StdFn {
            module: "std.vec",
            name: "dedup",
            rust_path: "__crisp_dedup",
        },
        StdFn {
            module: "std.vec",
            name: "windows",
            rust_path: "__crisp_windows",
        },
    ]
}

pub fn stdlib_symbols() -> Vec<Symbol> {
    let span = Span::default();
    let mut out = Vec::new();
    for f in std_functions() {
        out.push(Symbol {
            key: SymbolKey {
                module: f.module.to_string(),
                name: f.name.to_string(),
            },
            kind: SymbolKind::PreludeFn,
            visibility: Visibility::Public,
            span,
            from_prelude: true,
        });
    }
    for (module, types) in [
        ("std.option", ["Option"]),
        ("std.result", ["Result"]),
        ("std.string", ["String"]),
        ("std.vec", ["Vec"]),
        ("std.map", ["HashMap"]),
        ("std.set", ["HashSet"]),
    ] {
        for name in types {
            out.push(Symbol {
                key: SymbolKey {
                    module: module.to_string(),
                    name: name.to_string(),
                },
                kind: SymbolKind::PreludeType,
                visibility: Visibility::Public,
                span,
                from_prelude: true,
            });
        }
    }
    out
}

pub fn stdlib_fn_modules() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for f in std_functions() {
        map.insert(f.name.to_string(), f.module.to_string());
    }
    map
}

pub fn std_rust_path(module: &str, name: &str) -> Option<&'static str> {
    std_functions()
        .iter()
        .find(|f| f.module == module && f.name == name)
        .map(|f| f.rust_path)
}

/// OS / fs prelude items that lower through `CrispError::Thrown` (#151).
pub fn stdlib_is_fallible(name: &str) -> bool {
    matches!(
        name,
        "read_to_string" | "fs_write" | "create_dir_all" | "env_var" | "cwd"
    )
}
