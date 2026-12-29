//! v1.17.0: std.toml / std.yaml (#192) and std.bytes (#188).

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

#[test]
fn config_example_injects_parsers() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let root = example("config_toml");
    let out = emit_to_target(&root).expect("emit");
    let cargo = fs::read_to_string(out.out_dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("toml = "), "{cargo}");
    assert!(cargo.contains("serde_yaml_ng = \"0.10\""), "{cargo}");
    assert!(out.main_rs.contains("fn __crisp_parse_toml"));
    assert!(out.main_rs.contains("fn __crisp_parse_yaml"));
    if let Some(stdout) = run_or_skip(&root) {
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            [
                "demo",
                "2",
                "2",
                "500",
                "ci",
                "ubuntu-latest",
                "malformed toml rejected"
            ]
        );
    }
    match run_tests(&root) {
        Ok(r) => assert_eq!(r.runtime_passed, 2),
        Err(e) if e.to_string().contains("cargo not on PATH") => eprintln!("SKIP: {e}"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn bytes_example_reads_header_and_rejects_truncated() {
    let _g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let root = example("binary_header");
    let out = emit_to_target(&root).expect("emit");
    let cargo = fs::read_to_string(out.out_dir.join("Cargo.toml")).unwrap();
    assert!(
        !cargo.contains("toml"),
        "bytes-only crate pulls no parser deps: {cargo}"
    );
    if let Some(stdout) = run_or_skip(&root) {
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            [
                "gguf v3 llama",
                "rejected",
                "unreadable",
                "686921",
                "aGkh",
                "hi!",
                "2"
            ]
        );
    }
    match run_tests(&root) {
        Ok(r) => assert_eq!(r.runtime_passed, 3),
        Err(e) if e.to_string().contains("cargo not on PATH") => eprintln!("SKIP: {e}"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn read_bytes_caps_sparse_file_and_refuses_non_files() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let sparse = fs::File::create(data.join("sparse.bin")).unwrap();
    sparse.set_len(1 << 32).unwrap();
    drop(sparse);
    #[cfg(unix)]
    std::os::unix::fs::symlink(data.join("sparse.bin"), data.join("link.bin")).unwrap();
    write_crate(
        tmp.path(),
        r#"size(o: ?bytes) -> str = match o {
    some(b) -> "{len(b)}"
    none -> "none"
}

pub main() = {
    root := env_or("CRISP_CRATE_ROOT", ".")
    print(size(read_bytes(path_join(root, "data/sparse.bin"), 16)))
    print(size(read_bytes(path_join(root, "data"), 16)))
    print(size(read_bytes(path_join(root, "data/missing.bin"), 16)))
    print(size(read_bytes(path_join(root, "data/sparse.bin"), -1)))
    print(size(read_bytes(path_join(root, "data/link.bin"), 16)))
}
"#,
    );
    if let Some(stdout) = run_or_skip(tmp.path()) {
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(&lines[..4], ["16", "none", "none", "none"]);
        if cfg!(unix) {
            assert_eq!(lines[4], "none", "symlinks are refused");
        }
    }
}

#[test]
fn readers_and_codecs_return_none_on_bad_input() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        r#"show(o: ?int) -> str = match o {
    some(n) -> "{n}"
    none -> "none"
}

showb(o: ?bytes) -> str = match o {
    some(b) -> hex_encode(b)
    none -> "none"
}

showj(o: ?json) -> str = match o {
    some(v) -> to_json(v)
    none -> "none"
}

pub main() = {
    b := bytes_of("ABCDEFGH")
    print(show(u16_le(b, 0)))
    print(show(u16_be(b, 0)))
    print(show(u32_le(b, 4)))
    print(show(u32_be(b, 4)))
    print(show(u64_le(b, 0)))
    print(show(u64_be(b, 0)))
    print(show(u64_le(b, 1)))
    print(show(u16_le(b, -1)))
    print(show(find_bytes(b, "EF")))
    print(show(find_bytes(b, "ZZ")))
    print(showb(hex_decode("DEADbeef")))
    print(showb(hex_decode("abc")))
    print(showb(hex_decode("0g")))
    print(showb(base64_decode("aGVsbG8")))
    print(showb(base64_decode("aGVsbG8=")))
    print(showb(base64_decode("a$==")))
    print(showj(parse_toml("when = 1979-05-27T07:32:00Z
[a.b]
c = 1.5")))
    print(showj(parse_yaml("1: one
list: [a, b]")))
    print(showj(parse_toml("x = [1")))
    print(showj(parse_yaml("- 1
---
- 2")))
    match hex_decode("ff") {
        some(x) -> match utf8(x) {
            some(s) -> print(s)
            none -> print("invalid utf8")
        }
        none -> print("bad hex")
    }
}
"#,
    );
    if let Some(stdout) = run_or_skip(tmp.path()) {
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(
            lines,
            [
                "16961",
                "16706",
                "1212630597",
                "1162233672",
                "5208208757389214273",
                "4702394921427289928",
                "none",
                "none",
                "4",
                "none",
                "deadbeef",
                "none",
                "none",
                "68656c6c6f",
                "68656c6c6f",
                "none",
                r#"{"a":{"b":{"c":1.5}},"when":"1979-05-27T07:32:00Z"}"#,
                r#"{"1":"one","list":["a","b"]}"#,
                "none",
                "none",
                "invalid utf8",
            ]
        );
    }
}

#[test]
fn yaml_alias_bomb_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let mut doc = String::from(
        "a: &a [\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\",\"lol\"]\n",
    );
    let mut prev = 'a';
    for c in "bcdefghi".chars() {
        let refs = vec![format!("*{prev}"); 9].join(",");
        doc.push_str(&format!("{c}: &{c} [{refs}]\n"));
        prev = c;
    }
    fs::write(tmp.path().join("bomb.yaml"), doc).unwrap();
    fs::write(
        tmp.path().join("deep.toml"),
        format!("x = {}{}\n", "[".repeat(100_000), "]".repeat(100_000)),
    )
    .unwrap();
    write_crate(
        tmp.path(),
        r#"load(name: str) -> str = read_to_string(path_join(env_or("CRISP_CRATE_ROOT", "."), name)) catch _ -> ""

pub main() = {
    match parse_yaml(load("bomb.yaml")) {
        some(_) -> print("expanded")
        none -> print("rejected")
    }
    match parse_toml(load("deep.toml")) {
        some(_) -> print("parsed")
        none -> print("rejected")
    }
}
"#,
    );
    if let Some(stdout) = run_or_skip(tmp.path()) {
        assert_eq!(stdout.lines().collect::<Vec<_>>(), ["rejected", "rejected"]);
    }
}
