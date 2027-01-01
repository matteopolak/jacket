//! The value of a float constant that has no type yet.
use std::sync::{Arc, OnceLock};

use super::floats::{self, FloatLiteralPrecision};
use crate::wide_float::{self, Arith, Bytes, WideFloat};

/// A float constant as every format reads it: the `float64` value, and what evaluating the same
/// expression in `float128` or x87 gives. A `float16` literal is read from its digits; `float16`
/// arithmetic, like `float32`'s, is `float64`'s rounded. Only the constructors make one, so the
/// readings always describe one expression.
///
/// ```
/// use jaic_syntax::lexer::FloatConst;
/// use jaic_syntax::wide_float::{self, Arith, WideFloat};
///
/// let quad = WideFloat::Binary128;
/// let tenth = FloatConst::decimal("0.1", 0.1);
/// let three = FloatConst::binary(Arith::Mul, &tenth, &FloatConst::from_int(3));
///
/// assert_eq!(three.value(), 0.1 * 3.0);
/// assert_ne!(three.wide(quad), wide_float::from_f64(quad, three.value()));
/// // A value that has a type widens as it is.
/// assert_eq!(
///     three.typed().wide(quad),
///     wide_float::from_f64(quad, three.value())
/// );
/// ```
#[derive(Clone)]
pub struct FloatConst {
    value: f64,
    precision: FloatLiteralPrecision,
    /// `None` when every format holds exactly `value`.
    wide: Option<Arc<Wide>>,
}

/// The formats that are read, one slot each in `Wide::readings`.
const FORMATS: [WideFloat; 3] = [WideFloat::Binary128, WideFloat::X87, WideFloat::Binary16];

fn slot(format: WideFloat) -> usize {
    match format.format() {
        WideFloat::X87 => 1,
        WideFloat::Binary16 => 2,
        _ => 0,
    }
}

struct Wide {
    source: Source,
    /// Read from `source` when first asked for, so a program without wide floats pays nothing.
    readings: [OnceLock<Bytes>; 3],
}

enum Source {
    /// A decimal literal, without `_` separators.
    Decimal {
        text: Box<str>,
        negative: bool,
    },
    /// A `0h` pattern of 4 or 32 digits.
    Pattern {
        format: WideFloat,
        bits: u128,
    },
    /// Arithmetic, whose readings are all known.
    Computed,
}

impl Wide {
    fn new(source: Source) -> Arc<Wide> {
        Arc::new(Wide {
            source,
            readings: Default::default(),
        })
    }

    fn reading(&self, format: WideFloat) -> Bytes {
        let format = format.format();

        *self.readings[slot(format)].get_or_init(|| match &self.source {
            Source::Decimal {
                text,
                negative,
            } => {
                // The lexer only makes a literal of text that reads as a number.
                let bytes = wide_float::parse_decimal(format, text).unwrap_or_default();

                if *negative {
                    wide_float::neg(format, &bytes)
                } else {
                    bytes
                }
            }
            Source::Pattern {
                format: written,
                bits,
            } => {
                let bytes = bits.to_le_bytes();

                if *written == format {
                    bytes
                } else {
                    wide_float::convert(*written, format, &bytes)
                }
            }
            Source::Computed => unreachable!("computed readings are set when made"),
        })
    }
}

/// Whether the decimal number `text` is exactly `value`, its nearest `f64`. May answer `false`
/// for a number of more than 38 digits that is.
fn is_exact(text: &str, value: f64) -> bool {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((m, e)) => (m, e.parse::<i32>().ok()),
        None => (text, Some(0)),
    };
    let (mut digits, mut scale, mut point) = (0u128, 0i32, false);

    for c in mantissa.bytes() {
        if c == b'.' {
            point = true;
            continue;
        }

        let Some(next) = digits
            .checked_mul(10)
            .and_then(|d| d.checked_add(u128::from(c.wrapping_sub(b'0'))))
        else {
            return false;
        };

        digits = next;
        scale -= i32::from(point);
    }

    if digits == 0 {
        return true;
    }

    let Some(scale) = exponent.and_then(|e| e.checked_add(scale)) else {
        return false;
    };
    // The number as `odd * 2^two`: an `f64` holds it when `odd` has at most 53 bits.
    let Some(five) = 5u128.checked_pow(scale.unsigned_abs()) else {
        return false;
    };
    let odd = if scale >= 0 {
        digits.checked_mul(five)
    } else {
        (digits % five == 0).then(|| digits / five)
    };

    value.is_finite() && odd.is_some_and(|n| n >> n.trailing_zeros() < 1 << 53)
}

impl FloatConst {
    /// A value that has a type, or one every format reads the same: wider formats widen it.
    pub fn from_f64(value: f64) -> FloatConst {
        FloatConst {
            value,
            precision: FloatLiteralPrecision::default(),
            wide: None,
        }
    }

