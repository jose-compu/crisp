//! v1.16.1 patch regression tests (#218 through #226).

use crisp_rust_emit::{emit_to_target, run_tests};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_crate(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("crisp_v1161_{name}_{}_{n}", std::process::id()));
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
    let bin_name = root.file_name().unwrap().to_str().unwrap();
    let main_rs = fs::read_to_string(rust_dir.join("src/main.rs")).unwrap();
    let run = Command::new("cargo")
        .args(["run", "--quiet"])
        .current_dir(&rust_dir)
        .output()
        .expect("cargo run");
    assert!(
        run.status.success(),
        "cargo run failed for {bin_name}:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    (main_rs, String::from_utf8_lossy(&run.stdout).into_owned())
}

#[test]
fn issue_218_json_get_index_in_bounds_and_oob() {
    let dir = temp_crate(
        "i218",
        &[(
            "main.crp",
            r#"pub main() = {
    match parse_json("[1, 2, 3]") {
        some(v) -> {
            a := get_index(v, 1)
            b := get_index(v, 9)
            print(to_json(a))
            print(to_json(b))
        }
        none -> ()
    }
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(stdout.trim(), "2\nnull");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_219_record_passed_repeatedly_and_in_loops() {
    let dir = temp_crate(
        "i219",
        &[(
            "main.crp",
            r#"type Opts = { rules: vec<str>, n: int }

enabled(o: Opts, id: str) -> bool = len(o.rules) == 0 || id in o.rules

take_rules(o: Opts) -> vec<str> = o.rules

pub main() = {
    o := Opts { rules: ["AIS1"], n: 1 }
    print(enabled(o, "AIS1"))
    print(enabled(o, "AIS2"))
    i mut:= 0
    while i < 2 {
        print(enabled(o, "AIS1"))
        print(len(take_rules(o)))
        i = i + 1
    }
    for id in ["AIS1", "AIS2"] {
        print(enabled(o, id))
    }
    print(o.n)
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(
        stdout.trim(),
        "true\nfalse\ntrue\n1\ntrue\n1\ntrue\nfalse\n1"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_220_vec_str_index_borrow_independent_of_other_modules() {
    let target_src = r#"trim_end_ws(s: str) -> str = trim(s)

pub check(raw_lines: vec<str>) -> str = {
    i := 0
    trim_end_ws(raw_lines[i])
}
"#;
    let small = temp_crate(
        "i220_small",
        &[
            ("worker.crp", target_src),
            (
                "main.crp",
                "use worker { check }\npub main() = print(check([\"  hi  \"]))\n",
            ),
        ],
    );
    let other_src = r#"inc(n: int) -> int = n + 1
pub apply(f, x: int) -> int = f(x)
pub run() -> int = apply(inc, 41)
"#;
    let large = temp_crate(
        "i220_large",
        &[
            ("worker.crp", target_src),
            ("other.crp", other_src),
            (
                "main.crp",
                "use worker { check }\nuse other { run }\npub main() = {\n    print(check([\"  hi  \"]))\n    print(run())\n}\n",
            ),
        ],
    );
    let out_small = emit_to_target(&small).expect("emit small");
    let (_, stdout_large) = build_and_run(&large);
    let worker_small = fs::read_to_string(out_small.out_dir.join("src/worker.rs")).unwrap();
    let worker_large = fs::read_to_string(large.join("target/rust/src/worker.rs")).unwrap();
    assert_eq!(
        worker_small, worker_large,
        "unrelated module changed emitted code"
    );
    assert!(worker_large.contains("trim_end_ws(&raw_lines[(i) as usize].clone())"));
    assert_eq!(stdout_large.trim(), "hi\n42");
    let _ = fs::remove_dir_all(&small);
    let _ = fs::remove_dir_all(&large);
}

#[test]
fn issue_221_returning_str_param_passes_crisp_test() {
    let dir = temp_crate(
        "i221",
        &[(
            "main.crp",
            r#"pick(flag: bool, text: str) -> str = {
    if flag {
        return text
    }
    "none"
}

keep(text: str) -> str = text

pub main() = print(pick(true, "abc") ++ keep("d"))

test "lit" = {
    assert_eq(pick(true, "abc"), "abc")
    assert_eq(keep("abc"), "abc")
}
"#,
        )],
    );
    let report = run_tests(&dir).expect("crisp test should pass");
    assert_eq!(report.runtime_passed, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_222_test_interp_and_concat_in_main_and_submodule() {
    let dir = temp_crate(
        "i222",
        &[
            (
                "sub.crp",
                r#"pub greet(name: str) -> str = "hi " ++ name

test "sub_interp" = {
    v := "y"
    assert_eq("{v}", "y")
    assert_eq(greet("{v}"), "hi y")
    assert_eq("a" ++ v, "ay")
    assert_eq(greet("b" ++ v), "hi by")
}
"#,
            ),
            (
                "main.crp",
                r#"use sub { greet }

pub main() = {
    v := "x"
    print("{v}")
    print("a" ++ v)
}

test "interp" = {
    v := "x"
    assert_eq("{v}", "x")
    assert_eq(greet("{v}"), "hi x")
    assert_eq("a" ++ v, "ax")
    assert_eq(greet("b" ++ v), "hi bx")
}
"#,
            ),
        ],
    );
    let report = run_tests(&dir).expect("crisp test should pass");
    assert_eq!(report.runtime_passed, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_223_cross_module_shared_field_name_builds_and_runs() {
    let dir = temp_crate(
        "i223",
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
    let (_, stdout) = build_and_run(&dir);
    assert_eq!(stdout.trim(), "2\n3");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_224_catch_returns_declared_type_and_submodule_tests_resolve_helpers() {
    let dir = temp_crate(
        "i224",
        &[
            (
                "io_help.crp",
                "pub read_text(p: str) -> str = read_to_string(p) catch e -> \"\"\n",
            ),
            (
                "sub.crp",
                r#"use io_help { read_text }

pub size(p: str) -> int = byte_len(read_text(p))

test "sub_reads" = {
    assert_eq(read_text("missing-file-xyz.txt"), "")
    assert_eq(size("missing-file-xyz.txt"), 0)
}
"#,
            ),
            (
                "main.crp",
                r#"use io_help { read_text }
use sub { size }

pub main() = print(size("missing-file-xyz.txt"))

test "reads" = {
    assert_eq(read_text("missing-file-xyz.txt"), "")
}
"#,
            ),
        ],
    );
    let (_, stdout) = build_and_run(&dir);
    let io_rs = fs::read_to_string(dir.join("target/rust/src/io_help.rs")).unwrap();
    assert!(
        io_rs.contains("pub fn read_text(p: &str) -> String"),
        "expected infallible String return, got:\n{io_rs}"
    );
    assert_eq!(stdout.trim(), "0");
    let report = run_tests(&dir).expect("crisp test should pass without post-processing");
    assert_eq!(report.runtime_passed, 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn issue_225_large_u128_module_const_is_const_and_usable() {
    let dir = temp_crate(
        "i225",
        &[(
            "main.crp",
            r#"BIG = 14313749767032793493
FNV128_OFFSET = 144066263297769815596495629667062367629
SMALL = 42

pub main() = {
    print(BIG)
    b := BIG
    print(b)
    print(BIG ^^^ (1 as u128))
    print(BIG as u128)
    print(FNV128_OFFSET)
    print(SMALL)
}
"#,
        )],
    );
    let (main_rs, stdout) = build_and_run(&dir);
    assert!(
        main_rs.contains("const BIG: u128 ="),
        "expected Rust const, got:\n{main_rs}"
    );
    assert!(!main_rs.contains("LazyLock<u128>"));
    assert_eq!(
        stdout.trim(),
        "14313749767032793493\n14313749767032793493\n14313749767032793492\n14313749767032793493\n144066263297769815596495629667062367629\n42"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn issue_226_process_stderr_and_non_utf8_stdout() {
    let dir = temp_crate(
        "i226",
        &[(
            "main.crp",
            r#"pub main() = {
    r1 := run("sh", ["-c", "echo out; echo err 1>&2; exit 3"])
    r2 := run("printf", ["\\377\\376"])
    r3 := run_capped("printf", ["\\377A"], 8)
    print(to_json(r1))
    print(to_json(r2))
    print(to_json(r3))
}
"#,
        )],
    );
    let (_, stdout) = build_and_run(&dir);
    let lines: Vec<&str> = stdout.trim().lines().collect();
    assert_eq!(lines.len(), 3, "unexpected stdout: {stdout}");
    assert!(lines[0].contains("\"status\":3"), "line 0: {}", lines[0]);
    assert!(
        lines[0].contains("\"stdout\":\"out\\n\""),
        "line 0: {}",
        lines[0]
    );
    assert!(
        lines[0].contains("\"stderr\":\"err\\n\""),
        "line 0: {}",
        lines[0]
    );
    assert!(
        lines[1].contains("\"status\":0"),
        "line 1 should not be null: {}",
        lines[1]
    );
    assert!(lines[2].contains("\"status\":0"), "line 2: {}", lines[2]);
    assert!(lines[2].contains("A"), "line 2: {}", lines[2]);
    let _ = fs::remove_dir_all(&dir);
}
