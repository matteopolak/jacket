//! Float literal precision checks.

/// The precision of a floating literal.
///
/// A decimal literal is `float64`, however many digits it has. A `0h` bit pattern has the type its
/// width gives it: 4 hex digits are a `float16`, 8 a `float32`, 16 a `float64` and 32 a
/// `float128` (the checker rejects other widths).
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

/// The `f64` nearest to the binary16 value with bits `bits`.
pub(super) fn half_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 {
        -1.0
    } else {
        1.0
    };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f64::from(bits & 0x3ff);

    match exponent {
        0 => sign * fraction * 2f64.powi(-24),
        0x1f if fraction == 0.0 => sign * f64::INFINITY,
        0x1f => f64::NAN,
        _ => sign * (1.0 + fraction / 1024.0) * 2f64.powi(exponent - 15),
    }
}

/// The `f64` nearest to the binary128 value with bits `bits`, to within a rounding of its top
/// bits.
pub(super) fn quad_to_f64(bits: u128) -> f64 {
    let sign = if bits >> 127 != 0 {
        -1.0
    } else {
        1.0
    };
    let exponent = ((bits >> 112) & 0x7fff) as i32;
    let fraction = (bits & ((1u128 << 112) - 1)) as f64 / 2f64.powi(112);

    match exponent {
        0 => sign * fraction * 2f64.powi(-16382),
        0x7fff if fraction == 0.0 => sign * f64::INFINITY,
        0x7fff => f64::NAN,
        _ if exponent - 16383 > 1023 => sign * f64::INFINITY,
        _ => sign * (1.0 + fraction) * 2f64.powi(exponent - 16383),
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
        // A 64-bit pattern is exact: only an explicit cast narrows it. The narrower patterns
        // have a type of their own and take no part in `float32` inference.
        let wide = matches!(hex.bytes().filter(u8::is_ascii_hexdigit).count(), 16 | 32);

        return FloatLiteralPrecision {
            defaults_to_float64: wide,
            requires_float64: wide,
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
