use crate::symbols::{Symbol, SymbolKey, SymbolKind, Visibility};
use crisp_ast::Span;

/// Built-in prelude symbols (spec §15). `std/prelude.crp` is documentation until populated.
pub fn prelude_symbols() -> Vec<Symbol> {
    let module = "std.prelude".to_string();
    let span = Span::default();
    let types = [
        "int", "uint", "float", "bool", "char", "str", "json", "Never", "vec", "map", "set",
        "bytes", "u8", "u16", "u32", "u64", "u128", "i8", "i16", "i32", "i64", "i128",
    ];
    let fns = ["log", "print", "some", "none", "assert_eq", "hex"];
    // Spec §15.4 — compiler-injected shims (Show→Display, Eq→PartialEq/Eq, Ord→Ord).
    let traits = ["Show", "Eq", "Ord", "Add", "Sub", "Mul", "Div"];

    let mut out = Vec::new();
    for name in types {
        out.push(Symbol {
            key: SymbolKey {
                module: module.clone(),
                name: name.to_string(),
            },
            kind: SymbolKind::PreludeType,
            visibility: Visibility::Public,
            span,
            from_prelude: true,
        });
    }
    for name in fns {
        out.push(Symbol {
            key: SymbolKey {
                module: module.clone(),
                name: name.to_string(),
            },
            kind: SymbolKind::PreludeFn,
            visibility: Visibility::Public,
            span,
            from_prelude: true,
        });
    }
    for name in traits {
        out.push(Symbol {
            key: SymbolKey {
                module: module.clone(),
                name: name.to_string(),
            },
            kind: SymbolKind::Trait,
            visibility: Visibility::Public,
            span,
            from_prelude: true,
        });
    }
    out
}
