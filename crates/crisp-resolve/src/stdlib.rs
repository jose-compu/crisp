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
        StdFn {
            module: "std.prelude",
            name: "hex",
            rust_path: "__crisp_hex",
        },
        StdFn {
            module: "std.char",
            name: "chars",
            rust_path: "__crisp_chars",
        },
        StdFn {
            module: "std.char",
            name: "code",
            rust_path: "__crisp_code",
        },
        StdFn {
            module: "std.char",
            name: "from_code",
            rust_path: "__crisp_from_code",
        },
        StdFn {
            module: "std.char",
            name: "is_ascii",
            rust_path: "__crisp_char_is_ascii",
        },
        StdFn {
            module: "std.char",
            name: "is_alphanumeric",
            rust_path: "__crisp_char_is_alphanumeric",
        },
        StdFn {
            module: "std.char",
            name: "is_whitespace",
            rust_path: "__crisp_char_is_whitespace",
        },
        StdFn {
            module: "std.char",
            name: "is_control",
            rust_path: "__crisp_char_is_control",
        },
        StdFn {
            module: "std.regex",
            name: "regex",
            rust_path: "__crisp_regex_new",
        },
        StdFn {
            module: "std.regex",
            name: "is_match",
            rust_path: "__crisp_regex_is_match",
        },
        StdFn {
            module: "std.regex",
            name: "find_line",
            rust_path: "__crisp_regex_find_line",
        },
        StdFn {
            module: "std.regex",
            name: "match_line",
            rust_path: "__crisp_regex_match_line",
        },
        StdFn {
            module: "std.regex",
            name: "regex_find",
            rust_path: "__crisp_regex_find",
        },
        StdFn {
            module: "std.regex",
            name: "captures",
            rust_path: "__crisp_regex_captures",
        },
        StdFn {
            module: "std.regex",
            name: "capture_name",
            rust_path: "__crisp_regex_capture_name",
        },
        StdFn {
            module: "std.regex",
            name: "replace_all",
            rust_path: "__crisp_regex_replace_all",
        },
        StdFn {
            module: "std.string",
            name: "char_len",
            rust_path: "__crisp_char_len",
        },
        StdFn {
            module: "std.string",
            name: "byte_len",
            rust_path: "__crisp_byte_len",
        },
        StdFn {
            module: "std.json",
            name: "parse_json",
            rust_path: "__crisp_json_parse",
        },
        StdFn {
            module: "std.json",
            name: "get",
            rust_path: "__crisp_json_get",
        },
        StdFn {
            module: "std.json",
            name: "set",
            rust_path: "__crisp_json_set",
        },
        StdFn {
            module: "std.json",
            name: "push",
            rust_path: "__crisp_json_push",
        },
        StdFn {
            module: "std.json",
            name: "len",
            rust_path: "__crisp_json_len",
        },
        StdFn {
            module: "std.json",
            name: "to_json",
            rust_path: "__crisp_json_to_string",
        },
        StdFn {
            module: "std.json",
            name: "to_json_pretty",
            rust_path: "__crisp_json_to_string_pretty",
        },
        StdFn {
            module: "std.json",
            name: "json_escape",
            rust_path: "__crisp_json_escape",
        },
        StdFn {
            module: "std.json",
            name: "keys",
            rust_path: "__crisp_json_keys",
        },
        StdFn {
            module: "std.json",
            name: "values",
            rust_path: "__crisp_json_values",
        },
        StdFn {
            module: "std.json",
            name: "get_index",
            rust_path: "__crisp_json_get_index",
        },
        StdFn {
            module: "std.json",
            name: "as_str",
            rust_path: "__crisp_json_as_str",
        },
        StdFn {
            module: "std.json",
            name: "as_int",
            rust_path: "__crisp_json_as_int",
        },
        StdFn {
            module: "std.json",
            name: "as_bool",
            rust_path: "__crisp_json_as_bool",
        },
        StdFn {
            module: "std.json",
            name: "is_object",
            rust_path: "__crisp_json_is_object",
        },
        StdFn {
            module: "std.json",
            name: "is_array",
            rust_path: "__crisp_json_is_array",
        },
        StdFn {
            module: "std.json",
            name: "is_string",
            rust_path: "__crisp_json_is_string",
        },
        StdFn {
            module: "std.json",
            name: "is_number",
            rust_path: "__crisp_json_is_number",
        },
        StdFn {
            module: "std.json",
            name: "is_bool",
            rust_path: "__crisp_json_is_bool",
        },
        StdFn {
            module: "std.json",
            name: "is_null",
            rust_path: "__crisp_json_is_null",
        },
        StdFn {
            module: "std.json",
            name: "json_object",
            rust_path: "__crisp_json_object",
        },
        StdFn {
            module: "std.json",
            name: "json_array",
            rust_path: "__crisp_json_array",
        },
        StdFn {
            module: "std.fs",
            name: "walk",
            rust_path: "__crisp_walk",
        },
        StdFn {
            module: "std.fs",
            name: "walk_excluding",
            rust_path: "__crisp_walk_excluding",
        },
        StdFn {
            module: "std.fs",
            name: "metadata",
            rust_path: "__crisp_metadata",
        },
        StdFn {
            module: "std.fs",
            name: "file_info",
            rust_path: "__crisp_file_info",
        },
        StdFn {
            module: "std.path",
            name: "basename",
            rust_path: "__crisp_basename",
        },
        StdFn {
            module: "std.path",
            name: "extension",
            rust_path: "__crisp_extension",
        },
        StdFn {
            module: "std.path",
            name: "dirname",
            rust_path: "__crisp_dirname",
        },
        StdFn {
            module: "std.path",
            name: "strip_prefix",
            rust_path: "__crisp_strip_prefix",
        },
        StdFn {
            module: "std.path",
            name: "canonicalize",
            rust_path: "__crisp_canonicalize",
        },
        StdFn {
            module: "std.path",
            name: "normalize_slashes",
            rust_path: "__crisp_normalize_slashes",
        },
        StdFn {
            module: "std.process",
            name: "argv",
            rust_path: "__crisp_argv",
        },
        StdFn {
            module: "std.process",
            name: "exit",
            rust_path: "__crisp_exit",
        },
        StdFn {
            module: "std.process",
            name: "eprint",
            rust_path: "__crisp_eprint",
        },
        StdFn {
            module: "std.env",
            name: "pkg_version",
            rust_path: "__crisp_pkg_version",
        },
        StdFn {
            module: "std.process",
            name: "run",
            rust_path: "__crisp_run",
        },
        StdFn {
            module: "std.process",
            name: "run_capped",
            rust_path: "__crisp_run_capped",
        },
        StdFn {
            module: "std.toml",
            name: "parse_toml",
            rust_path: "__crisp_parse_toml",
        },
        StdFn {
            module: "std.yaml",
            name: "parse_yaml",
            rust_path: "__crisp_parse_yaml",
        },
        StdFn {
            module: "std.fs",
            name: "read_bytes",
            rust_path: "__crisp_read_bytes",
        },
        StdFn {
            module: "std.bytes",
            name: "bytes_of",
            rust_path: "__crisp_bytes_of",
        },
        StdFn {
            module: "std.bytes",
            name: "utf8",
            rust_path: "__crisp_utf8",
        },
        StdFn {
            module: "std.bytes",
            name: "utf8_lossy",
            rust_path: "__crisp_utf8_lossy",
        },
        StdFn {
            module: "std.bytes",
            name: "starts_with_bytes",
            rust_path: "__crisp_starts_with_bytes",
        },
        StdFn {
            module: "std.bytes",
            name: "find_bytes",
            rust_path: "__crisp_find_bytes",
        },
        StdFn {
            module: "std.bytes",
            name: "u16_le",
            rust_path: "__crisp_u16_le",
        },
        StdFn {
            module: "std.bytes",
            name: "u32_le",
            rust_path: "__crisp_u32_le",
        },
        StdFn {
            module: "std.bytes",
            name: "u64_le",
            rust_path: "__crisp_u64_le",
        },
        StdFn {
            module: "std.bytes",
            name: "u16_be",
            rust_path: "__crisp_u16_be",
        },
        StdFn {
            module: "std.bytes",
            name: "u32_be",
            rust_path: "__crisp_u32_be",
        },
        StdFn {
            module: "std.bytes",
            name: "u64_be",
            rust_path: "__crisp_u64_be",
        },
        StdFn {
            module: "std.bytes",
            name: "base64_encode",
            rust_path: "__crisp_base64_encode",
        },
        StdFn {
            module: "std.bytes",
            name: "base64_decode",
            rust_path: "__crisp_base64_decode",
        },
        StdFn {
            module: "std.bytes",
            name: "hex_encode",
            rust_path: "__crisp_hex_encode",
        },
        StdFn {
            module: "std.bytes",
            name: "hex_decode",
            rust_path: "__crisp_hex_decode",
        },
        StdFn {
            module: "std.collections",
            name: "set_new",
            rust_path: "__crisp_coll_set_new",
        },
        StdFn {
            module: "std.collections",
            name: "set_of",
            rust_path: "__crisp_coll_set_of",
        },
        StdFn {
            module: "std.collections",
            name: "map_new",
            rust_path: "__crisp_coll_map_new",
        },
        StdFn {
            module: "std.collections",
            name: "insert",
            rust_path: "__crisp_coll_insert",
        },
        StdFn {
            module: "std.collections",
            name: "remove",
            rust_path: "__crisp_coll_remove",
        },
        StdFn {
            module: "std.collections",
            name: "get_or",
            rust_path: "__crisp_coll_get_or",
        },
        StdFn {
            module: "std.collections",
            name: "to_vec",
            rust_path: "__crisp_coll_to_vec",
        },
        StdFn {
            module: "std.collections",
            name: "union",
            rust_path: "__crisp_coll_union",
        },
        StdFn {
            module: "std.collections",
            name: "intersect",
            rust_path: "__crisp_coll_intersect",
        },
        StdFn {
            module: "std.collections",
            name: "difference",
            rust_path: "__crisp_coll_difference",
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
