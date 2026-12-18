//! The one definition of `s128` and `u128` arithmetic.
//!
//! Constant folding in `sema` and the interpreter compute 128-bit integer results here, with the
//! rules `crate::int_arith` gives the narrower types: `+ - *` wrap, `MIN / -1` wraps to `MIN` and
//! `MIN % -1` is 0, a shift by 128 or more gives 0 (a signed right shift fills with the sign),
//! and a float converts by truncating toward zero, saturating at the type's range, `NaN` being 0.
//!
//! Values are `u128` bit patterns; `signed` says how to read them.
use std::cmp::Ordering;

/// The two-operand operations of `ir::WideIntOp::Arith`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
}

/// `a op b`; `None` for a division or remainder by zero.
pub fn arith(op: Arith, signed: bool, a: u128, b: u128) -> Option<u128> {
    Some(match op {
        Arith::Add => a.wrapping_add(b),
        Arith::Sub => a.wrapping_sub(b),
        Arith::Mul => a.wrapping_mul(b),
        Arith::Div | Arith::Rem if b == 0 => return None,
        Arith::Div if signed => (a as i128).wrapping_div(b as i128) as u128,
        Arith::Rem if signed => (a as i128).wrapping_rem(b as i128) as u128,
        Arith::Div => a / b,
        Arith::Rem => a % b,
        Arith::And => a & b,
        Arith::Or => a | b,
        Arith::Xor => a ^ b,
    })
}

/// Whether `a op b` (`Add`, `Sub` or `Mul`) leaves the type's range.
pub fn overflows(op: Arith, signed: bool, a: u128, b: u128) -> bool {
    let (x, y) = (a as i128, b as i128);

    match (op, signed) {
        (Arith::Add, true) => x.checked_add(y).is_none(),
        (Arith::Sub, true) => x.checked_sub(y).is_none(),
        (Arith::Mul, true) => x.checked_mul(y).is_none(),
        (Arith::Add, false) => a.checked_add(b).is_none(),
        (Arith::Sub, false) => a.checked_sub(b).is_none(),
        (Arith::Mul, false) => a.checked_mul(b).is_none(),
        _ => false,
    }
}

/// `a << amount`: 0 once every bit has moved out.
pub fn shl(a: u128, amount: u64) -> u128 {
    if amount >= 128 {
        0
    } else {
        a << amount
    }
}

/// `a >> amount`, filling with the sign bit when `signed`.
pub fn shr(signed: bool, a: u128, amount: u64) -> u128 {
    let amount = amount.min(127 + u64::from(!signed)) as u32;

    match (signed, amount) {
        (false, 128) => 0,
        (true, _) => ((a as i128) >> amount) as u128,
        (false, _) => a >> amount,
    }
}

/// How `a` and `b` order as values of the type.
pub fn compare(signed: bool, a: u128, b: u128) -> Ordering {
    if signed {
        (a as i128).cmp(&(b as i128))
    } else {
        a.cmp(&b)
    }
}

/// `x` truncated toward zero, saturating at the type's range; `NaN` is 0.
pub fn from_f64(signed: bool, x: f64) -> u128 {
    // `as` truncates, saturates at the target's range and turns `NaN` into 0.
    if signed {
        x as i128 as u128
    } else {
        x as u128
    }
}

/// `a` rounded to the nearest `f64`, ties to even.
pub fn to_f64(signed: bool, a: u128) -> f64 {
    if signed {
        a as i128 as f64
    } else {
        a as f64
    }
}

/// `a` rounded to the nearest `f32`, ties to even (once, not through `f64`).
pub fn to_f32(signed: bool, a: u128) -> f32 {
    if signed {
        a as i128 as f32
    } else {
        a as f32
    }
}

/// The value held in the 16 bytes of `bytes`, stored in the target's byte order.
pub fn from_bytes(bytes: [u8; 16], big_endian: bool) -> u128 {
    if big_endian {
        u128::from_be_bytes(bytes)
    } else {
        u128::from_le_bytes(bytes)
    }
}