    /// The decimal literal `text` (no `_` separators), whose nearest `f64` is `value`.
    pub fn decimal(text: &str, value: f64) -> FloatConst {
        let wide = (!is_exact(text, value)).then(|| {
            Wide::new(Source::Decimal {
                text: text.into(),
                negative: false,
            })
        });

        FloatConst {
            wide,
            ..Self::from_f64(value)
        }
    }

    /// The constant a `0h` literal of `digits` hex digits (4, 8, 16 or 32) writes. A `float16`
    /// or `float128` pattern keeps its exact bits, which an `f64` cannot hold.
    pub(super) fn hex_pattern(digits: usize, bits: u128) -> FloatConst {
        match digits {
            4 => Self::pattern(WideFloat::Binary16, bits, floats::half_to_f64(bits as u16)),
            8 => Self::from_f64(f64::from(f32::from_bits(bits as u32))),
            16 => Self::from_f64(f64::from_bits(bits as u64)),
            _ => Self::pattern(WideFloat::Binary128, bits, floats::quad_to_f64(bits)),
        }
    }

    /// The `0h` pattern `bits` of a `float16` or `float128`, whose nearest `f64` is `value`.
    fn pattern(format: WideFloat, bits: u128, value: f64) -> FloatConst {
        FloatConst {
            wide: Some(Wide::new(Source::Pattern {
                format,
                bits,
            })),
            ..Self::from_f64(value)
        }
    }

    /// The format and bytes of a `0h` pattern, which has that format as its type.
    pub fn as_pattern(&self) -> Option<(WideFloat, Bytes)> {
        match self.wide.as_deref()?.source {
            Source::Pattern {
                format,
                bits,
            } => Some((format, bits.to_le_bytes())),
            _ => None,
        }
    }

    /// An integer constant meeting a float one.
    pub fn from_int(value: i128) -> FloatConst {
        let precision = FloatLiteralPrecision::default();

        Self::computed(value as f64, precision, |format| {
            wide_float::from_i128(format, value)
        })
    }

    /// `a op b`, `float128` and x87 each computing with their own readings.
    pub fn binary(op: Arith, a: &FloatConst, b: &FloatConst) -> FloatConst {
        let value = match op {
            Arith::Add => a.value + b.value,
            Arith::Sub => a.value - b.value,
            Arith::Mul => a.value * b.value,
            Arith::Div => a.value / b.value,
        };

        Self::computed(value, a.precision.max(b.precision), |format| {
            wide_float::arith(format, op, &a.wide(format), &b.wide(format))
        })
    }

    fn computed(
        value: f64,
        precision: FloatLiteralPrecision,
        read: impl Fn(WideFloat) -> Bytes,
    ) -> FloatConst {
        let readings = FORMATS.map(|format| match format {
            // Narrower than `float64`, whose result it rounds.
            WideFloat::Binary16 => wide_float::from_f64(format, value),
            _ => read(format),
        });
        let widened = FORMATS.map(|format| wide_float::from_f64(format, value));
        let wide = (readings != widened).then(|| {
            Arc::new(Wide {
                source: Source::Computed,
                readings: readings.map(OnceLock::from),
            })
        });

        FloatConst {
            value,
            precision,
            wide,
        }
    }

    /// The constant with its sign flipped.
    #[must_use]
    pub fn negated(&self) -> FloatConst {
        let value = -self.value;
        let wide = self.wide.as_deref().map(|wide| match &wide.source {
            Source::Decimal {
                text,
                negative,
            } => Wide::new(Source::Decimal {
                text: text.clone(),
                negative: !negative,
            }),
            _ => Arc::new(Wide {
                source: Source::Computed,
                readings: FORMATS.map(|f| OnceLock::from(wide_float::neg(f, &wide.reading(f)))),
            }),
        });

        FloatConst {
            value,
            precision: self.precision,
            wide,
        }
    }

    /// The constant once it is a `float64` or `float32`: wider formats widen that value.
    #[must_use]
    pub fn typed(&self) -> FloatConst {
        FloatConst {
            wide: None,
            ..*self
        }
    }

    #[must_use]
    pub fn with_precision(mut self, precision: FloatLiteralPrecision) -> FloatConst {
        self.precision = precision;
        self
    }

    /// Whether every format reads the constant as zero. A literal such as `1.0e-400` is zero
    /// in `float64` and not in `float128`.
    pub fn is_zero(&self) -> bool {
        self.value == 0.0
            && FORMATS.into_iter().all(|format| {
                let zero = wide_float::from_f64(format, 0.0);

                wide_float::compare(format, &self.wide(format), &zero)
                    == Some(std::cmp::Ordering::Equal)
            })
    }

    /// The value read as `float64`.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Which of `float32` and `float64` can hold the constant.
    pub fn precision(&self) -> FloatLiteralPrecision {
        self.precision
    }

    /// The value read as `format`, in `wide_float`'s byte order.
    pub fn wide(&self, format: WideFloat) -> Bytes {
        match &self.wide {
            Some(wide) => wide.reading(format),
            None => wide_float::from_f64(format, self.value),
        }
    }

