//! How a numeric literal was written.
use structeq::StructEq;

use super::{ExprKind, Int128};

/// How a numeric literal was written, read once when it is parsed so no later check looks at
/// the source text again.
#[derive(Clone, Copy, Debug, StructEq, PartialEq, Eq, Hash)]
#[struct_eq(crate::parser::Compare)]
pub enum Spelling {
    /// Plain digits, or digits with an exponent but no point: `255`, `1e9`.
    Decimal,
    /// A decimal number with a point: `1.5`, `.5`.
    Fractional,
    /// A hex or binary integer, or a `0h` float bit pattern: `0xff`, `0b101`, `0h3f800000`.
    Radix,
}

impl Spelling {
    /// The spelling of the literal `text`.
    pub fn of(text: &str) -> Self {
        if matches!(
            text.as_bytes(),
            [b'0', b'x' | b'X' | b'b' | b'B' | b'h' | b'H', ..]
        ) {
            Self::Radix
        } else if text.contains('.') {
            Self::Fractional
        } else {
            Self::Decimal
        }
    }
}

impl ExprKind {
    /// An integer literal written as `text`.
    pub fn int_literal(value: u128, text: &str) -> Self {
        Self::Int(Int128::new(value), Spelling::of(text))
    }

    /// A float literal written as `text`.
    pub fn float_literal(value: &crate::lexer::FloatConst, text: &str) -> Self {
        let precision = crate::lexer::float_literal_precision(text, value.value());

        Self::Float(value.clone().with_precision(precision), Spelling::of(text))
    }
}

#[cfg(test)]
mod tests {
    use super::Spelling;

    #[test]
    fn spelling_follows_the_prefix_and_point() {
        for (text, spelling) in [
            ("255", Spelling::Decimal),
            ("1e9", Spelling::Decimal),
            ("0", Spelling::Decimal),
            ("1.5", Spelling::Fractional),
            (".5", Spelling::Fractional),
            ("0xff", Spelling::Radix),
            ("0XFF", Spelling::Radix),
            ("0b101", Spelling::Radix),
            ("0H3f800000", Spelling::Radix),
        ] {
            assert_eq!(Spelling::of(text), spelling, "{text}");
        }
    }
}
