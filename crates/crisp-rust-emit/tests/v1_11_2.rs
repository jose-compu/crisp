//! v1.11.2 — early return inside loops (#182).

use crisp_cir::{CirBuilder, CirExpr, CirItem};
use crisp_rust_emit::emit_crate;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn issue_182_cir_lowers_return() {
    let cir = CirBuilder::build_crate(&fixture("issue_182_early_return")).expect("cir #182");
    let main = cir.modules.iter().find(|m| m.path == "main").expect("main");
    let find = main
        .items
        .iter()
        .find_map(|i| match i {
            CirItem::Function(f) if f.name == "find" => Some(f),
            _ => None,
        })
        .expect("find");
    fn has_return(expr: &CirExpr) -> bool {
        match expr {
            CirExpr::Return { .. } => true,
            CirExpr::For { body, .. }
            | CirExpr::While { body, .. }
            | CirExpr::Loop { body, .. } => has_return(body),
            CirExpr::Block(b) => {
                b.stmts
                    .iter()
                    .any(|s| matches!(s, crisp_cir::CirStmt::Expr(e) if has_return(e)))
                    || b.tail.as_ref().is_some_and(|t| has_return(t))
            }
            CirExpr::If {
                then_branch,
                else_branch,
                ..
            } => has_return(then_branch) || else_branch.as_ref().is_some_and(|e| has_return(e)),
            _ => false,
        }
    }
    assert!(
        find.body.tail.as_ref().is_some_and(|t| has_return(t))
            || find
                .body
                .stmts
                .iter()
                .any(|s| matches!(s, crisp_cir::CirStmt::Expr(e) if has_return(e))),
        "find should lower return inside for"
    );
}

#[test]
fn issue_182_emit_return_statement() {
    let cir = CirBuilder::build_crate(&fixture("issue_182_early_return")).expect("cir #182");
    let out = emit_crate(&cir);
    eprintln!("#182 lib.rs:\n{}", out.lib_rs);
    assert!(
        out.lib_rs.contains("return ") && !out.lib_rs.contains("return ;"),
        "expected Rust return in loop body"
    );
}
