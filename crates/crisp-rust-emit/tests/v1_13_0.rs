//! v1.13.0: module-level constants (#185) and literal braces (#181).

use crisp_cir::{CirBuilder, CirConstStorage, CirItem};
use crisp_errors::{ErrorPass, ErrorPassError};
use crisp_rust_emit::{emit_crate, run_tests};
use std::path::PathBuf;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run_example_tests(name: &str, min_runtime: usize) {
    match run_tests(&example(name)) {
        Ok(r) => assert!(
            r.runtime_passed >= min_runtime,
            "{name}: expected >= {min_runtime} runtime tests, got {}",
            r.runtime_passed
        ),
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP {name} run_tests: cargo not on PATH");
        }
        Err(e) => panic!("{name} harness: {e}"),
    }
}

#[test]
fn issue_185_cir_const_storage() {
    let cir = CirBuilder::build_crate(&example("constants")).expect("cir #185");
    let main = cir.modules.iter().find(|m| m.path == "main").expect("main");
    let storage = |want: &str| {
        main.items
            .iter()
            .find_map(|i| match i {
                CirItem::Const { name, storage, .. } if name == want => Some(*storage),
                _ => None,
            })
            .unwrap_or_else(|| panic!("const {want}"))
    };
    assert_eq!(storage("MAX_ITEMS"), CirConstStorage::RustConst);
    assert_eq!(storage("GREETING"), CirConstStorage::RustConst);
    assert_eq!(storage("BANNER"), CirConstStorage::LazyLock);
    assert_eq!(storage("TAU"), CirConstStorage::LazyLock);
    assert_eq!(storage("PRIMES"), CirConstStorage::LazyLock);
}

#[test]
fn issue_185_emit_const_forms_before_functions() {
    let cir = CirBuilder::build_crate(&example("constants")).expect("cir #185");
    let out = emit_crate(&cir);
    eprintln!("#185 lib.rs:\n{}", out.lib_rs);
    let src = &out.lib_rs;
    assert!(src.contains("const MAX_ITEMS: i64 = 3;"), "{src}");
    assert!(src.contains("const PI: f64 = 3.5_f64;"), "{src}");
    assert!(src.contains("const VERBOSE: bool = true;"), "{src}");
    assert!(
        src.contains("const GREETING: &str = \"hello\";"),
        "string const is &str, not to_string:\n{src}"
    );
    assert!(
        src.contains("pub static BANNER: std::sync::LazyLock<String>"),
        "{src}"
    );
    assert!(
        src.contains("for _ in (crate::labels::TAGS).iter()"),
        "vec<str> const loop borrows, no copied/cloned:\n{src}"
    );
    assert!(
        src.contains(
            "static PRIMES: std::sync::LazyLock<Vec<i64>> = std::sync::LazyLock::new(|| vec!["
        ),
        "{src}"
    );
    assert!(src.contains("*TAU"), "scalar LazyLock reads deref:\n{src}");
    let first_fn = src.find("fn describe").expect("describe");
    let last_const = src.find("static PRIMES").expect("PRIMES");
    assert!(last_const < first_fn, "consts before functions:\n{src}");
}

#[test]
fn issue_185_cross_module_const_paths() {
    let cir = CirBuilder::build_crate(&fixture("const_cross_module")).expect("cir #185");
    let out = emit_crate(&cir);
    let limits = out
        .modules
        .iter()
        .find(|(p, _)| p == "cfg.limits")
        .map(|(_, s)| s.as_str())
        .expect("cfg.limits module");
    assert!(limits.contains("pub const LIMIT: i64 = 10;"), "{limits}");
    assert!(
        limits.contains("pub static SCALED: std::sync::LazyLock<i64>"),
        "{limits}"
    );
    assert!(
        out.lib_rs.contains("crate::cfg::limits::LIMIT"),
        "imported const path:\n{}",
        out.lib_rs
    );
}

#[test]
fn issue_185_const_throw_is_rejected() {
    let err = ErrorPass::analyze_crate(&fixture("const_throws")).expect_err("const throws");
    assert!(matches!(err, ErrorPassError::ConstThrows { .. }), "{err}");
    assert!(err.to_string().contains("E0096"), "{err}");
}

#[test]
fn issue_185_runtime_constants() {
    run_example_tests("constants", 4);
}

#[test]
fn issue_181_emit_literal_braces() {
    let cir = CirBuilder::build_crate(&example("literal_braces")).expect("cir #181");
    let out = emit_crate(&cir);
    eprintln!("#181 lib.rs:\n{}", out.lib_rs);
    let src = &out.lib_rs;
    assert!(
        src.contains("fn brace_pair() -> String {\n    \"{}\".to_string()"),
        "`{{{{}}}}` is a plain literal, not format!:\n{src}"
    );
    assert!(
        src.contains("\"{name} {{ }}\".to_string()"),
        "raw string is verbatim:\n{src}"
    );
    assert!(
        src.contains("format!(\"{{ name: {} }}\""),
        "literal braces escaped in format!:\n{src}"
    );
}

#[test]
fn issue_181_runtime_literal_braces() {
    run_example_tests("literal_braces", 4);
}
