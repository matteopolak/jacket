//! Floating point as SSE computes it, on bit patterns, so that every host gives the same
//! bytes: which operand's `NaN` comes out, and the default `NaN`, are x86's.
#![expect(
    clippy::float_cmp,
    clippy::neg_cmp_op_on_partial_ord,
    reason = "the processor compares exactly, and unordered operands are cases of their own"
)]
use super::super::sem::Ty;

/// A lane's bytes: 4 or 8.
pub(super) fn bytes(ty: Ty) -> usize {
    if matches!(ty, Ty::F32 | Ty::I32) {
        4
    } else {
        8
    }
}

/// The value of a lane, exactly (every `f32` is an `f64`).
pub(super) fn value(ty: Ty, bits: u64) -> f64 {
    if bytes(ty) == 4 {
        f64::from(f32::from_bits(low32(bits)))
    } else {
        f64::from_bits(bits)
    }
}

fn low32(bits: u64) -> u32 {
    u32::try_from(bits & 0xffff_ffff).unwrap_or(0)
}

pub(super) fn is_nan(ty: Ty, bits: u64) -> bool {
    value(ty, bits).is_nan()
}

/// A `NaN` with its quiet bit set, keeping the payload.
pub(super) fn quiet(ty: Ty, bits: u64) -> u64 {
    bits | if bytes(ty) == 4 {
        1 << 22
    } else {
        1 << 51
    }
}

