//! v1.15.1 patch: regex, vec/json dispatch, exit, harness (lacan-scan downstream).

use crisp_rust_emit::emit_to_target;
use std::path::{Path, PathBuf};
use std::process::Command;

fn patch_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join("v1_15_1")
        .join(name)
}

fn rustc_builds(root: &Path) -> String {
    let out = emit_to_target(root).expect("emit");
    let rust_dir = out.out_dir;
    let status = Command::new("cargo")
        .args(["build", "--quiet"])
        .current_dir(&rust_dir)
        .status()
        .expect("cargo build");
    assert!(
        status.success(),
        "rustc build failed for {}",
        root.display()
    );
    std::fs::read_to_string(rust_dir.join("src/main.rs")).unwrap()
}

#[test]
fn v1_15_1_regex_bind_and_match() {
    let main_rs = rustc_builds(&patch_fixture("regex_bind"));
    assert!(main_rs.contains(").clone()") || main_rs.contains(").is_match("));
    assert!(!main_rs.contains("*__CRISP_RE_"));
}

#[test]
fn v1_15_1_vec_field_len() {
    let main_rs = rustc_builds(&patch_fixture("vec_field_len"));
    assert!(!main_rs.contains("as_array"));
    assert!(main_rs.contains(".len() as i64)"));
}

#[test]
fn v1_15_1_find_line_no_early_return() {
    let main_rs = rustc_builds(&patch_fixture("find_line"));
    assert!(!main_rs.contains("return (i as i64)"));
    assert!(main_rs.contains("found"));
}

#[test]
fn v1_15_1_exit_main_not_generic() {
    let main_rs = rustc_builds(&patch_fixture("exit_die"));
    assert!(!main_rs.contains("main<T"));
}

#[test]
fn v1_15_1_len_comparison_precedence() {
    let main_rs = rustc_builds(&patch_fixture("len_cmp"));
    assert!(main_rs.contains(".len() as i64) <"));
}
