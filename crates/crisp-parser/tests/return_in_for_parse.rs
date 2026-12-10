use crisp_ast::expr::{ExprKind, Stmt};
use crisp_parser::Parser;

fn parse_fn(src: &str) -> crisp_ast::expr::Expr {
    let file = format!("f() = {src}");
    let mut p = Parser::new(&file).unwrap();
    let ast = p.parse_file().unwrap();
    let crisp_ast::item::Item::Function(f) = &ast.items[0] else {
        panic!("fn");
    };
    f.body.clone()
}

#[test]
fn parse_for_with_return_and_fallback_tail() {
    let e = parse_fn("{ for x in [1, 2] { return x } -1 }");
    let ExprKind::Block(b) = &e.kind else {
        panic!("{:?}", e.kind);
    };
    assert_eq!(b.stmts.len(), 1, "{b:#?}");
    let Stmt::Expr(for_e) = &b.stmts[0] else {
        panic!("{:?}", b.stmts[0]);
    };
    assert!(matches!(for_e.kind, ExprKind::For { .. }));
    let tail = b.tail.as_ref().expect("tail -1");
    assert!(matches!(
        tail.kind,
        ExprKind::Int(_) | ExprKind::Unary { .. }
    ));
}
