//! v1.16.0 regressions (#209-#216).

use crisp_rust_emit::{build_emitted, emit_to_target, run_emitted, run_tests};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn issue_209_catch_submodule_builds() {
    let root = fixture("issue_209_catch_sub");
    match build_emitted(&root) {
        Ok(_) => {}
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP issue_209: {e}");
        }
        Err(e) => panic!("{e}"),
    }
    let out = emit_to_target(&root).expect("emit");
    let util_rs = std::fs::read_to_string(out.out_dir.join("src/util.rs")).expect("util.rs");
    assert!(util_rs.contains("use crate::CrispError"), "{util_rs}");
}

#[test]
fn issue_210_regex_static_in_submodule() {
    let root = fixture("issue_210_regex_sub");
    let out = emit_to_target(&root).expect("emit");
    let util_rs = std::fs::read_to_string(out.out_dir.join("src/util.rs")).expect("util.rs");
    let cargo = std::fs::read_to_string(out.out_dir.join("Cargo.toml")).expect("Cargo.toml");
    assert!(util_rs.contains("__CRISP_RE_0"), "{util_rs}");
    assert!(
        !std::fs::read_to_string(out.out_dir.join("src/main.rs"))
            .unwrap()
            .contains("__CRISP_RE_0"),
        "static should live in util.rs"
    );
    assert!(cargo.contains("regex"), "{cargo}");
    match run_tests(&root) {
        Ok(_r) => {}
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP issue_210 run_tests: {e}");
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn issue_211_casts_and_field_loop() {
    let tmp = tempfile::tempdir().unwrap();
    let main = r#"type Item = { text: str, n: int }

main() = {
    s := "abcdef"
    print(len(chars(s)))
    mid := 65
    print(from_code(mid))
    print(hex(255, 2))
    all := new()
    push(all, Item { text: "a", n: 1 })
    cur := new()
    for it in all {
        t := it.text
        print(t)
        push(cur, it)
    }
    print(len(cur))
}
"#;
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();
    std::fs::write(
        tmp.path().join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    std::fs::write(tmp.path().join("src/main.crp"), main).unwrap();
    match run_emitted(tmp.path()) {
        Ok(out) => {
            assert!(out.contains('6'), "{out:?}");
            assert!(out.contains('A'), "{out:?}");
            assert!(out.contains("ff"), "{out:?}");
        }
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP issue_211: {e}");
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn issue_212_escape_cr_and_len_parens() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();
    std::fs::write(
        tmp.path().join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    std::fs::write(tmp.path().join("src/main.crp"), "main() = print(\"a\\rb\")").unwrap();
    let out = emit_to_target(tmp.path()).expect("emit");
    let main_rs = std::fs::read_to_string(out.out_dir.join("src/main.rs")).unwrap();
    assert!(main_rs.contains("\\r"), "{main_rs}");
    assert!(
        !main_rs.contains("(.len() as i64)"),
        "no redundant parens around len: {main_rs}"
    );
}

#[test]
fn issue_216_open_slice() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();
    std::fs::write(
        tmp.path().join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    std::fs::write(
        tmp.path().join("src/main.crp"),
        "main() = { s := \"abcdef\"\n    print(s[2..])\n    print(char_len(s))\n    print(byte_len(s)) }",
    )
    .unwrap();
    crisp_typeck::TypeChecker::check_crate(tmp.path()).expect("typeck open slice");
    match run_emitted(tmp.path()) {
        Ok(out) => {
            assert!(out.contains("cdef"), "{out:?}");
            assert!(out.contains('6'), "{out:?}");
        }
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP issue_216: {e}");
        }
        Err(e) => panic!("{e}"),
    }
}
