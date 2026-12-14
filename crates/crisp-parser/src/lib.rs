//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.15.0: bitwise ops, fixed-width ints, char/regex/json/fs/process prelude.

mod parser;

pub use parser::{ParseError, Parser};
