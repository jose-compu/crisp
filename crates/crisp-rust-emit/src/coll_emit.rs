//! `set<T>` / `map<K, V>` prelude calls (#180), shared by the CIR emitter and the test harness.
//!
//! Each call lowers to a small template over `std::collections::{HashSet, HashMap}`. Templates
//! use placeholders that each emitter fills with its own expression output:
//! `@R` receiver (read), `@M` receiver (mutable place), `@A1` / `@A2` raw arguments,
//! `@O2` the third argument passed by value.

use crisp_cir::CirTy;

pub(crate) const COLL_OPS: &[&str] = &[
    "insert",
    "remove",
    "contains",
    "len",
    "get",
    "get_or",
    "keys",
    "values",
    "to_vec",
    "union",
    "intersect",
    "difference",
];

pub(crate) const COLL_CTORS: &[&str] = &["set_new", "map_new", "set_of"];

#[derive(Debug, Clone)]
pub(crate) struct CollTy {
    pub is_map: bool,
    pub key: String,
    pub key_is_str: bool,
    pub val: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    Lit(String),
    Recv,
    MutRecv,
    Arg(usize),
    OwnedArg(usize),
}

pub(crate) fn coll_ty(ty: &CirTy, fmt: &dyn Fn(&CirTy) -> String) -> Option<CollTy> {
    let ty = match ty {
        CirTy::Ref { inner, .. } => inner.as_ref(),
        other => other,
    };
    let CirTy::Named { name, args } = ty else {
        return None;
    };
    let rust = |t: &CirTy| match t {
        CirTy::Var(_) | CirTy::Error => "_".to_string(),
        other => fmt(other),
    };
    match (name.as_str(), args.as_slice()) {
        ("set", [k]) => Some(CollTy {
            is_map: false,
            key: rust(k),
            key_is_str: matches!(k, CirTy::Str),
            val: String::new(),
        }),
        ("map", [k, v]) => Some(CollTy {
            is_map: true,
            key: rust(k),
            key_is_str: matches!(k, CirTy::Str),
            val: rust(v),
        }),
        _ => None,
    }
}

/// Rust type for `set<T>` / `map<K, V>` (annotations, params, returns).
pub(crate) fn coll_rust_ty(name: &str, args: &[String]) -> Option<String> {
    match (name, args) {
        ("set", [k]) => Some(format!("::std::collections::HashSet<{k}>")),
        ("map", [k, v]) => Some(format!("::std::collections::HashMap<{k}, {v}>")),
        _ => None,
    }
}

fn key_ref(c: &CollTy, arg: &str) -> String {
    if c.key_is_str {
        format!("::std::convert::AsRef::<str>::as_ref(&({arg}))")
    } else {
        format!("&{{ let __k: {} = {arg}; __k }}", c.key)
    }
}

fn key_owned(c: &CollTy, arg: &str) -> String {
    if c.key_is_str {
        format!("::std::string::String::from(::std::convert::AsRef::<str>::as_ref(&({arg})))")
    } else {
        format!("{{ let __k: {} = {arg}; __k }}", c.key)
    }
}

fn set_path(c: &CollTy) -> String {
    format!("::std::collections::HashSet<{}>", c.key)
}

/// Template for `op` over a collection of type `c`, or `None` when the call does not fit.
pub(crate) fn coll_template(op: &str, nargs: usize, c: &CollTy) -> Option<String> {
    let t = match (op, c.is_map, nargs) {
        ("set_new", false, 0) => {
            if c.key == "_" {
                "::std::collections::HashSet::new()".to_string()
            } else {
                format!("::std::collections::HashSet::<{}>::new()", c.key)
            }
        }
        ("map_new", true, 0) => {
            if c.key == "_" || c.val == "_" {
                "::std::collections::HashMap::new()".to_string()
            } else {
                format!("::std::collections::HashMap::<{}, {}>::new()", c.key, c.val)
            }
        }
        ("set_of", false, 1) => format!("(@R).iter().cloned().collect::<{}>()", set_path(c)),
        ("contains", false, 2) => format!("(@R).contains({})", key_ref(c, "@A1")),
        ("contains", true, 2) => format!("(@R).contains_key({})", key_ref(c, "@A1")),
        ("len", _, 1) => "((@R).len() as i64)".to_string(),
        ("insert", false, 2) => format!("{{ (@M).insert({}); }}", key_owned(c, "@A1")),
        ("insert", true, 3) => {
            format!("{{ let _ = (@M).insert({}, @O2); }}", key_owned(c, "@A1"))
        }
        ("remove", _, 2) => format!("{{ (@M).remove({}); }}", key_ref(c, "@A1")),
        ("get", true, 2) => format!("(@R).get({}).cloned()", key_ref(c, "@A1")),
        ("get_or", true, 3) => {
            format!("(@R).get({}).cloned().unwrap_or(@O2)", key_ref(c, "@A1"))
        }
        ("keys", true, 1) => format!(
            "{{ let mut __v: Vec<{}> = (@R).keys().cloned().collect(); __v.sort(); __v }}",
            c.key
        ),
        ("to_vec", false, 1) => format!(
            "{{ let mut __v: Vec<{}> = (@R).iter().cloned().collect(); __v.sort(); __v }}",
            c.key
        ),
        ("values", true, 1) => format!(
            "{{ let __m = &(@R); let mut __e: Vec<_> = __m.iter().collect(); __e.sort_by(|a, b| a.0.cmp(b.0)); __e.into_iter().map(|(_, v)| v.clone()).collect::<Vec<{}>>() }}",
            c.val
        ),
        ("union", false, 2) => format!("(@R).union(&(@A1)).cloned().collect::<{}>()", set_path(c)),
        ("intersect", false, 2) => format!(
            "(@R).intersection(&(@A1)).cloned().collect::<{}>()",
            set_path(c)
        ),
        ("difference", false, 2) => format!(
            "(@R).difference(&(@A1)).cloned().collect::<{}>()",
            set_path(c)
        ),
        _ => return None,
    };
    Some(t)
}

/// Split a template into literal text and placeholders.
pub(crate) fn pieces(template: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut rest = template;
    while let Some(pos) = rest.find('@') {
        lit.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let (piece, len) = if tail.starts_with("@R") {
            (Some(Piece::Recv), 2)
        } else if tail.starts_with("@M") {
            (Some(Piece::MutRecv), 2)
        } else if tail.starts_with("@A1") {
            (Some(Piece::Arg(1)), 3)
        } else if tail.starts_with("@A2") {
            (Some(Piece::Arg(2)), 3)
        } else if tail.starts_with("@O2") {
            (Some(Piece::OwnedArg(2)), 3)
        } else {
            (None, 1)
        };
        match piece {
            Some(p) => {
                if !lit.is_empty() {
                    out.push(Piece::Lit(std::mem::take(&mut lit)));
                }
                out.push(p);
            }
            None => lit.push('@'),
        }
        rest = &tail[len..];
    }
    lit.push_str(rest);
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn str_set_contains_borrows_key() {
        let c = CollTy {
            is_map: false,
            key: "String".into(),
            key_is_str: true,
            val: String::new(),
        };
        let t = coll_template("contains", 2, &c).unwrap();
        assert_eq!(
            t,
            "(@R).contains(::std::convert::AsRef::<str>::as_ref(&(@A1)))"
        );
        assert_eq!(pieces(&t).first(), Some(&Piece::Lit("(".into())));
        assert!(coll_template("get", 2, &c).is_none());
    }
}
