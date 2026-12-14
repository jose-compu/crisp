//! v1.15.0: bitwise, fixed-width ints, char, regex, json, fs, process (#186-#191).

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
fn e0100_shift_out_of_range() {
    let err = expect_err("pub main() = { x := (1 as u8) << 8\n    () }");
    assert!(err.to_string().contains("E0100"), "{err}");
}

#[test]
fn e0102_invalid_regex() {
    let err = expect_err("pub main() = { re := regex(\"[\")\n    () }");
    assert!(err.to_string().contains("E0102"), "{err}");
}

#[test]
fn v1_15_examples_typecheck() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["bits", "unicode", "regex", "json_rw", "walk", "process"] {
        TypeChecker::check_crate(&base.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn issue_169_vec_len_not_json() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "pub main() = { xs := new()\n    push(xs, 1)\n    assert_eq(len(xs), 1) }",
    );
    TypeChecker::check_crate(tmp.path()).expect("vec len/push");
}
