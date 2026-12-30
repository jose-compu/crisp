//! v1.18.0: set / map (#180) and opaque extern rust types (#178).

use crisp_rust_emit::{emit_to_target, run_emitted, run_tests};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Examples share `examples/*/target/rust` with other test binaries; serialise here.
static LOCK: Mutex<()> = Mutex::new(());

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn write_crate(dir: &Path, main: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[build]\ntarget = \"rust\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.crp"), main).unwrap();
}

fn run_or_skip(root: &Path) -> Option<String> {
    match run_emitted(root) {
        Ok(out) => Some(out),
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn tests_or_skip(root: &Path) -> Option<usize> {
    match run_tests(root) {
        Ok(r) => Some(r.runtime_passed),
        Err(e) if e.to_string().contains("cargo not on PATH") => {
            eprintln!("SKIP: {e}");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn sets_maps_example_runs_in_sorted_order() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let root = example("sets_maps");
    let out = emit_to_target(&root).expect("emit");
    assert!(
        out.main_rs.contains("::std::collections::HashSet<String>"),
        "{}",
        out.main_rs
    );
    assert!(
        out.main_rs
            .contains("::std::collections::HashMap<String, i64>"),
        "{}",
        out.main_rs
    );
    if let Some(stdout) = run_or_skip(&root) {
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            [
                "a,d,q",
                "3 4",
                "tmp",
                "a,d,q,x",
                "a",
                "false",
                "be=2",
                "not=1",
                "or=1",
                "to=2",
                "maybe: absent",
                "true",
                "true",
                "false"
            ]
        );
    }
    if let Some(n) = tests_or_skip(&root) {
        assert_eq!(n, 3);
    }
}

#[test]
fn set_rebind_copies_when_source_is_used_again() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = {\n    a := set_of([1, 2])\n    b := a\n    insert(b, 3)\n    print(\"{len(a)} {len(b)}\")\n    m := map_new()\n    insert(m, 1, \"one\")\n    n := m\n    remove(n, 1)\n    print(\"{len(m)} {len(n)}\")\n    print(get_or(m, 1, \"none\"))\n    print(get_or(n, 1, \"none\"))\n}",
    );
    let out = emit_to_target(tmp.path()).expect("emit");
    assert!(
        out.main_rs.contains("let mut b = a.clone()"),
        "{}",
        out.main_rs
    );
    if let Some(stdout) = run_or_skip(tmp.path()) {
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            ["2 3", "1 0", "one", "none"]
        );
    }
}

#[test]
fn sets_inside_vec_and_map_values() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = {\n    scopes := new()\n    push(scopes, set_of([\"x\"]))\n    print(contains(scopes[0], \"x\"))\n    m := map_new()\n    insert(m, \"f\", set_of([\"y\", \"z\"]))\n    match get(m, \"f\") {\n        some(s) -> print(len(s))\n        none -> print(0)\n    }\n}",
    );
    if let Some(stdout) = run_or_skip(tmp.path()) {
        assert_eq!(stdout.lines().collect::<Vec<_>>(), ["true", "2"]);
    }
}

#[test]
fn programs_without_sets_emit_no_collections() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let out = emit_to_target(&example("hello")).expect("emit");
    assert!(
        !out.main_rs.contains("std::collections::Hash"),
        "{}",
        out.main_rs
    );
}

#[test]
fn opaque_handle_example_passes_tree_by_reference() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let root = example("opaque_handle");
    let out = emit_to_target(&root).expect("emit");
    assert!(
        out.main_rs.contains("tree: &toy_ast::Tree"),
        "{}",
        out.main_rs
    );
    assert!(
        out.main_rs.contains("toy_ast::root_kind(&("),
        "{}",
        out.main_rs
    );
    assert!(!out.main_rs.contains("tree.clone()"), "{}", out.main_rs);
    if let Some(stdout) = run_or_skip(&root) {
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            [
                "module",
                "agent.flow",
                "7",
                "tainted: prompt,q",
                "AIS301-style sink at line 7",
                "empty"
            ]
        );
    }
    if let Some(n) = tests_or_skip(&root) {
        assert_eq!(n, 2);
    }
}