/// The `NaN` an invalid operation makes.
fn default_nan(ty: Ty) -> u64 {
    if bytes(ty) == 4 {
        0xffc0_0000
    } else {
        0xfff8_0000_0000_0000
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Arithmetic {
    Add,
    Sub,
    Mul,
    Div,
}

/// `a op b` rounded to nearest even in the lane's precision.
pub(super) fn arithmetic(ty: Ty, op: Arithmetic, a: u64, b: u64) -> u64 {
    if is_nan(ty, a) {
        return quiet(ty, a);
    }

    if is_nan(ty, b) {
        return quiet(ty, b);
    }

    if bytes(ty) == 4 {
        let (a, b) = (f32::from_bits(low32(a)), f32::from_bits(low32(b)));
        let r = match op {
            Arithmetic::Add => a + b,
            Arithmetic::Sub => a - b,
            Arithmetic::Mul => a * b,
            Arithmetic::Div => a / b,
        };

        if r.is_nan() {
            default_nan(ty)
        } else {
            u64::from(r.to_bits())
        }
    } else {
        let (a, b) = (f64::from_bits(a), f64::from_bits(b));
        let r = match op {
            Arithmetic::Add => a + b,
            Arithmetic::Sub => a - b,
            Arithmetic::Mul => a * b,
            Arithmetic::Div => a / b,
        };

        if r.is_nan() {
            default_nan(ty)
        } else {
            r.to_bits()
        }
    }
}

/// `min` and `max` return the second operand when unordered or when both are zero.
pub(super) fn extreme(ty: Ty, smallest: bool, a: u64, b: u64) -> u64 {
    let (x, y) = (value(ty, a), value(ty, b));
    let first = if smallest {
        x < y
    } else {
        x > y
    };

    if first {
        a
    } else {
        b
    }
}

pub(super) fn square_root(ty: Ty, a: u64) -> u64 {
    if is_nan(ty, a) {
        return quiet(ty, a);
    }

    if bytes(ty) == 4 {
        let r = f32::from_bits(low32(a)).sqrt();

        if r.is_nan() {
            default_nan(ty)
        } else {
            u64::from(r.to_bits())
        }
    } else {
        let r = f64::from_bits(a).sqrt();

        if r.is_nan() {
            default_nan(ty)
        } else {
            r.to_bits()
        }
    }
}

/// `1 / a`, or `1 / sqrt(a)`: exact, where a processor approximates.
pub(super) fn reciprocal(ty: Ty, root: bool, a: u64) -> u64 {
    if is_nan(ty, a) {
        return quiet(ty, a);
    }

    if bytes(ty) == 4 {
        let x = f32::from_bits(low32(a));
        let r = if root {
            1.0 / x.sqrt()
        } else {
            1.0 / x
        };

        if r.is_nan() {
            default_nan(ty)
        } else {
            u64::from(r.to_bits())
        }
    } else {
        let x = f64::from_bits(a);
        let r = if root {
            1.0 / x.sqrt()
        } else {
            1.0 / x
        };

        if r.is_nan() {
            default_nan(ty)
        } else {
            r.to_bits()
        }
    }
}

/// `a * b + c` rounded once, after negating the product or the addend. `NaN`s come out in
/// the order `a`, `b`, `c`.
pub(super) fn fused(ty: Ty, a: u64, b: u64, c: u64, negate: bool, subtract: bool) -> u64 {
    for operand in [a, b, c] {
        if is_nan(ty, operand) {
            return quiet(ty, operand);
        }
    }

    if bytes(ty) == 4 {
        let [mut a, b, mut c] = [a, b, c].map(|x| f32::from_bits(low32(x)));

        if negate {
            a = -a;
        }

        if subtract {
            c = -c;
        }

        let r = a.mul_add(b, c);

        if r.is_nan() {
            default_nan(ty)
        } else {
            u64::from(r.to_bits())
        }
    } else {
        let [mut a, b, mut c] = [a, b, c].map(f64::from_bits);

        if negate {
            a = -a;
        }

        if subtract {
            c = -c;
        }

        let r = a.mul_add(b, c);

        if r.is_nan() {
            default_nan(ty)
        } else {
            r.to_bits()
        }
    }
}

/// A subnormal as a zero of its sign.
pub(super) fn flush(ty: Ty, bits: u64) -> u64 {
    let (exponent, sign) = if bytes(ty) == 4 {
        (0x7f80_0000, 0x8000_0000)
    } else {
        (0x7ff0_0000_0000_0000, 0x8000_0000_0000_0000)
    };

    if bits & exponent == 0 {
        bits & sign
    } else {
        bits
    }
}

/// The rounding of the `RC` field and of `round`'s immediate: nearest, down, up, toward zero.
pub(super) fn round(x: f64, mode: u32) -> f64 {
    match mode & 3 {
        0 => x.round_ties_even(),
        1 => x.floor(),
        2 => x.ceil(),
        _ => x.trunc(),
    }
}

/// `round` and `rndscale`: to a multiple of `2^-scale`.
pub(super) fn round_lane(ty: Ty, a: u64, mode: u32, scale: u32) -> u64 {
    if is_nan(ty, a) {
        return quiet(ty, a);
    }

    let factor = f64::from(1u32 << scale);
    let x = value(ty, a);
    // From `2^52` on every value is already an integer, and scaling could overflow.
    let r = if x.abs() < 2f64.powi(52) {
        (round(x * factor, mode) / factor).copysign(x)
    } else {
        x
    };

    if bytes(ty) == 4 {
        u64::from(narrow(r).to_bits())
    } else {
        r.to_bits()
    }
}

/// `x` as a `f32`, rounded to nearest even.
#[expect(clippy::cast_possible_truncation, reason = "the rounding is the point")]
pub(super) fn narrow(x: f64) -> f32 {
    x as f32
}

/// A float converted to an integer of `bytes`, rounded by `mode`. Out of range and `NaN`
/// give the "integer indefinite": the smallest signed value, or all ones unsigned.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the range is checked first"
)]
pub(super) fn to_integer(x: f64, mode: u32, bytes: usize, unsigned: bool) -> u64 {
    let r = round(x, mode);
    let bits = i32::try_from(bytes * 8).unwrap_or(64);
    let (low, high) = if unsigned {
        (-1.0, 2f64.powi(bits))
    } else {
        (-2f64.powi(bits - 1), 2f64.powi(bits - 1))
    };
    let inside = if unsigned {
        r > low && r < high
    } else {
        r >= low && r < high
    };

    match (inside, unsigned) {
        (true, _) => (r as i128).cast_unsigned() as u64 & super::low(bytes),
        (false, true) => super::low(bytes),
        (false, false) => 1 << (bytes * 8 - 1),
    }
}

/// An integer as a float of `ty`, rounded to nearest even.
#[expect(clippy::cast_precision_loss, reason = "the rounding is the point")]
pub(super) fn from_integer(ty: Ty, value: i128) -> u64 {
    if bytes(ty) == 4 {
        u64::from((value as f32).to_bits())
    } else {
        (value as f64).to_bits()
    }
}

