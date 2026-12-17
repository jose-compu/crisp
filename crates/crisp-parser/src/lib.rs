//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.15.1: patch emit/typeck fixes; v1.15.0 added bitwise, char/regex/json/fs/process prelude.

mod parser;

pub use parser::{ParseError, Parser};
