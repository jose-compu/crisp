//! v1.18.0 typeck: set / map (#180), opaque extern rust types (#178), vec FFI (#158).

use crisp_typeck::TypeChecker;
use std::fs;
use std::path::Path;

const TOY_CRPI: &str = "extern rust toy {\n    type Tree\n    parse(path: str, text: str) -> Tree\n    root_kind(tree: Tree) -> str\n}\n";

fn write_crate(dir: &Path, main: &str, crpi: Option<&str>) {
    fs::create_dir_all(dir.join("src")).unwrap();
    let deps = if crpi.is_some() {
        "\n[dependencies]\ntoy = { rust = true, path = \"vendor/toy\" }\n"
    } else {
        ""
    };
    fs::write(
        dir.join("crisp.toml"),
        format!("[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2026\"\n{deps}"),
    )
    .unwrap();
    fs::write(dir.join("src/main.crp"), main).unwrap();
    if let Some(c) = crpi {
        fs::write(dir.join("src/toy.crpi"), c).unwrap();
    }
}

fn check_with(main: &str, crpi: Option<&str>) -> Result<(), String> {
    let tmp = tempfile::tempdir().unwrap();
    write_crate(tmp.path(), main, crpi);
    TypeChecker::check_crate(tmp.path())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn check(main: &str) -> Result<(), String> {
    check_with(main, None)
}

#[test]
fn set_and_map_prelude_functions() {
    check(
        "names(xs: vec<str>) -> set<str> = set_of(xs)\n\ncounts(xs: vec<str>) -> map<str, int> = {\n    m := map_new()\n    for x in xs {\n        insert(m, x, get_or(m, x, 0) + 1)\n    }\n    m\n}\n\nmain() = {\n    s := set_new()\n    insert(s, \"a\")\n    remove(s, \"b\")\n    print(contains(s, \"a\"))\n    print(\"a\" in s)\n    print(len(s))\n    u := union(s, names([\"b\"]))\n    print(to_vec(intersect(u, difference(u, s))))\n    m := counts([\"a\", \"a\"])\n    print(keys(m))\n    print(values(m))\n    print(\"a\" in m)\n    match get(m, \"a\") {\n        some(n) -> print(n + 1)\n        none -> print(0)\n    }\n    ids := set_new()\n    insert(ids, 7)\n    print(7 in ids)\n}",
    )
    .expect("set/map");
}

#[test]
fn json_keys_still_typecheck() {
    check("main() = {\n    v := parse_json(\"1\")\n    print(len(keys(v)))\n}").expect("json keys");
}

#[test]
fn float_key_is_e0103() {
    let err = check("main() = {\n    s := set_new()\n    insert(s, 1.5)\n}").unwrap_err();
    assert!(err.contains("E0103"), "{err}");
    let err = check("main() = {\n    s := set_of([1.0, 2.0])\n}").unwrap_err();
    assert!(err.contains("E0103"), "{err}");
}

#[test]
fn set_ops_on_vec_are_e0104() {
    let err = check("main() = {\n    xs := [1, 2]\n    insert(xs, 3)\n}").unwrap_err();
    assert!(err.contains("E0104"), "{err}");
    let err = check("main() = {\n    s := set_of([1])\n    print(get_or(s, 1, 0))\n}").unwrap_err();
    assert!(err.contains("E0104"), "{err}");
}

#[test]
fn for_over_set_suggests_to_vec() {
    let err =
        check("main() = {\n    s := set_of([\"a\"])\n    for x in s {\n        print(x)\n    }\n}")
            .unwrap_err();
    assert!(err.contains("E0104") && err.contains("to_vec"), "{err}");
}

#[test]
fn mixed_key_types_are_rejected() {
    let err = check("main() = {\n    s := set_new()\n    insert(s, \"a\")\n    insert(s, 1)\n}")
        .unwrap_err();
    assert!(err.contains("mismatch"), "{err}");
    let err =
        check("main() = {\n    m := map_new()\n    insert(m, \"k\", 1)\n    insert(m, \"j\")\n}")
            .unwrap_err();
    assert!(err.contains("3 arguments"), "{err}");
}

#[test]
fn opaque_extern_type_round_trips() {
    check_with(
        "use toy { parse, root_kind }\n\nkind_of(t: Tree) -> str = root_kind(t)\n\nmain() = {\n    t := parse(\"a.py\", \"x = 1\")\n    print(root_kind(t))\n    print(kind_of(t))\n}",
        Some(TOY_CRPI),
    )
    .expect("opaque");
}

#[test]
fn opaque_field_and_method_are_e0105() {
    let err = check_with(
        "use toy { parse }\n\nmain() = {\n    t := parse(\"a\", \"b\")\n    print(t.nodes)\n}",
        Some(TOY_CRPI),
    )
    .unwrap_err();
    assert!(err.contains("E0105") && err.contains("`Tree`"), "{err}");
    let err = check_with(
        "use toy { parse }\n\nmain() = {\n    t := parse(\"a\", \"b\")\n    print(t.walk())\n}",
        Some(TOY_CRPI),
    )
    .unwrap_err();
    assert!(err.contains("E0105"), "{err}");
}

#[test]
fn undeclared_or_wrapped_extern_types_stay_e0090() {
    for decl in [
        "kids(t: Tree) -> vec<Tree>",
        "count(m: map<str, int>) -> int",
        "grid(xs: vec<vec<int>>) -> int",
    ] {
        let crpi = format!("extern rust toy {{\n    type Tree\n    {decl}\n}}\n");
        let err = check_with("main() = {\n    print(1)\n}", Some(&crpi)).unwrap_err();
        assert!(err.contains("E0090"), "{decl}: {err}");
    }
}

#[test]
fn vec_str_and_vec_bool_cross_extern_rust() {
    check_with(
        "use toy { join_names, flags }\n\nmain() = {\n    print(join_names([\"a\", \"b\"]))\n    print(len(flags()))\n}",
        Some("extern rust toy {\n    join_names(xs: vec<str>) -> str\n    flags() -> vec<bool>\n}\n"),
    )
    .expect("#158");
}