/// The 16 bytes that hold `v` in the target's byte order.
pub fn to_bytes(v: u128, big_endian: bool) -> [u8; 16] {
    if big_endian {
        v.to_be_bytes()
    } else {
        v.to_le_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u128 = i128::MIN as u128;

    #[test]
    fn signed_division_wraps_at_the_minimum() {
        assert_eq!(arith(Arith::Div, true, MIN, u128::MAX), Some(MIN));
        assert_eq!(arith(Arith::Rem, true, MIN, u128::MAX), Some(0));
        assert_eq!(arith(Arith::Div, true, 7, 0), None);
        assert_eq!(arith(Arith::Div, false, u128::MAX, 2), Some(u128::MAX / 2));
        assert_eq!(
            arith(Arith::Div, true, (-7i128) as u128, 2),
            Some((-3i128) as u128)
        );
    }

    #[test]
    fn shifts_past_the_width() {
        assert_eq!(shl(1, 127), MIN);
        assert_eq!(shl(1, 128), 0);
        assert_eq!(shr(true, MIN, 200), u128::MAX);
        assert_eq!(shr(false, MIN, 127), 1);
        assert_eq!(shr(false, MIN, 128), 0);
        assert_eq!(shr(true, 4, 1000), 0);
    }

    #[test]
    fn overflow_follows_signedness() {
        assert!(overflows(Arith::Add, true, i128::MAX as u128, 1));
        assert!(!overflows(Arith::Add, false, i128::MAX as u128, 1));
        assert!(overflows(Arith::Sub, false, 0, 1));
        assert!(overflows(Arith::Mul, false, 1 << 64, 1 << 64));
        assert!(!overflows(
            Arith::Mul,
            true,
            (-1i128) as u128,
            (-1i128) as u128
        ));
    }

    #[test]
    fn overflow_matches_checked_arithmetic_at_the_edges() {
        let edges = [i128::MIN, i128::MIN + 1, -1, 0, 1, i128::MAX - 1, i128::MAX];

        for x in edges {
            for y in edges {
                let (a, b) = (x as u128, y as u128);

                assert_eq!(
                    overflows(Arith::Add, true, a, b),
                    x.checked_add(y).is_none()
                );
                assert_eq!(
                    overflows(Arith::Sub, true, a, b),
                    x.checked_sub(y).is_none()
                );
                assert_eq!(
                    overflows(Arith::Mul, true, a, b),
                    x.checked_mul(y).is_none()
                );
                assert_eq!(
                    overflows(Arith::Add, false, a, b),
                    a.checked_add(b).is_none()
                );
                assert_eq!(
                    overflows(Arith::Sub, false, a, b),
                    a.checked_sub(b).is_none()
                );
                assert_eq!(
                    overflows(Arith::Mul, false, a, b),
                    a.checked_mul(b).is_none()
                );
            }
        }

        assert!(overflows(Arith::Mul, false, u128::MAX, u128::MAX));
        assert!(overflows(Arith::Mul, true, MIN, u128::MAX));
    }

    #[test]
    fn floats_saturate_and_round() {
        assert_eq!(from_f64(true, -1.9), (-1i128) as u128);
        assert_eq!(from_f64(false, -1.0), 0);
        assert_eq!(from_f64(false, f64::NAN), 0);
        assert_eq!(from_f64(true, 1e40), i128::MAX as u128);
        // 2^128 and -2^127, written out: `powi`'s precision is unspecified.
        assert_eq!(
            to_f64(false, u128::MAX),
            340_282_366_920_938_463_463_374_607_431_768_211_456.0
        );
        assert_eq!(
            to_f64(true, MIN),
            -170_141_183_460_469_231_731_687_303_715_884_105_728.0
        );
        assert_eq!(compare(true, MIN, 0), Ordering::Less);
        assert_eq!(compare(false, MIN, 0), Ordering::Greater);
    }
}
