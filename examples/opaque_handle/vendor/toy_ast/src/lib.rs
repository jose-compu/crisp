//! Tiny parser used by `examples/opaque_handle` (#178).
//!
//! `Tree` is opaque to Crisp: the `.crpi` sidecar declares `type Tree`, Crisp code stores the
//! handle in locals and passes it back here as `&Tree`. No field is visible from Crisp.

/// One statement per non-empty line: `name = expr`, a bare call, or a `#` comment.
pub struct Tree {
    path: String,
    nodes: Vec<Node>,
}

struct Node {
    kind: &'static str,
    line: i64,
    target: String,
    text: String,
}

/// Parse `text` (from `path`) into an owned tree.
pub fn parse(path: &str, text: &str) -> Tree {
    let mut nodes = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let (kind, target, rhs) = if line.starts_with('#') {
            ("comment", String::new(), line)
        } else if let Some((lhs, rhs)) = line.split_once('=') {
            ("assign", lhs.trim().to_string(), rhs.trim())
        } else {
            ("call", String::new(), line)
        };
        nodes.push(Node {
            kind,
            line: i as i64 + 1,
            target,
            text: rhs.to_string(),
        });
    }
    Tree {
        path: path.to_string(),
        nodes,
    }
}

/// Kind of the root node.
pub fn root_kind(tree: &Tree) -> String {
    if tree.nodes.is_empty() {
        "empty".into()
    } else {
        "module".into()
    }
}

pub fn source_path(tree: &Tree) -> String {
    tree.path.clone()
}

pub fn node_count(tree: &Tree) -> i64 {
    tree.nodes.len() as i64
}

pub fn node_kinds(tree: &Tree) -> Vec<String> {
    tree.nodes.iter().map(|n| n.kind.to_string()).collect()
}

pub fn node_lines(tree: &Tree) -> Vec<i64> {
    tree.nodes.iter().map(|n| n.line).collect()
}

/// Assignment target, or `""` for calls and comments.
pub fn node_targets(tree: &Tree) -> Vec<String> {
    tree.nodes.iter().map(|n| n.target.clone()).collect()
}

/// Right-hand side (assignments) or the whole statement (calls, comments).
pub fn node_texts(tree: &Tree) -> Vec<String> {
    tree.nodes.iter().map(|n| n.text.clone()).collect()
}
