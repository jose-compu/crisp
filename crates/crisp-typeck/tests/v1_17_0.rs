//! v1.17.0 typeck: std.toml / std.yaml (#192) and std.bytes (#188).

use crisp_typeck::TypeChecker;
use std::fs;
use std::path::Path;

fn write_crate(dir: &Path, main: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("crisp.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n",
    )
    .unwrap();
    fs::write(dir.join("src/main.crp"), main).unwrap();
}

fn check(main: &str) -> Result<(), String> {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(tmp.path(), main);
    TypeChecker::check_crate(tmp.path())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn parse_toml_and_yaml_return_optional_json() {
    check(
        "main() = {\n    match parse_toml(\"a = 1\") {\n        some(v) -> print(to_json(v))\n        none -> print(\"bad\")\n    }\n    match parse_yaml(\"a: 1\") {\n        some(v) -> print(len(keys(v)))\n        none -> print(\"bad\")\n    }\n}",
    )
    .expect("toml/yaml");
}

#[test]
fn bytes_type_and_readers() {
    check(
        "magic(b: bytes) -> bool = starts_with_bytes(b, \"GGUF\")\n\nwidth(b: bytes) -> ?int = u32_le(b, 4)\n\nmain() = {\n    b := bytes_of(\"GGUF\")\n    print(magic(b))\n    print(len(b[0..2]))\n    print(b[0])\n    print(hex_encode(b))\n    print(base64_encode(b))\n    match read_bytes(\"x\", 16) {\n        some(r) -> print(utf8_lossy(r))\n        none -> print(\"none\")\n    }\n    match find_bytes(b, bytes_of(\"UF\")) {\n        some(i) -> print(i)\n        none -> print(\"none\")\n    }\n    print(width(b))\n}",
    )
    .expect("bytes");
}

#[test]
fn bare_none_is_optional_value() {
    check("pick(n: int) -> ?int = if n > 0 { some(n) } else { none }\n\nmain() = print(pick(1))")
        .expect("bare none");
}

#[test]
fn reader_rejects_str_buffer() {
    let err = check("main() = print(u32_le(\"abcd\", 0))").expect_err("str is not bytes");
    assert!(err.contains("E0071") || err.contains("mismatch"), "{err}");
}

#[test]
fn parse_toml_rejects_int() {
    let err = check("main() = print(parse_toml(5))").expect_err("int is not str");
    assert!(err.contains("mismatch") || err.contains("E0071"), "{err}");
}

#[test]
fn needle_must_be_str_or_bytes() {
    let err = check("main() = print(find_bytes(bytes_of(\"ab\"), 3))").expect_err("int needle");
    assert!(err.contains("mismatch") || err.contains("E0071"), "{err}");
}

#[test]
fn hex_encode_rejects_str() {
    let err = check("main() = print(hex_encode(\"ab\"))").expect_err("str is not bytes");
    assert!(err.contains("mismatch") || err.contains("E0071"), "{err}");
}
