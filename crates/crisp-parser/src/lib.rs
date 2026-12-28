//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.16.1: multi-module emit/test, catch infallibility, record reuse, u128 consts, std.process stderr/UTF-8.

mod parser;

pub use parser::{ParseError, Parser};
