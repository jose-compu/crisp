//! v1.16.1 patch typechecker regression tests (#223, #225).

use crisp_typeck::{Ty, TypeChecker, TypeError};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_crate(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("crisp_v1161_ty_{name}_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("crisp.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
    )
    .unwrap();
    for (rel, body) in files {
        let p = dir.join("src").join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, body).unwrap();
    }
    dir
}

#[test]
fn issue_223_private_record_in_other_module_not_ambiguous() {
    let dir = temp_crate(
        "i223_ok",
        &[
            (
                "finding.crp",
                "pub type Finding = { id: str, line: int }\npub line_of(f: Finding) -> int = f.line\n",
            ),
            (
                "ci.crp",
                "type Hit = { line: int, detail: str }\nscan() -> Hit = Hit { line: 2, detail: \"x\" }\nfirst_hit(h) = h.line\npub first() -> int = first_hit(scan())\n",
            ),
            (
                "main.crp",
                "use finding { Finding, line_of }\nuse ci { first }\npub main() = {\n    print(first())\n    print(line_of(Finding { id: \"A\", line: 3 }))\n}\n",
            ),
        ],
    );
    let typed = TypeChecker::check_crate(&dir).expect("should typecheck without E0043");
    assert_eq!(
        typed.signatures.get("ci::first").map(|s| &s.ret),
        Some(&Ty::Int)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_223_same_module_shared_field_still_ambiguous() {
    let dir = temp_crate(
        "i223_ambig",
        &[(
            "main.crp",
            "type A = { line: int }\ntype B = { line: int }\nf(x) = x.line\npub main() = print(f(A { line: 1 }))\n",
        )],
    );
    let err = TypeChecker::check_crate(&dir).unwrap_err();
    assert!(
        matches!(err, TypeError::AmbiguousField { ref field, .. } if field == "line"),
        "expected AmbiguousField for line, got: {err}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_225_u128_literal_const_is_rust_const() {
    let dir = temp_crate(
        "i225_const",
        &[(
            "main.crp",
            "BIG = 14313749767032793493\nFNV128 = 144066263297769815596495629667062367629\npub main() = print(BIG)\n",
        )],
    );
    let typed = TypeChecker::check_crate(&dir).expect("u128 consts should typecheck");
    assert!(typed.literal_consts.contains("main::BIG"));
    assert!(typed.literal_consts.contains("main::FNV128"));
    let _ = fs::remove_dir_all(&dir);
}
