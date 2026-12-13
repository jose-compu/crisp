//! Literal braces in strings (#181).

use crisp_ast::expr::{Expr, ExprKind, StringPart};
use crisp_ast::item::Item;
use crisp_parser::Parser;

fn const_value(src: &str) -> Expr {
    let file = Parser::new(src).expect("lex").parse_file().expect("parse");
    let Some(Item::Const(c)) = file.items.into_iter().next() else {
        panic!("expected const");
    };
    c.value
}

fn lits(expr: &Expr) -> Vec<String> {
    let ExprKind::Str(parts) = &expr.kind else {
        panic!("expected Str, got {:?}", expr.kind);
    };
    parts
        .0
        .iter()
        .map(|p| match p {
            StringPart::Lit(s) => s.clone(),
            StringPart::Expr(_) => "<expr>".into(),
        })
        .collect()
}

#[test]
fn double_braces_are_literal() {
    assert_eq!(lits(&const_value("A = \"{{}}\"")), ["{}"]);
    assert_eq!(lits(&const_value("A = \"a }} b\"")), ["a } b"]);
}

#[test]
fn double_braces_next_to_interpolation() {
    assert_eq!(
        lits(&const_value("A = \"{{ {x} }}\"")),
        ["{ ", "<expr>", " }"]
    );
}

#[test]
fn single_brace_still_interpolates() {
    assert_eq!(lits(&const_value("A = \"{x}\"")), ["<expr>"]);
}

#[test]
fn multiline_strings_use_the_same_rule() {
    assert_eq!(lits(&const_value("A = \"\"\"{{\n}}\"\"\"")), ["{\n}"]);
}

#[test]
fn raw_string_has_no_interpolation() {
    let v = const_value("A = r\"{x} {{ }}\"");
    assert_eq!(v.kind, ExprKind::RawStr("{x} {{ }}".into()));
}

#[test]
fn raw_hash_string_is_still_a_lex_error() {
    assert!(Parser::new("A = r#\"x\"#").is_err());
}
