//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.11.3: CI scope job lists touched workspace crates; full `nextest` still runs on PRs.

mod parser;

pub use parser::{ParseError, Parser};
