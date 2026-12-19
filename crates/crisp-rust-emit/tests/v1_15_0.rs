//! v1.15.0 emit e2e (#186, #184, #191, #169).

use crisp_cir::CirBuilder;
use crisp_rust_emit::{emit_to_target, run_tests};
use std::path::PathBuf;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

#[test]
fn issue_186_bits_emit_shape() {
    let root = example("bits");
    let out = emit_to_target(&root).expect("emit bits");
    let main_rs = std::fs::read_to_string(out.out_dir.join("src/main.rs")).unwrap();
    assert!(
        main_rs.contains("wrapping_mul") || main_rs.contains("*%"),
        "{main_rs}"
    );
    assert!(
        main_rs.contains("__crisp_hex") || main_rs.contains("format!("),
        "{main_rs}"
    );
}

#[test]
fn issue_184_regex_lazylock_hoist() {
    let root = example("regex");
    let cir = CirBuilder::build_crate(&root).expect("cir");
    let out = emit_to_target(&root).expect("emit");
    let main_rs = std::fs::read_to_string(out.out_dir.join("src/main.rs")).unwrap();
    let cargo = std::fs::read_to_string(out.out_dir.join("Cargo.toml")).unwrap();
    assert!(!cir.regex_statics.is_empty());
    assert!(main_rs.contains("LazyLock"), "{main_rs}");
    assert!(cargo.contains("regex"), "{cargo}");
}

#[test]
fn issue_191_json_deps_and_push_len() {
    let root = example("json_rw");
    let out = emit_to_target(&root).expect("emit json_rw");
    let main_rs = std::fs::read_to_string(out.out_dir.join("src/main.rs")).unwrap();
    let cargo = std::fs::read_to_string(out.out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("serde_json"), "{cargo}");
    assert!(main_rs.contains("as_array_mut"), "{main_rs}");
}

#[test]
fn issue_169_vec_len_emit_shape() {
    let root = example("stdlib_smoke");
    let out = emit_to_target(&root).expect("emit stdlib_smoke");
    let main_rs = std::fs::read_to_string(out.out_dir.join("src/main.rs")).unwrap();
    assert!(main_rs.contains(".len() as i64"), "{main_rs}");
    assert!(!main_rs.contains("(.len() as i64)"), "{main_rs}");
    assert!(
        !main_rs.contains("as_array().map(|a| a.len()"),
        "vec len must not lower as json: {main_rs}"
    );
}

#[test]
fn v1_15_unicode_runtime_tests() {
    match run_tests(&example("unicode")) {
        Ok(r) => assert!(r.runtime_passed >= 1, "passed={}", r.runtime_passed),
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP: {e}");
        }
        Err(e) => panic!("{e}"),
    }
}
