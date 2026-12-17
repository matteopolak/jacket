//! Float literal precision checks.

/// The precision of a floating literal.
///
/// A decimal literal is `float64`, however many digits it has. A `0h` bit pattern has the type its
/// width gives it: 16 hex digits are a `float64`, 8 a `float32` (the checker rejects widths other
/// than 4, 8 and 16).
///
/// A decimal literal also records whether `float32` can hold it: more than eight fractional
/// digits (trailing zeros ignored, integer digits excluded, and below one the leading zeros too,
/// so `0.000000001` is one digit), or a normal binary exponent outside -126..=127, require
/// `float64`, and a constant that does is converted to `float32` only by an explicit cast. This
/// is independent of whether rounding to `float32` happens to preserve the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, structeq::StructEq)]
pub struct FloatLiteralPrecision {
    pub defaults_to_float64: bool,
    pub requires_float64: bool,
    pub requires_float64_due_to_significant_digits: bool,
}

impl Default for FloatLiteralPrecision {
    fn default() -> Self {
        Self {
            defaults_to_float64: true,
            requires_float64: false,
            requires_float64_due_to_significant_digits: false,
        }
    }
}

/// Whether `value` is a normal number whose binary exponent falls outside the `float32` range.
/// Zero, subnormals, infinities and NaN are not.
pub fn has_big_float32_exponent(value: f64) -> bool {
    let encoded = ((value.to_bits() >> 52) & 0x7ff) as i32;
    encoded != 0 && encoded != 0x7ff && !(-126..=127).contains(&(encoded - 1023))
}

/// Works out the precision rules for the float literal spelled `text`, whose value is `value`.
pub fn float_literal_precision(text: &str, value: f64) -> FloatLiteralPrecision {
    if let Some(hex) = text.strip_prefix("0h").or_else(|| text.strip_prefix("0H")) {
        return FloatLiteralPrecision {
            defaults_to_float64: hex.bytes().filter(u8::is_ascii_hexdigit).count() == 16,
            ..Default::default()
        };
    }

    let mantissa = text.split(['e', 'E']).next().unwrap_or("").replace('_', "");
    let fractional = mantissa
        .split_once('.')
        .map_or("", |(_, fraction)| fraction);
    let fractional = fractional.trim_end_matches('0');
    let below_one = mantissa
        .split('.')
        .next()
        .unwrap_or("")
        .bytes()
        .all(|b| b == b'0');
    let counted = if below_one {
        fractional.trim_start_matches('0').len()
    } else {
        fractional.len()
    };
    let significant = counted > 8;
    let required = significant || has_big_float32_exponent(value);

    FloatLiteralPrecision {
        defaults_to_float64: true,
        requires_float64: required,
        requires_float64_due_to_significant_digits: significant,
    }
}
