//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.12.0: PR CI runs affected workspace crates (full suite on global paths / schedule / merge queue).

mod parser;

pub use parser::{ParseError, Parser};
