//! v1.14.0: std.string + std.vec prelude (#183, #193).

use crisp_typeck::{TypeChecker, TypeError};
use std::fs;
use std::path::Path;

fn write_crate(dir: &Path, main: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.crp"), main).unwrap();
}

fn expect_err(main: &str) -> TypeError {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(tmp.path(), main);
    TypeChecker::check_crate(tmp.path()).unwrap_err()
}

#[test]
fn e0098_sort_float() {
    let err = expect_err("pub main() = { xs := [1.0]\n    sort(xs)\n    () }");
    assert!(err.to_string().contains("E0098"), "{err}");
}

#[test]
fn e0097_contains_no_eq() {
    let err = expect_err(
        "type Box = { v: int }\npub main() = { b := Box { v: 1 }\n    contains([b], b) }",
    );
    assert!(err.to_string().contains("E0097"), "{err}");
}

#[test]
fn e0099_in_bad_rhs() {
    let err = expect_err("pub main() = 1 in 2");
    assert!(err.to_string().contains("E0099"), "{err}");
}

#[test]
fn strings_example_typechecks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/strings");
    TypeChecker::check_crate(&root).expect("strings example");
}
