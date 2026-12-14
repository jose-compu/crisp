//! `x in xs` vs `for x in xs` (#193).

use crisp_ast::expr::{BinaryOp, ExprKind};
use crisp_parser::Parser;

#[test]
fn in_expr_parses_as_binary() {
    let mut p = Parser::new("pub main() = 1 in xs").unwrap();
    let ast = p.parse_file().unwrap();
    let f = ast
        .items
        .iter()
        .find_map(|i| match i {
            crisp_ast::item::Item::Function(f) if f.name.name == "main" => Some(f),
            _ => None,
        })
        .unwrap();
    let ExprKind::Binary { op, .. } = &f.body.kind else {
        panic!("expected binary");
    };
    assert_eq!(*op, BinaryOp::In);
}

#[test]
fn for_in_still_parses() {
    let mut p = Parser::new("pub main() = { for x in xs { print(x) } }").unwrap();
    let ast = p.parse_file().unwrap();
    let f = ast
        .items
        .iter()
        .find_map(|i| match i {
            crisp_ast::item::Item::Function(f) if f.name.name == "main" => Some(f),
            _ => None,
        })
        .unwrap();
    assert!(matches!(f.body.kind, ExprKind::Block(_)));
}
