use crisp_ownership::OwnershipPass;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn field_loop_it_gets_auto_clone() {
    let result = OwnershipPass::analyze_crate(&fixture("field_loop")).expect("own");
    let main = result.get("main", "main").expect("main sig");
    assert!(
        main.auto_clones.iter().any(|a| a.binding == "it"),
        "auto_clones={:?}",
        main.auto_clones
    );
}
