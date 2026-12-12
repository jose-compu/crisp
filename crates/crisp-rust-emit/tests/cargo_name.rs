//! E2E: optional `cargo_name` only changes emitted Cargo `[package].name`.

use crisp_cir::CirBuilder;
use crisp_manifest::read_manifest;
use crisp_rust_emit::{PipelineError, build_emitted, emit_to_target};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

static FIXTURE_EMIT: Mutex<()> = Mutex::new(());

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn package_name_in_cargo_toml(cargo_toml: &str) -> String {
    let mut in_package = false;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if t == "[package]" {
            in_package = true;
            continue;
        }
        if in_package && t.starts_with('[') {
            break;
        }
        if in_package && t.starts_with("name = ") {
            return t
                .trim_start_matches("name = ")
                .trim()
                .trim_matches('"')
                .to_string();
        }
    }
    panic!("no [package].name in:\n{cargo_toml}");
}

fn bin_name_in_cargo_toml(cargo_toml: &str) -> String {
    let mut in_bin = false;
    for line in cargo_toml.lines() {
        let t = line.trim();
        if t == "[[bin]]" {
            in_bin = true;
            continue;
        }
        if in_bin && t.starts_with('[') {
            break;
        }
        if in_bin && t.starts_with("name = ") {
            return t
                .trim_start_matches("name = ")
                .trim()
                .trim_matches('"')
                .to_string();
        }
    }
    panic!("no [[bin]].name in:\n{cargo_toml}");
}

#[test]
fn cargo_name_emits_distinct_package_and_bin_names() {
    let _guard = FIXTURE_EMIT.lock().unwrap_or_else(|p| p.into_inner());
    let root = fixture("cargo_name");
    let manifest = read_manifest(&root).expect("manifest");
    assert_eq!(manifest.name, "foo");
    assert_eq!(manifest.cargo_package_name(), "foo-cli");

    let cir = CirBuilder::build_crate(&root).expect("cir");
    assert_eq!(cir.package_name, "foo");

    let out = emit_to_target(&root).expect("emit");
    let cargo = fs::read_to_string(out.out_dir.join("Cargo.toml")).expect("Cargo.toml");
    assert_eq!(package_name_in_cargo_toml(&cargo), "foo-cli");
    assert_eq!(bin_name_in_cargo_toml(&cargo), "foo");

    match build_emitted(&root) {
        Ok(_) => {}
        Err(PipelineError::ToolchainUnavailable) => {
            eprintln!("SKIP build: cargo not on PATH");
        }
        Err(e) => panic!("build: {e}"),
    }
}

#[test]
fn omitting_cargo_name_keeps_package_name_same_as_crisp_name() {
    let _guard = FIXTURE_EMIT.lock().unwrap_or_else(|p| p.into_inner());
    let root = fixture("cargo_name_default");
    let manifest = read_manifest(&root).expect("manifest");
    assert!(manifest.cargo_name.is_none());
    assert_eq!(manifest.cargo_package_name(), "bar");

    let out = emit_to_target(&root).expect("emit");
    let cargo = fs::read_to_string(out.out_dir.join("Cargo.toml")).expect("Cargo.toml");
    assert_eq!(package_name_in_cargo_toml(&cargo), "bar");
    assert_eq!(bin_name_in_cargo_toml(&cargo), "bar");
}
