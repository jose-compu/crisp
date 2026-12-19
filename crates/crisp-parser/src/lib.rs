//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.16.0: module/test fixes, regex captures, JSON walk API, open slices; v1.15.x prelude emit fixes.

mod parser;

pub use parser::{ParseError, Parser};