/// `f32` to `f64` or back, keeping a `NaN`'s payload.
pub(super) fn convert(from: Ty, bits: u64) -> u64 {
    if bytes(from) == 4 {
        let x = low32(bits);

        if f32::from_bits(x).is_nan() {
            let sign = u64::from(x >> 31) << 63;
            return sign | 0x7ff8_0000_0000_0000 | u64::from(x & 0x7f_ffff) << 29;
        }

        f64::from(f32::from_bits(x)).to_bits()
    } else {
        let x = f64::from_bits(bits);

        if x.is_nan() {
            let sign = low32(bits >> 32) & 0x8000_0000;
            return u64::from(sign | 0x7fc0_0000 | low32(bits >> 29) & 0x7f_ffff);
        }

        u64::from(narrow(x).to_bits())
    }
}

/// Whether predicate `p` of `cmpps` (0 to 31) holds.
pub(super) fn compares(ty: Ty, p: u64, a: u64, b: u64) -> bool {
    let (a, b) = (value(ty, a), value(ty, b));
    let unordered = a.is_nan() || b.is_nan();

    match p & 15 {
        0 => a == b,
        1 => a < b,
        2 => a <= b,
        3 => unordered,
        4 => a != b,
        5 => !(a < b),
        6 => !(a <= b),
        7 => !unordered,
        8 => a == b || unordered,
        9 => !(a >= b),
        10 => !(a > b),
        11 => false,
        12 => !unordered && a != b,
        13 => a >= b,
        14 => a > b,
        _ => true,
    }
}

/// A half-precision value as a single.
pub(super) fn half_to_single(half: u64) -> u64 {
    let half = low32(half);
    let sign = (half & 0x8000) << 16;
    let exponent = half >> 10 & 0x1f;
    let fraction = half & 0x3ff;
    let bits = match exponent {
        0 if fraction == 0 => sign,
        0 => {
            // A subnormal half is a normal single.
            let shift = fraction.leading_zeros() - 21;
            sign | (113 - shift) << 23 | (fraction << shift & 0x3ff) << 13
        }
        31 if fraction == 0 => sign | 0x7f80_0000,
        31 => sign | 0x7fc0_0000 | fraction << 13,
        _ => sign | (exponent + 112) << 23 | fraction << 13,
    };

    u64::from(bits)
}

/// A single as a half, rounded by `mode`.
pub(super) fn single_to_half(single: u64, mode: u32) -> u64 {
    let x = low32(single);
    let sign = x >> 16 & 0x8000;
    let exponent = x >> 23 & 0xff;
    let fraction = x & 0x7f_ffff;

    if exponent == 0xff {
        let payload = if fraction == 0 {
            0
        } else {
            0x200 | fraction >> 13
        };
        return u64::from(sign | 0x7c00 | payload);
    }

    // The exact value is `significand * 2^(power - 23)`.
    let (significand, power) = if exponent == 0 {
        (fraction, -126)
    } else {
        (
            fraction | 0x80_0000,
            i32::try_from(exponent).unwrap_or(0) - 127,
        )
    };
    // The place of the half's last bit: 10 below its leading one, at least 2^-24.
    let unit = (power - 10).max(-24);
    let drop = u32::try_from(unit - (power - 23)).unwrap_or(0).min(31);
    let kept = significand >> drop;
    let rest = significand & ((1 << drop) - 1);
    let half_unit = if drop == 0 {
        0
    } else {
        1 << (drop - 1)
    };
    let negative = sign != 0;
    let up = match mode & 3 {
        0 => rest > half_unit || (rest == half_unit && drop > 0 && kept & 1 == 1),
        1 => negative && rest != 0,
        2 => !negative && rest != 0,
        _ => false,
    };
    // Adding the rounded significand to the exponent field carries into it by itself.
    let magnitude = (u32::try_from(unit + 24).unwrap_or(0) << 10) + kept + u32::from(up);

    if magnitude >= 0x7c00 {
        // Overflow goes to infinity unless the rounding points back toward zero.
        let infinite = match mode & 3 {
            0 => true,
            1 => negative,
            2 => !negative,
            _ => false,
        };

        return u64::from(
            sign | if infinite {
                0x7c00
            } else {
                0x7bff
            },
        );
    }

    u64::from(sign | magnitude)
}
