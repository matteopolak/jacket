//! Float literal precision checks.

/// Default precision of a floating literal.
///
/// A decimal literal defaults to `float64`, whatever its digits; context such as a `float32`
/// declaration, parameter or operand still makes it `float32`. A normal binary exponent outside
/// -126..=127 requires `float64`, so the literal cannot become `float32` without a cast.
///
/// A `0h` bit-pattern literal is `float64` when it has 16 hex digits and `float32` otherwise;
/// the checker rejects widths other than 4, 8 and 16.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FloatLiteralPrecision {
    pub defaults_to_float64: bool,
    pub requires_float64: bool,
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

    let required = has_big_float32_exponent(value);

    FloatLiteralPrecision {
        defaults_to_float64: !required,
        requires_float64: required,
    }
}
