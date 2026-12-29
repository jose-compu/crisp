//! Recursive-descent parser for Crisp (spec Appendix A).
//! v1.17.0: std.toml / std.yaml config parsing into json, std.bytes (bytes, read_bytes, LE/BE readers, codecs).

mod parser;

pub use parser::{ParseError, Parser};
