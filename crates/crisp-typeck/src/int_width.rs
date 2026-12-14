//! Fixed-width integer prelude names (#186).

pub const FIXED_UNSIGNED: &[&str] = &["u8", "u16", "u32", "u64", "u128"];
pub const FIXED_SIGNED: &[&str] = &["i8", "i16", "i32", "i64", "i128"];

pub fn is_fixed_unsigned(name: &str) -> bool {
    FIXED_UNSIGNED.contains(&name)
}

pub fn is_fixed_signed(name: &str) -> bool {
    FIXED_SIGNED.contains(&name)
}

pub fn is_fixed_int_name(name: &str) -> bool {
    is_fixed_unsigned(name) || is_fixed_signed(name)
}

/// Bit width for shift checks (E0101).
pub fn fixed_int_bits(name: &str) -> Option<u32> {
    match name {
        "u8" | "i8" => Some(8),
        "u16" | "i16" => Some(16),
        "u32" | "i32" => Some(32),
        "u64" | "i64" => Some(64),
        "u128" | "i128" => Some(128),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn fixed_int_rust_name(name: &str) -> Option<&'static str> {
    match name {
        "u8" => Some("u8"),
        "u16" => Some("u16"),
        "u32" => Some("u32"),
        "u64" => Some("u64"),
        "u128" => Some("u128"),
        "i8" => Some("i8"),
        "i16" => Some("i16"),
        "i32" => Some("i32"),
        "i64" => Some("i64"),
        "i128" => Some("i128"),
        _ => None,
    }
}

use crate::types::Ty;

#[allow(dead_code)]
pub fn ty_as_fixed_name(ty: &Ty) -> Option<String> {
    if let Ty::Named { name, args } = ty
        && args.is_empty()
        && is_fixed_int_name(name)
    {
        return Some(name.clone());
    }
    None
}

pub fn integer_family(ty: &Ty) -> Option<IntegerFamily> {
    match ty {
        Ty::Int => Some(IntegerFamily::Int),
        Ty::UInt => Some(IntegerFamily::UInt),
        Ty::Named { name, args } if args.is_empty() && is_fixed_int_name(name) => {
            Some(IntegerFamily::Fixed(name.clone()))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegerFamily {
    Int,
    UInt,
    Fixed(String),
}
