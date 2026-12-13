//! v1.13.0: module-level constants (#185).

use crisp_typeck::{Ty, TypeChecker, TypeError};
use std::fs;
use std::path::{Path, PathBuf};

fn example(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../examples/{name}"))
}

fn write_crate(dir: &Path, files: &[(&str, &str)]) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    for (name, src) in files {
        let path = dir.join("src").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, src).unwrap();
    }
}

fn check(files: &[(&str, &str)]) -> Result<crisp_typeck::TypedCrate, TypeError> {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(tmp.path(), files);
    TypeChecker::check_crate(tmp.path())
}

#[test]
fn issue_185_example_constants_typecheck() {
    let typed = TypeChecker::check_crate(&example("constants")).expect("constants");
    assert_eq!(typed.consts.get("main::MAX_ITEMS"), Some(&Ty::Int));
    assert_eq!(typed.consts.get("main::TAU"), Some(&Ty::Float));
    assert_eq!(typed.consts.get("main::GREETING"), Some(&Ty::Str));
    assert!(typed.literal_consts.contains("main::MAX_ITEMS"));
    assert!(!typed.literal_consts.contains("main::TAU"));
}

#[test]
fn issue_185_const_used_in_function() {
    let typed = check(&[(
        "main.crp",
        "LIMIT = 10\ncheck(n) = n < LIMIT\npub main() = print(check(3))\n",
    )])
    .expect("typecheck");
    let sig = typed.signatures.get("main::check").expect("check sig");
    assert_eq!(sig.params[0].1, Ty::Int);
}

#[test]
fn issue_185_later_const_may_use_earlier() {
    check(&[("main.crp", "A = 2\nB = A * 3\npub main() = print(B)\n")]).expect("B uses A");
}

#[test]
fn issue_185_forward_reference_errors() {
    let err =
        check(&[("main.crp", "A = B\nB = 1\npub main() = print(A)\n")]).expect_err("forward ref");
    assert!(matches!(err, TypeError::UnknownName { .. }), "{err}");
}

#[test]
fn issue_185_self_reference_errors() {
    let err = check(&[("main.crp", "A = A + 1\npub main() = print(A)\n")]).expect_err("cycle");
    assert!(matches!(err, TypeError::UnknownName { .. }), "{err}");
}

#[test]
fn issue_185_assign_to_const_errors() {
    let err = check(&[(
        "main.crp",
        "A = 1\npub main() = {\n    A = 2\n    print(A)\n}\n",
    )])
    .expect_err("assign");
    assert!(matches!(err, TypeError::ConstAssign { .. }), "{err}");
    assert!(err.to_string().contains("E0095"), "{err}");
}

#[test]
fn issue_185_local_may_shadow_const() {
    check(&[(
        "main.crp",
        "A = 1\npub main() = {\n    A mut:= 5\n    A = 6\n    print(A)\n}\n",
    )])
    .expect("local shadows const");
}

#[test]
fn issue_185_imported_const_assign_errors() {
    let err = check(&[
        ("cfg.crp", "pub LIMIT = 3\n"),
        (
            "main.crp",
            "use cfg { LIMIT }\npub main() = {\n    LIMIT = 4\n    print(LIMIT)\n}\n",
        ),
    ])
    .expect_err("assign imported");
    assert!(matches!(err, TypeError::ConstAssign { .. }), "{err}");
}

#[test]
fn issue_185_pub_const_import_across_modules() {
    let typed = check(&[
        ("cfg.crp", "pub LIMIT = 3\nhidden = 1\n"),
        (
            "main.crp",
            "use cfg { LIMIT }\npub main() = print(LIMIT + 1)\n",
        ),
    ])
    .expect("import const");
    assert_eq!(typed.consts.get("cfg::LIMIT"), Some(&Ty::Int));
}

#[test]
fn issue_185_private_const_import_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        &[
            ("cfg.crp", "hidden = 1\n"),
            (
                "main.crp",
                "use cfg { hidden }\npub main() = print(hidden)\n",
            ),
        ],
    );
    let err = TypeChecker::check_crate(tmp.path()).expect_err("private");
    assert!(err.to_string().contains("E0036"), "{err}");
}

#[test]
fn issue_185_duplicate_const_is_e0034() {
    let err = check(&[("main.crp", "A = 1\nA = 2\npub main() = print(A)\n")]).expect_err("dup");
    assert!(err.to_string().contains("E0034"), "{err}");
}
