//! v1.18.1 patch regression tests (#230 through #234).

use crisp_rust_emit::{emit_to_target, run_tests};
use crisp_typeck::TypeChecker;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_crate(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("crisp_v1181_{name}_{}_{n}", std::process::id()));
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

fn build_and_run(root: &Path) -> (String, String) {
    let out = emit_to_target(root).expect("emit");
    let rust_dir = out.out_dir;
    let build = Command::new("cargo")
        .args(["build", "--quiet"])
        .current_dir(&rust_dir)
        .output()
        .expect("cargo build");
    assert!(
        build.status.success(),
        "cargo build failed for {}:\n{}",
        root.display(),
        String::from_utf8_lossy(&build.stderr)
    );
    let main_rs = fs::read_to_string(rust_dir.join("src/main.rs")).unwrap();
    let run = Command::new("cargo")
        .args(["run", "--quiet"])
        .current_dir(&rust_dir)
        .output()
        .expect("cargo run");
    assert!(
        run.status.success(),
        "cargo run failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    (main_rs, String::from_utf8_lossy(&run.stdout).into_owned())
}

/// Returns the diagnostic when the type checker rejects the program, or the rustc
/// error when the generated Rust does not compile. Panics if both succeed.
fn check_err(name: &str, main: &str) -> String {
    let dir = temp_crate(name, &[("main.crp", main)]);
    if let Err(e) = TypeChecker::check_crate(&dir) {
        let _ = fs::remove_dir_all(&dir);
        return e.to_string();
    }
    let out = emit_to_target(&dir).expect("emit");
    let build = Command::new("cargo")
        .args(["build", "--quiet"])
        .current_dir(&out.out_dir)
        .output()
        .expect("cargo build");
    let _ = fs::remove_dir_all(&dir);
    assert!(!build.status.success(), "expected {name} to be rejected");
    String::from_utf8_lossy(&build.stderr).into_owned()
}

// #230: std.bytes and crate-root helpers from a submodule.
#[test]
fn issue_230_bytes_helpers_visible_in_submodule() {
    let dir = temp_crate(
        "i230",
        &[
            (
                "sub/reader.crp",
                r#"pub header(path: str) -> str = match read_bytes(path, 64) {
    some(b) -> {
        v := match u32_le(b, 0) {
            some(x) -> x
            none -> 0
        }
        utf8_lossy(b) ++ hex_encode(b) ++ "{v}"
    }
    none -> "unreadable"
}

pub files(p: str) -> int = len(walk(p))
"#,
            ),
            (
                "main.crp",
                r#"use sub.reader { header, files }

pub main() = {
    print(header("crisp.toml"))
    print(files(".") >= 1)
}
"#,
            ),
        ],
    );
    let (_, stdout) = build_and_run(&dir);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    // The emitted binary runs from target/rust, so the relative path is not found there.
    assert!(
        lines[0] == "unreadable" || lines[0].starts_with("[package]"),
        "{stdout}"
    );
    assert_eq!(lines[1], "true");
    let sub = fs::read_to_string(dir.join("target/rust/src/sub/reader.rs")).unwrap();
    assert!(sub.contains("crate::__crisp_read_bytes"), "{sub}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_230_get_or_on_if_and_match_receivers() {
    let dir = temp_crate(
        "i230b",
        &[(
            "main.crp",
            r#"mk() -> map<str, str> = {
    m := map_new()
    insert(m, "a", "1")
    m
}

pub main() = {
    print(get_or(if true { mk() } else { mk() }, "a", "missing"))
    print(get_or(match some(mk()) { some(m) -> m none -> mk() }, "zz", "missing"))
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["1", "missing"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_230_negative_read_bytes_wrong_type() {
    let err = check_err("i230n", "main() = {\n    print(read_bytes(3, 4))\n}\n");
    assert!(!err.is_empty());
}

// #231: json predicates in if conditions.
#[test]
fn issue_231_json_predicates_in_if_conditions() {
    let dir = temp_crate(
        "i231",
        &[(
            "main.crp",
            r#"pub main() = {
    match parse_json("[1]") {
        some(v) -> {
            if is_object(v) { print("object") }
            if is_array(v) { print("array") }
            if is_string(v) { print("string") }
            if is_number(v) { print("number") }
            if is_null(v) { print("null") }
            print(is_object(v))
        }
        none -> print("bad")
    }
}
"#,
        )],
    );
    let (main_rs, stdout) = build_and_run(&dir);
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["array", "false"]);
    assert!(main_rs.contains("(&v).is_array()"), "{main_rs}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_231_negative_is_object_on_str() {
    let err = check_err(
        "i231n",
        "main() = {\n    if is_object(\"x\") {\n        print(1)\n    }\n}\n",
    );
    assert!(!err.is_empty());
}

// #232: keys / values on maps from if or match.
#[test]
fn issue_232_keys_on_map_from_if_or_match() {
    let dir = temp_crate(
        "i232",
        &[(
            "main.crp",
            r#"mk() -> map<str, str> = {
    m := map_new()
    insert(m, "b", "2")
    insert(m, "a", "1")
    m
}

pub main() = {
    print(join(keys(if true { mk() } else { mk() }), ","))
    print(join(values(match some(mk()) { some(m) -> m none -> mk() }), ","))
    match parse_json("[]") {
        some(v) -> print(keys(v))
        none -> print("bad")
    }
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["a,b", "1,2", "[]"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_232_negative_keys_on_int() {
    let err = check_err("i232n", "main() = {\n    print(keys(3))\n}\n");
    assert!(!err.is_empty());
}

// #233: slice bounds with arithmetic.
#[test]
fn issue_233_slice_upper_bound_expression() {
    let dir = temp_crate(
        "i233",
        &[(
            "main.crp",
            r#"off(b: bytes) -> int = 4

pub main() = {
    b := bytes_of("GGUFabcdef")
    p1 := off(b)
    n := len(b) - 7
    print(utf8_lossy(b[p1..p1 + n]))
    xs := [1, 2, 3, 4, 5, 6, 7, 8]
    print(xs[p1..p1 + n])
}

test "slice bounds in tests" = {
    b := bytes_of("GGUFabcdef")
    p1 := 4
    n := 3
    assert_eq(utf8_lossy(b[p1..p1 + n]), "abc")
}
"#,
        )],
    );
    let (main_rs, stdout) = build_and_run(&dir);
    assert_eq!(stdout.lines().collect::<Vec<_>>(), ["abc", "[5, 6, 7]"]);
    assert!(main_rs.contains("(p1 + n) as usize"), "{main_rs}");
    let report = run_tests(&dir).expect("crisp test should pass");
    assert_eq!(report.runtime_passed, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_233_negative_slice_of_int() {
    let err = check_err("i233n", "main() = {\n    x := 5\n    print(x[0..1])\n}\n");
    assert!(!err.is_empty());
}

// #234: some(...) owned payload and get on a local json.
#[test]
fn issue_234_some_of_temporaries_and_get_on_local_json() {
    let dir = temp_crate(
        "i234",
        &[(
            "main.crp",
            r#"wrap(parts: vec<str>) -> ?str = some(join(parts, ","))

wrap_trim(s: str) -> ?str = some(trim(s))

wrap_str(s: str) -> ?str = some(s)

wrap_int(n: int) -> ?int = some(n)

probe(text: str) -> str = {
    v := match parse_json(text) {
        some(x) -> x
        none -> json_object([], [])
    }
    match get(v, "k") {
        some(x) -> "found"
        none -> "absent"
    }
}

pub main() = {
    match wrap(["a", "b"]) {
        some(s) -> print(s)
        none -> print("none")
    }
    match wrap_trim("  x ") {
        some(s) -> print(s)
        none -> print("none")
    }
    s := "keep"
    match wrap_str(s) {
        some(x) -> print(x)
        none -> print("none")
    }
    print(s)
    match wrap_int(7) {
        some(x) -> print(x)
        none -> print("none")
    }
    print(probe("[]"))
    obj mut:= match from_code(123) {
        some(c) -> "{c}"
        none -> ""
    }
    obj = obj ++ "\"k\": 1}"
    print(probe(obj))
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        ["a,b", "x", "keep", "keep", "7", "absent", "found"]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_234_negative_some_type_mismatch() {
    let err = check_err(
        "i234n",
        "f() -> ?int = some(\"s\")\n\nmain() = {\n    print(1)\n}\n",
    );
    assert!(!err.is_empty());
}
