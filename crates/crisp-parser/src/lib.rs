//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.18.0: set<T> / map<K, V> prelude functions, opaque `type Name` in `extern rust` blocks.

mod parser;

pub use parser::{ParseError, Parser};
