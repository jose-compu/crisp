//! v1.16.0 typeck regressions (#212-#216).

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

#[test]
fn json_new_vec_pins_elem() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = {\n    out := new()\n    push(out, parse_json(\"1\"))\n    ()\n}",
    );
    TypeChecker::check_crate(tmp.path()).expect("json vec new");
}

#[test]
fn regex_find_match_type() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = {\n    re := regex(\"a(b)\")\n    m := regex_find(re, \"ab\")\n    print(m)\n}",
    );
    TypeChecker::check_crate(tmp.path()).expect("regex find");
}

#[test]
fn json_keys_and_get_index() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = {\n    v := parse_json(\"{\\\"a\\\":1}\")\n    print(len(keys(v)))\n    a := parse_json(\"[1,2]\")\n    print(as_int(get_index(a, 0)))\n}",
    );
    TypeChecker::check_crate(tmp.path()).expect("json helpers");
}

#[test]
fn open_ended_slice_parses() {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(
        tmp.path(),
        "main() = { xs := [1, 2, 3]\n    print(xs[..2])\n    print(xs[1..])\n}",
    );
    TypeChecker::check_crate(tmp.path()).expect("open slice");
}
