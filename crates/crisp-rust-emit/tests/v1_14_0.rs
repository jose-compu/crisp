//! v1.14.0 emit e2e (#183, #193).

use crisp_cir::CirBuilder;
use crisp_rust_emit::{collect_tests, emit_test_module_with_cir, run_tests};
use std::path::PathBuf;

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn run_example_tests(name: &str, min: usize) {
    match run_tests(&example(name)) {
        Ok(r) => assert!(
            r.runtime_passed >= min,
            "{name}: runtime {} < {}",
            r.runtime_passed,
            min
        ),
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP {name}: {e}");
        }
        Err(e) => panic!("{name}: {e}"),
    }
}

#[test]
fn issue_183_strings_emit_shape() {
    let root = example("strings");
    let cir = CirBuilder::build_crate(&root).expect("cir");
    let tests = collect_tests(&root).expect("collect");
    let rust = emit_test_module_with_cir(&root, &tests, Some(&cir));
    eprintln!("strings tests emit:\n{rust}");
    assert!(rust.contains(".contains("), "{rust}");
    assert!(rust.contains(".find("), "{rust}");
    assert!(
        rust.contains("is_char_boundary") || rust.contains("__crisp_char_slice"),
        "{rust}"
    );
    run_example_tests("strings", 10);
}

#[test]
fn issue_193_vec_helpers_emit_shape() {
    let root = example("vec_helpers");
    let cir = CirBuilder::build_crate(&root).expect("cir");
    let tests = collect_tests(&root).expect("collect");
    let rust = emit_test_module_with_cir(&root, &tests, Some(&cir));
    eprintln!("vec_helpers tests emit:\n{rust}");
    assert!(rust.contains(".iter().any("), "{rust}");
    run_example_tests("vec_helpers", 5);
}
