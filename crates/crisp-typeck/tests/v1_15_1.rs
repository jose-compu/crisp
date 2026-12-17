//! v1.15.1 typeck regressions (lacan-scan downstream bugs).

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
fn e0102_invalid_regex_literal_still() {
    let err = expect_err("pub main() = { re := regex(\"[\")\n    () }");
    assert!(err.to_string().contains("E0102"), "{err}");
}

#[test]
fn is_match_wrong_types_still_fails() {
    let err = expect_err("pub main() = { print(is_match(1, \"a\")) }");
    let msg = err.to_string();
    assert!(msg.contains("mismatch") || msg.contains("E00"), "{msg}");
}

#[test]
fn exit_non_int_still_fails() {
    let err = expect_err("pub main() = { exit(\"no\") }");
    let msg = err.to_string();
    assert!(msg.contains("mismatch") || msg.contains("E00"), "{msg}");
}

#[test]
fn vec_field_len_typechecks() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "type Opts = { rules: vec<str> }\n\
         n_rules(opts) = len(opts.rules)\n\
         pub main() = {\n\
             o := Opts { rules: [\"a\", \"b\"] }\n\
             print(n_rules(o))\n\
         }",
    );
    TypeChecker::check_crate(tmp.path()).expect("vec field len");
}

#[test]
fn untyped_id_still_generalizes_like_before() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "id(x) = x\npub main() = { print(id(1)) }",
    );
    TypeChecker::check_crate(tmp.path()).expect("id still generalizes");
}