    /// The readings of the wider formats when they are more than `value` widened, to write the
    /// constant down with [`from_parts`](Self::from_parts).
    pub fn readings(&self) -> Option<[Bytes; 3]> {
        self.wide.as_ref()?;

        let readings = FORMATS.map(|format| self.wide(format));

        (readings != FORMATS.map(|format| wide_float::from_f64(format, self.value)))
            .then_some(readings)
    }

    /// The constant that [`value`](Self::value), [`precision`](Self::precision) and
    /// [`readings`](Self::readings) were taken from.
    pub fn from_parts(
        value: f64,
        precision: FloatLiteralPrecision,
        readings: Option<[Bytes; 3]>,
    ) -> FloatConst {
        FloatConst {
            value,
            precision,
            wide: readings.map(|readings| {
                Arc::new(Wide {
                    source: Source::Computed,
                    readings: readings.map(OnceLock::from),
                })
            }),
        }
    }

    /// Whether both are written the same, which spares reading them.
    fn same_source(&self, other: &FloatConst) -> bool {
        match (&self.wide, &other.wide) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                Arc::ptr_eq(a, b)
                    || matches!(
                        (&a.source, &b.source),
                        (
                            Source::Decimal { text: x, negative: m },
                            Source::Decimal { text: y, negative: n },
                        ) if x == y && m == n
                    )
            }
            _ => false,
        }
    }
}

/// Equal when every format reads the same bits and the precision is the same.
impl PartialEq for FloatConst {
    fn eq(&self, other: &Self) -> bool {
        self.value.to_bits() == other.value.to_bits()
            && self.precision == other.precision
            && (self.same_source(other) || self.readings() == other.readings())
    }
}

impl Eq for FloatConst {
}

/// Agrees with `==` without reading the wider formats.
impl std::hash::Hash for FloatConst {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.value.to_bits().hash(state);
        self.precision.hash(state);
    }
}

impl<Cx: ?Sized> structeq::StructEq<Cx> for FloatConst {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        // As for `f64`, any two NaNs are the same written value.
        self.value.struct_eq(&other.value, cx)
            && self.precision == other.precision
            && (self.same_source(other) || self.readings() == other.readings())
    }
}

impl std::fmt::Debug for FloatConst {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.value)?;

        match self.wide.as_deref().map(|wide| &wide.source) {
            Some(Source::Decimal {
                text,
                negative,
            }) => write!(
                f,
                " ({}{text})",
                if *negative {
                    "-"
                } else {
                    ""
                }
            )?,
            Some(Source::Pattern {
                bits, ..
            }) => write!(f, " (0h{bits:x})")?,
            Some(Source::Computed) => write!(f, " (wide {:x?})", self.readings())?,
            None => {}
        }

        write!(f, ", {:?}", self.precision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> FloatConst {
        FloatConst::decimal(text, text.parse().unwrap())
    }

    #[test]
    fn a_literal_is_read_once_from_its_digits_in_every_format() {
        for text in [
            "0.1",
            "1.5",
            "2.5e-3",
            "1.0e400",
            "1.0e-400",
            "9007199254740993.0",
            "123456789012345678901234567890123456789012.5",
            "1.00048828125000000000000000000000000000001",
        ] {
            for format in FORMATS {
                assert_eq!(
                    decimal(text).wide(format),
                    wide_float::parse_decimal(format, text).unwrap(),
                    "{text} {format:?}"
                );
            }
        }
    }

    #[test]
    fn exact_literals_are_their_float64_value() {
        for text in [
            "0.0",
            "1.5",
            "1000.0",
            "0.0009765625",
            "9007199254740992.0",
            "1.0e22",
        ] {
            assert!(decimal(text).readings().is_none(), "{text}");
            assert!(decimal(text).wide.is_none(), "{text}");
        }

        for text in ["0.1", "9007199254740993.0", "1.0e23", "1.0e400", "1.0e-400"] {
            assert!(decimal(text).readings().is_some(), "{text}");
        }
    }

    #[test]
    fn equality_and_negation_see_every_format() {
        let long = decimal("0.1000000000000000000000001");

        assert_eq!(long.value(), 0.1);
        assert_ne!(long, decimal("0.1"));
        assert_ne!(decimal("0.1"), FloatConst::from_f64(0.1));
        assert_eq!(decimal("0.1"), decimal("0.10"));
        assert_eq!(long.negated().negated(), long);

        for format in FORMATS {
            assert_eq!(
                long.negated().wide(format),
                wide_float::neg(format, &long.wide(format))
            );
        }
    }

    #[test]
    fn parts_make_the_same_constant() {
        let third = FloatConst::binary(
            Arith::Div,
            &FloatConst::from_int(1),
            &FloatConst::from_int(3),
        );
        let back = FloatConst::from_parts(third.value(), third.precision(), third.readings());

        assert_eq!(back, third);
    }
}
