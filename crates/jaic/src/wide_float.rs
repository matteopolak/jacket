//! Software arithmetic for the C `long double` formats wider than `f64`: the x87 80-bit
//! extended format (x86-64 System V, MinGW) and IEEE binary128 (Linux `AArch64`, wasm32).
//!
//! The interpreter evaluates `float128` and `#jaic_type long_double` operations with these
//! on every host, so compile-time code and `jaic -interp` get the target's full precision, and
//! sema uses them to encode constants. Values are 16 little-endian bytes, the target's memory
//! image; for x87 the last six bytes are padding and written as zero.
//!
//! Rounding is to nearest, ties to even, everywhere. A conversion keeps a NaN's sign and the top
//! bits of its payload and makes it quiet, as the hardware does; an operation on a NaN gives
//! back the first NaN operand, quieted, and an invalid one (`0 / 0`) the default quiet NaN. The
//! x87 unit differs in two ways, which `arith` follows: of two NaN operands it returns the one
//! with the larger significand (the positive one if they are equal), and its default NaN ("real indefinite") is negative.
use std::cmp::Ordering;

/// A `long double` format wider than `f64`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum WideFloat {
    /// x87 extended precision: 64-bit significand with an explicit integer bit, 15-bit
    /// exponent; stored in 16 bytes (10 used).
    X87,
    /// IEEE 754 binary128: 113-bit significand (112 stored), 15-bit exponent.
    Binary128,
    /// IEEE 754 binary16 (`float16`): 11-bit significand (10 stored), 5-bit exponent; stored in
    /// 2 bytes.
    Binary16,
    /// C's `long double` where it is binary128, in compile-time code of a cross build whose
    /// target's `long double` is another format. It computes and is stored as `Binary128`
    /// (`format`), but stays its own type so that the program being built gets its own
    /// `long double` for a result, not a `float128`.
    LongBinary128,
}

impl WideFloat {
    /// The format that arithmetic and storage follow.
    #[must_use]
    pub fn format(self) -> WideFloat {
        match self {
            WideFloat::LongBinary128 => WideFloat::Binary128,
            other => other,
        }
    }

    /// The bytes a value takes in memory, which `Bytes` holds at its start.
    pub fn size(self) -> usize {
        match self {
            WideFloat::X87 | WideFloat::Binary128 | WideFloat::LongBinary128 => 16,
            WideFloat::Binary16 => 2,
        }
    }
}

/// Operations of the `Wide` IR intrinsic that take two operands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, jaic_codec::Codec)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
}

/// The 16 little-endian bytes of a value in memory; for x87 the last six are zero.
pub type Bytes = [u8; 16];

/// Precision and exponent range of a binary format. `bits` counts the significand including
/// the leading bit; `emin`/`emax` bound the exponent of that leading bit for normal numbers.
#[derive(Clone, Copy)]
struct Prec {
    bits: u32,
    emin: i32,
    emax: i32,
}

const P16: Prec = Prec {
    bits: 11,
    emin: -14,
    emax: 15,
};

const P32: Prec = Prec {
    bits: 24,
    emin: -126,
    emax: 127,
};

const P64: Prec = Prec {
    bits: 53,
    emin: -1022,
    emax: 1023,
};

const P80: Prec = Prec {
    bits: 64,
    emin: -16382,
    emax: 16383,
};

const P128: Prec = Prec {
    bits: 113,
    emin: -16382,
    emax: 16383,
};

/// The NaN an invalid operation gives: positive, with only the quiet bit set.
const DEFAULT_NAN: Num = Num::Nan(false, 0);

impl Prec {
    /// Exponent of the least significant bit of the smallest subnormal.
    fn min_lsb(self) -> i32 {
        self.emin - (self.bits as i32 - 1)
    }
}

/// A decoded value. `Fin(sign, m, e)` is `±m * 2^e` with `m != 0`. `Nan(sign, payload)` holds
/// the fraction bits below the exponent, the quiet bit first, aligned to bit 127.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Num {
    Nan(bool, u128),
    Inf(bool),
    Zero(bool),
    Fin(bool, u128, i32),
}

fn bit_len(m: u128) -> i32 {
    128 - m.leading_zeros() as i32
}

/// Round `±m * 2^e` (plus a nonzero amount below bit 0 of `m` when `sticky`) to `p`.
fn round(sign: bool, m: u128, e: i32, sticky: bool, p: Prec) -> Num {
    if m == 0 {
        return Num::Zero(sign);
    }

    let mut drop = bit_len(m) - p.bits as i32;

    if e + drop < p.min_lsb() {
        drop = p.min_lsb() - e;
    }

    if drop <= 0 {
        debug_assert!(!sticky, "inexact value with no bits to round away");
        return Num::Fin(sign, m << (-drop) as u32, e + drop);
    }

    let drop = drop as u32;
    let kept = if drop >= 128 {
        0
    } else {
        m >> drop
    };
    let half = drop <= 128 && (m >> (drop - 1)) & 1 == 1;
    let below = if drop > 128 {
        m
    } else {
        m & ((1u128 << (drop - 1)) - 1)
    };
    let mut kept = kept;
    let mut e = e + drop as i32;

    if half && (below != 0 || sticky || kept & 1 == 1) {
        kept += 1;

        if kept == 1u128 << p.bits {
            kept >>= 1;
            e += 1;
        }
    }

    if kept == 0 {
        return Num::Zero(sign);
    }

    if e + bit_len(kept) - 1 > p.emax {
        return Num::Inf(sign);
    }

    Num::Fin(sign, kept, e)
}

/// Biased exponent field and significand (aligned for the format's encoding) of a value
/// already rounded to `p`.
fn fields(m: u128, e: i32, p: Prec) -> (u32, u128) {
    let lead = e + bit_len(m) - 1;

    if lead < p.emin {
        // Subnormal: the significand counts units of the smallest subnormal.
        (0, m << (e - p.min_lsb()) as u32)
    } else {
        let bias = p.emax;

        (
            (lead + bias) as u32,
            m << (p.bits as i32 - bit_len(m)) as u32,
        )
    }
}

/// Encode into an IEEE interchange format with a hidden leading bit (f32, f64, binary128),
/// `exp_bits` wide.
fn encode_ieee(n: Num, p: Prec, exp_bits: u32) -> u128 {
    let frac_bits = p.bits - 1;
    let sign_at = frac_bits + exp_bits;
    let max_exp = (1u128 << exp_bits) - 1;

    match n {
        Num::Nan(s, payload) => {
            let frac = (payload >> (128 - frac_bits)) | (1u128 << (frac_bits - 1));

            ((s as u128) << sign_at) | (max_exp << frac_bits) | frac
        }
        Num::Inf(s) => ((s as u128) << sign_at) | (max_exp << frac_bits),
        Num::Zero(s) => (s as u128) << sign_at,
        Num::Fin(s, m, e) => {
            let (exp, sig) = fields(m, e, p);
            let frac = sig & ((1u128 << frac_bits) - 1);

            ((s as u128) << sign_at) | ((exp as u128) << frac_bits) | frac
        }
    }
}

fn decode_ieee(bits: u128, p: Prec, exp_bits: u32) -> Num {
    let frac_bits = p.bits - 1;
    let sign = (bits >> (frac_bits + exp_bits)) & 1 == 1;
    let exp = ((bits >> frac_bits) & ((1u128 << exp_bits) - 1)) as i32;
    let frac = bits & ((1u128 << frac_bits) - 1);
    let max_exp = (1i32 << exp_bits) - 1;

    if exp == max_exp {
        return if frac == 0 {
            Num::Inf(sign)
        } else {
            Num::Nan(sign, frac << (128 - frac_bits))
        };
    }

    if exp == 0 {
        return if frac == 0 {
            Num::Zero(sign)
        } else {
            Num::Fin(sign, frac, p.min_lsb())
        };
    }

    Num::Fin(
        sign,
        frac | (1u128 << frac_bits),
        exp - p.emax - frac_bits as i32,
    )
}

fn encode_x87(n: Num) -> u128 {
    let (sign, exp, sig): (bool, u128, u128) = match n {
        Num::Nan(s, payload) => (s, 0x7fff, 0xc000_0000_0000_0000 | (payload >> 65)),
        Num::Inf(s) => (s, 0x7fff, 0x8000_0000_0000_0000),
        Num::Zero(s) => (s, 0, 0),
        Num::Fin(s, m, e) => {
            let (exp, sig) = fields(m, e, P80);
            (s, exp as u128, sig)
        }
    };
    ((sign as u128) << 79) | (exp << 64) | sig
}

/// What an x87 operation gives when no value results from an invalid operation: the "real
/// indefinite", a negative quiet NaN with no payload.
const X87_INDEFINITE: Num = Num::Nan(true, 1u128 << 127);

/// Whether `bits` is an encoding the x87 unit rejects as an operand (an invalid operation): an
/// unnormal, a pseudo-NaN or a pseudo-infinity, all of which have a nonzero exponent field and the
/// integer bit clear.
fn x87_unsupported(bits: u128) -> bool {
    (bits >> 64) & 0x7fff != 0 && (bits >> 63) & 1 == 0
}

fn decode_x87(bits: u128) -> Num {
    let sign = (bits >> 79) & 1 == 1;
    let exp = ((bits >> 64) & 0x7fff) as i32;
    let sig = bits & u64::MAX as u128;

    if x87_unsupported(bits) {
        return X87_INDEFINITE;
    }

    if exp == 0x7fff {
        return if sig == 1u128 << 63 {
            Num::Inf(sign)
        } else {
            Num::Nan(sign, sig << 65)
        };
    }

    if sig == 0 {
        return Num::Zero(sign);
    }

    if exp == 0 {
        // Denormals (and pseudo-denormals, whose integer bit is set) share the minimum exponent.
        return Num::Fin(sign, sig, P80.min_lsb());
    }

    Num::Fin(sign, sig, exp - P80.emax - 63)
}

fn prec(fmt: WideFloat) -> Prec {
    match fmt {
        WideFloat::X87 => P80,
        WideFloat::Binary128 | WideFloat::LongBinary128 => P128,
        WideFloat::Binary16 => P16,
    }
}

fn decode(fmt: WideFloat, b: &Bytes) -> Num {
    let bits = u128::from_le_bytes(*b);

    match fmt {
        WideFloat::X87 => decode_x87(bits & ((1u128 << 80) - 1)),
        WideFloat::Binary128 | WideFloat::LongBinary128 => decode_ieee(bits, P128, 15),
        WideFloat::Binary16 => decode_ieee(bits & 0xffff, P16, 5),
    }
}

/// Encode a value already rounded to `fmt`'s precision.
fn encode(fmt: WideFloat, n: Num) -> Bytes {
    match fmt {
        WideFloat::X87 => encode_x87(n),
        WideFloat::Binary128 | WideFloat::LongBinary128 => encode_ieee(n, P128, 15),
        WideFloat::Binary16 => encode_ieee(n, P16, 5),
    }
    .to_le_bytes()
}

fn from_num(fmt: WideFloat, n: Num) -> Bytes {
    let n = match n {
        Num::Fin(s, m, e) => round(s, m, e, false, prec(fmt)),
        other => other,
    };
    encode(fmt, n)
}

/// The value of `x` in `fmt`; exact.
pub fn from_f64(fmt: WideFloat, x: f64) -> Bytes {
    from_num(fmt, decode_ieee(x.to_bits() as u128, P64, 11))
}

/// The value of `x` in `fmt`; exact.
pub fn from_f32(fmt: WideFloat, x: f32) -> Bytes {
    from_num(fmt, decode_ieee(x.to_bits() as u128, P32, 8))
}

/// The value of `v` in `fmt`, rounded to nearest, ties to even, when it needs more bits than the
/// format has.
pub fn from_i64(fmt: WideFloat, v: i64) -> Bytes {
    if v == 0 {
        return encode(fmt, Num::Zero(false));
    }

    from_num(fmt, Num::Fin(v < 0, v.unsigned_abs() as u128, 0))
}

/// The value of `v` in `fmt`, rounded to nearest, ties to even, when it needs more bits than the
/// format has.
pub fn from_u64(fmt: WideFloat, v: u64) -> Bytes {
    if v == 0 {
        return encode(fmt, Num::Zero(false));
    }

    from_num(fmt, Num::Fin(false, v as u128, 0))
}

/// The value of `v` in `fmt`, rounded to nearest, ties to even.
pub fn from_i128(fmt: WideFloat, v: i128) -> Bytes {
    if v == 0 {
        return encode(fmt, Num::Zero(false));
    }

    from_num(fmt, Num::Fin(v < 0, v.unsigned_abs(), 0))
}

/// The value of `v` in `fmt`, rounded to nearest, ties to even.
pub fn from_u128(fmt: WideFloat, v: u128) -> Bytes {
    if v == 0 {
        return encode(fmt, Num::Zero(false));
    }

    from_num(fmt, Num::Fin(false, v, 0))
}

/// The integer part of `b` (truncated toward zero) as a sign and a magnitude, `None` when the
/// magnitude needs more than 128 bits (or `b` is infinite); NaN is 0.
fn integer_part(fmt: WideFloat, b: &Bytes) -> (bool, Option<u128>) {
    match decode(fmt, b) {
        Num::Nan(..) | Num::Zero(_) => (false, Some(0)),
        Num::Inf(s) => (s, None),
        Num::Fin(s, m, e) if e >= 0 => (s, (bit_len(m) + e <= 128).then(|| m << e as u32)),
        Num::Fin(s, m, e) => (
            s,
            Some(if -e >= 128 {
                0
            } else {
                m >> (-e) as u32
            }),
        ),
    }
}

/// Conversion to `s128`: toward zero, saturating at its range; NaN is 0.
pub fn to_i128(fmt: WideFloat, b: &Bytes) -> i128 {
    match integer_part(fmt, b) {
        (false, Some(m)) => i128::try_from(m).unwrap_or(i128::MAX),
        (true, Some(m)) if m <= i128::MIN.unsigned_abs() => 0i128.wrapping_sub_unsigned(m),
        (false, _) => i128::MAX,
        (true, _) => i128::MIN,
    }
}

/// Conversion to `u128`: toward zero, saturating at its range; NaN is 0.
pub fn to_u128(fmt: WideFloat, b: &Bytes) -> u128 {
    match integer_part(fmt, b) {
        (true, _) => 0,
        (false, m) => m.unwrap_or(u128::MAX),
    }
}

/// The decimal number `text` (digits with an optional `.`, `_` separators and an optional
/// `e`/`E` exponent) in `fmt`, rounded once to nearest, ties to even. `None` when `text` is not
/// such a number.
pub fn parse_decimal(fmt: WideFloat, text: &str) -> Option<Bytes> {
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(i) => (
            &text[..i],
            text[i + 1..].replace('_', "").parse::<i64>().ok()?,
        ),
        None => (text, 0),
    };
    let mut digits = Big::default();
    let mut scale = exponent;
    let mut seen_point = false;
    let mut any = false;

    for c in mantissa.chars() {
        match c {
            '_' => {}
            '.' if !seen_point => seen_point = true,
            '0'..='9' => {
                any = true;
                digits.mul_add(10, u64::from(c as u8 - b'0'));
                scale -= i64::from(seen_point);
            }
            _ => return None,
        }
    }

    if !any {
        return None;
    }

    let p = prec(fmt);

    if digits.is_zero() {
        return Some(encode(fmt, Num::Zero(false)));
    }

    // Far outside the format's range either way (binary128's largest is about 1.2e4932 and its
    // smallest subnormal 6.5e-4966); the bound keeps the big numbers small.
    let order = digits.bit_len() as i64 * 3 / 10 + scale;

    if order > 5000 {
        return Some(encode(fmt, Num::Inf(false)));
    }

    if order < -5100 {
        return Some(encode(fmt, Num::Zero(false)));
    }

    let (mut numerator, mut denominator) = (digits, Big::from(1));

    for _ in 0..scale.unsigned_abs() {
        if scale > 0 {
            numerator.mul_add(10, 0);
        } else {
            denominator.mul_add(10, 0);
        }
    }

    // Enough quotient bits for the format's precision plus a round and a sticky bit.
    let want = p.bits as i64 + 3;
    let shift = (want + denominator.bit_len() as i64 - numerator.bit_len() as i64).max(0);

    numerator.shl(shift as u32);
    let (quotient, exact) = numerator.div(&denominator);
    // Keep the top 120 bits of the quotient; anything below joins the sticky bit.
    let extra = quotient.bit_len().saturating_sub(120);
    let sticky = !exact || quotient.any_below(extra);
    let top = quotient.shr_to_u128(extra);

    Some(encode(
        fmt,
        round(false, top, extra as i32 - shift as i32, sticky, p),
    ))
}

/// A natural number in little-endian 64-bit words, for `parse_decimal`.
#[derive(Clone, Default)]
struct Big(Vec<u64>);

impl From<u64> for Big {
    fn from(v: u64) -> Self {
        Big(vec![v])
    }
}

impl Big {
    fn is_zero(&self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }

    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }

    fn bit_len(&self) -> u32 {
        let mut words = self.0.len();

        while words > 0 && self.0[words - 1] == 0 {
            words -= 1;
        }

        match words {
            0 => 0,
            n => (n as u32 - 1) * 64 + 64 - self.0[n - 1].leading_zeros(),
        }
    }

    /// `self = self * factor + add`.
    fn mul_add(&mut self, factor: u64, add: u64) {
        let mut carry = u128::from(add);

        for w in &mut self.0 {
            let t = u128::from(*w) * u128::from(factor) + carry;

            *w = t as u64;
            carry = t >> 64;
        }

        if carry != 0 {
            self.0.push(carry as u64);
        }
    }

    fn shl(&mut self, bits: u32) {
        let (words, bits) = ((bits / 64) as usize, bits % 64);
        let mut out = vec![0u64; words];
        let mut carry = 0u64;

        for &w in &self.0 {
            out.push((w << bits) | carry);
            carry = if bits == 0 {
                0
            } else {
                w >> (64 - bits)
            };
        }

        out.push(carry);
        self.0 = out;
        self.trim();
    }

    fn bit(&self, i: u32) -> bool {
        self.0
            .get((i / 64) as usize)
            .is_some_and(|w| (w >> (i % 64)) & 1 == 1)
    }

    fn any_below(&self, bits: u32) -> bool {
        (0..bits).any(|i| self.bit(i))
    }

    /// The bits from `from` up, which must fit in 128.
    fn shr_to_u128(&self, from: u32) -> u128 {
        (0..128).fold(0u128, |acc, i| acc | (u128::from(self.bit(from + i)) << i))
    }

    fn ge(&self, other: &Big) -> bool {
        let n = self.0.len().max(other.0.len());

        for i in (0..n).rev() {
            let (a, b) = (
                self.0.get(i).copied().unwrap_or(0),
                other.0.get(i).copied().unwrap_or(0),
            );

            if a != b {
                return a > b;
            }
        }

        true
    }

    fn sub(&mut self, other: &Big) {
        let mut borrow = false;

        for (i, w) in self.0.iter_mut().enumerate() {
            let (d, b1) = w.overflowing_sub(other.0.get(i).copied().unwrap_or(0));
            let (d, b2) = d.overflowing_sub(u64::from(borrow));

            *w = d;
            borrow = b1 || b2;
        }

        self.trim();
    }

    /// The quotient and whether the remainder is zero, by shift and subtract.
    fn div(&self, d: &Big) -> (Big, bool) {
        let mut rem = Big::default();
        let mut quotient = Big(vec![0; self.0.len()]);

        for i in (0..self.bit_len()).rev() {
            rem.shl(1);

            if self.bit(i) {
                if rem.0.is_empty() {
                    rem.0.push(1);
                } else {
                    rem.0[0] |= 1;
                }
            }

            if rem.ge(d) {
                rem.sub(d);
                quotient.0[(i / 64) as usize] |= 1 << (i % 64);
            }
        }

        quotient.trim();
        (quotient, rem.is_zero())
    }
}

/// Round to a narrower format `p`, encoded `exp_bits` wide.
fn narrow(fmt: WideFloat, b: &Bytes, p: Prec, exp_bits: u32) -> u128 {
    let n = match decode(fmt, b) {
        Num::Fin(s, m, e) => round(s, m, e, false, p),
        other => other,
    };
    encode_ieee(n, p, exp_bits)
}

/// The value `b` of format `from`, as the nearest value of format `to`. Exact toward a format
/// with at least as much precision and range (x87 to binary128), rounded to nearest, ties to
/// even, otherwise. A NaN keeps its sign and the top bits of its payload, made quiet.
pub fn convert(from: WideFloat, to: WideFloat, b: &Bytes) -> Bytes {
    from_num(to, decode(from, b))
}

/// The value of `b` rounded to the nearest `f64`, ties to even.
pub fn to_f64(fmt: WideFloat, b: &Bytes) -> f64 {
    f64::from_bits(narrow(fmt, b, P64, 11) as u64)
}

/// The value of `b` rounded to the nearest `f32`, ties to even.
pub fn to_f32(fmt: WideFloat, b: &Bytes) -> f32 {
    f32::from_bits(narrow(fmt, b, P32, 8) as u32)
}

/// The integer part (truncated toward zero) as an `i128`, saturating far outside the 64-bit
/// range; NaN is 0.
fn truncate(fmt: WideFloat, b: &Bytes) -> i128 {
    match decode(fmt, b) {
        Num::Nan(..) | Num::Zero(_) => 0,
        Num::Inf(s) => {
            if s {
                i128::MIN
            } else {
                i128::MAX
            }
        }
        Num::Fin(s, m, e) => {
            let magnitude = if e >= 0 {
                if bit_len(m) + e > 100 {
                    i128::MAX
                } else {
                    (m << e as u32) as i128
                }
            } else if -e >= 128 {
                0
            } else {
                (m >> (-e) as u32) as i128
            };

            if s {
                -magnitude
            } else {
                magnitude
            }
        }
    }
}

/// Conversion to `s64`: toward zero, saturating at its range; NaN is 0. Compiled code converts with
/// `llvm.fptosi.sat`, so a value past the range is `i64::MAX` or `i64::MIN`, not the x87 `fistp` result.
pub fn to_i64(fmt: WideFloat, b: &Bytes) -> i64 {
    truncate(fmt, b).clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Conversion to `u64`; out-of-range values saturate.
pub fn to_u64(fmt: WideFloat, b: &Bytes) -> u64 {
    truncate(fmt, b).clamp(0, u64::MAX as i128) as u64
}

/// `b` with its sign flipped.
pub fn neg(fmt: WideFloat, b: &Bytes) -> Bytes {
    let mut out = *b;

    match fmt {
        WideFloat::X87 => out[9] ^= 0x80,
        WideFloat::Binary128 | WideFloat::LongBinary128 => out[15] ^= 0x80,
        WideFloat::Binary16 => out[1] ^= 0x80,
    }

    out
}

/// `None` when either operand is NaN (unordered).
pub fn compare(fmt: WideFloat, a: &Bytes, b: &Bytes) -> Option<Ordering> {
    let key = |n: Num| -> Option<(i8, i32, u128)> {
        // (sign class, exponent of the leading bit, significand aligned to bit 127)
        Some(match n {
            Num::Nan(..) => return None,
            Num::Zero(_) => (0, 0, 0),
            Num::Inf(s) => (
                if s {
                    -2
                } else {
                    2
                },
                0,
                0,
            ),
            Num::Fin(s, m, e) => (
                if s {
                    -1
                } else {
                    1
                },
                e + bit_len(m) - 1,
                m << m.leading_zeros(),
            ),
        })
    };
    let (x, y) = (key(decode(fmt, a))?, key(decode(fmt, b))?);

    Some(match x.0.cmp(&y.0) {
        Ordering::Equal if x.0 == 1 => (x.1, x.2).cmp(&(y.1, y.2)),
        Ordering::Equal if x.0 == -1 => (y.1, y.2).cmp(&(x.1, x.2)),
        other => other,
    })
}

/// `a op b`, rounded to nearest, ties to even.
pub fn arith(fmt: WideFloat, op: Arith, a: &Bytes, b: &Bytes) -> Bytes {
    let p = prec(fmt);
    let (x, y) = (decode(fmt, a), decode(fmt, b));

    if fmt == WideFloat::X87 {
        return encode(fmt, x87_arith(op, [a, b], x, y));
    }

    let n = match op {
        Arith::Add => add(x, y, p),
        Arith::Sub => add(x, negate(y), p),
        Arith::Mul => mul(x, y, p),
        Arith::Div => div(x, y, p),
    };
    let n = match (fmt, n) {
        (WideFloat::X87, DEFAULT_NAN) => Num::Nan(true, 0),
        _ => n,
    };

    encode(fmt, n)
}

/// `x op y` as the x87 unit gives it, where it differs from the other formats: an unsupported
/// operand or an invalid operation gives the real indefinite, and when an operand is a NaN the
/// result is the one the unit picks (a quiet NaN over a signalling one, else the larger
/// significand, else the positive one; a signalling NaN becomes quiet).
fn x87_arith(op: Arith, raw: [&Bytes; 2], x: Num, y: Num) -> Num {
    let p = P80;
    let wide = |b: &Bytes| u128::from_le_bytes(*b) & ((1u128 << 80) - 1);

    if raw.iter().any(|b| x87_unsupported(wide(b))) {
        return X87_INDEFINITE;
    }

    match (x, y) {
        (Num::Nan(sa, a), Num::Nan(sb, b)) => {
            let quiet = |payload: u128| payload >> 127 == 1;

            return if quiet(a) != quiet(b) {
                if quiet(a) {
                    x
                } else {
                    y
                }
            } else if a != b {
                if b > a {
                    y
                } else {
                    x
                }
            } else if sa && !sb {
                // The same significand: the positive one.
                y
            } else {
                x
            };
        }
        (nan @ Num::Nan(..), _) | (_, nan @ Num::Nan(..)) => return nan,
        _ => {}
    }

    let n = match op {
        Arith::Add => add(x, y, p),
        Arith::Sub => add(x, negate(y), p),
        Arith::Mul => mul(x, y, p),
        Arith::Div => div(x, y, p),
    };

    if n == DEFAULT_NAN {
        X87_INDEFINITE
    } else {
        n
    }
}

fn negate(n: Num) -> Num {
    match n {
        Num::Nan(s, payload) => Num::Nan(s, payload),
        Num::Inf(s) => Num::Inf(!s),
        Num::Zero(s) => Num::Zero(!s),
        Num::Fin(s, m, e) => Num::Fin(!s, m, e),
    }
}

/// Shift a nonzero significand so its leading bit is bit `top`, adjusting the exponent.
fn align(m: u128, e: i32, top: i32) -> (u128, i32) {
    let k = top - (bit_len(m) - 1);

    if k >= 0 {
        (m << k as u32, e - k)
    } else {
        (m >> (-k) as u32, e - k)
    }
}

fn add(x: Num, y: Num, p: Prec) -> Num {
    match (x, y) {
        (nan @ Num::Nan(..), _) | (_, nan @ Num::Nan(..)) => nan,
        (Num::Inf(a), Num::Inf(b)) if a != b => DEFAULT_NAN,
        (Num::Inf(s), _) | (_, Num::Inf(s)) => Num::Inf(s),
        (Num::Zero(a), Num::Zero(b)) => Num::Zero(a && b),
        (Num::Zero(_), v) | (v, Num::Zero(_)) => v,
        (Num::Fin(sa, ma, ea), Num::Fin(sb, mb, eb)) => {
            // Both leading bits at 125: room for a carry, and at least 12 bits below any
            // rounding position (precision is at most 113 bits).
            let (ma, ea) = align(ma, ea, 125);
            let (mb, eb) = align(mb, eb, 125);
            let ((sa, ma, ea), (sb, mb, eb)) = if ea >= eb {
                ((sa, ma, ea), (sb, mb, eb))
            } else {
                ((sb, mb, eb), (sa, ma, ea))
            };
            let shift = (ea - eb) as u32;
            // Bits shifted out are folded into bit 0 ("jamming"); it lies below the rounding
            // position, so the rounding decision is unchanged.
            let mb = if shift >= 128 {
                (mb != 0) as u128
            } else {
                let lost = mb & ((1u128 << shift) - 1) != 0;
                (mb >> shift) | lost as u128
            };

            if sa == sb {
                round(sa, ma + mb, ea, false, p)
            } else if ma == mb {
                Num::Zero(false)
            } else if ma > mb {
                round(sa, ma - mb, ea, false, p)
            } else {
                round(sb, mb - ma, ea, false, p)
            }
        }
    }
}

/// Full 256-bit product of two 128-bit values as (high, low).
fn mul_wide(a: u128, b: u128) -> (u128, u128) {
    let mask = u64::MAX as u128;
    let (a1, a0) = (a >> 64, a & mask);
    let (b1, b0) = (b >> 64, b & mask);
    let p00 = a0 * b0;
    let p01 = a0 * b1;
    let p10 = a1 * b0;
    let p11 = a1 * b1;
    let mid = (p00 >> 64) + (p01 & mask) + (p10 & mask);
    let low = (p00 & mask) | (mid << 64);
    let high = p11 + (p01 >> 64) + (p10 >> 64) + (mid >> 64);

    (high, low)
}

fn mul(x: Num, y: Num, p: Prec) -> Num {
    match (x, y) {
        (nan @ Num::Nan(..), _) | (_, nan @ Num::Nan(..)) => nan,
        (Num::Inf(_), Num::Zero(_)) | (Num::Zero(_), Num::Inf(_)) => DEFAULT_NAN,
        (Num::Inf(a), Num::Inf(b) | Num::Fin(b, ..)) | (Num::Fin(a, ..), Num::Inf(b)) => {
            Num::Inf(a != b)
        }
        (Num::Zero(a), Num::Zero(b) | Num::Fin(b, ..)) | (Num::Fin(a, ..), Num::Zero(b)) => {
            Num::Zero(a != b)
        }
        (Num::Fin(sa, ma, ea), Num::Fin(sb, mb, eb)) => {
            let (high, low) = mul_wide(ma, mb);
            let e = ea + eb;

            if high == 0 {
                return round(sa != sb, low, e, false, p);
            }

            // Keep the top 126 bits; everything below becomes the sticky flag.
            let len = 128 + bit_len(high);
            let shift = (len - 126) as u32;
            let kept = (high << (128 - shift)) | (low >> shift);
            let sticky = low & ((1u128 << shift) - 1) != 0;

            round(sa != sb, kept, e + shift as i32, sticky, p)
        }
    }
}

fn div(x: Num, y: Num, p: Prec) -> Num {
    match (x, y) {
        (nan @ Num::Nan(..), _) | (_, nan @ Num::Nan(..)) => nan,
        (Num::Inf(_), Num::Inf(_)) | (Num::Zero(_), Num::Zero(_)) => DEFAULT_NAN,
        (Num::Inf(a), Num::Zero(b) | Num::Fin(b, ..)) => Num::Inf(a != b),
        (Num::Zero(a) | Num::Fin(a, ..), Num::Inf(b)) => Num::Zero(a != b),
        (Num::Fin(a, ..), Num::Zero(b)) => Num::Inf(a != b),
        (Num::Zero(a), Num::Fin(b, ..)) => Num::Zero(a != b),
        (Num::Fin(sa, ma, ea), Num::Fin(sb, mb, eb)) => {
            let (mut r, ea) = align(ma, ea, 114);
            let (mb, eb) = align(mb, eb, 114);
            let mut e = ea - eb;

            if r < mb {
                r <<= 1;
                e -= 1;
            }

            // Restoring division: `p + 2` quotient bits, then the remainder is the sticky bit.
            let steps = p.bits + 2;
            let mut q = 0u128;

            for _ in 0..steps {
                q <<= 1;

                if r >= mb {
                    r -= mb;
                    q |= 1;
                }

                r <<= 1;
            }

            round(sa != sb, q, e - (steps as i32 - 1), r != 0, p)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [WideFloat; 2] = [WideFloat::X87, WideFloat::Binary128];

    fn bits(b: Bytes) -> u128 {
        u128::from_le_bytes(b)
    }

    /// 2^`exponent` for a normal exponent, built from its bits: `powi` may differ in the last place
    /// between runs under Miri.
    fn pow2(exponent: i32) -> f64 {
        f64::from_bits(u64::try_from(1023 + exponent).unwrap() << 52)
    }

    #[test]
    fn known_encodings() {
        // 1.0 and 1/3 as x87 and binary128 bit patterns.
        let one = from_f64(WideFloat::X87, 1.0);

        assert_eq!(bits(one), 0x3fff_8000_0000_0000_0000);
        let third = arith(
            WideFloat::X87,
            Arith::Div,
            &one,
            &from_f64(WideFloat::X87, 3.0),
        );

        assert_eq!(bits(third), 0x3ffd_aaaa_aaaa_aaaa_aaab);
        let q1 = from_f64(WideFloat::Binary128, 1.0);

        assert_eq!(bits(q1), 0x3fff_0000_0000_0000_0000_0000_0000_0000);
        let q3 = arith(
            WideFloat::Binary128,
            Arith::Div,
            &q1,
            &from_f64(WideFloat::Binary128, 3.0),
        );

        assert_eq!(bits(q3), 0x3ffd_5555_5555_5555_5555_5555_5555_5555);
        assert_eq!(
            bits(from_f64(WideFloat::Binary128, -2.5)),
            0xc000_4000_0000_0000_0000_0000_0000_0000
        );
    }

    #[test]
    fn binary16_rounds_to_nearest_even() {
        let h = WideFloat::Binary16;
        let half = |x: f64| bits(from_f64(h, x));

        assert_eq!(half(1.0), 0x3c00);
        // Halfway cases go to the even neighbour; just past halfway rounds up.
        assert_eq!(half(1.0 + pow2(-11)), 0x3c00);
        assert_eq!(half(1.0 + 3.0 * pow2(-11)), 0x3c02);
        assert_eq!(half(1.0 + pow2(-11) + pow2(-40)), 0x3c01);
        assert_eq!(half(65504.0), 0x7bff);
        assert_eq!(half(65519.0), 0x7bff);
        assert_eq!(half(65520.0), 0x7c00);
        assert_eq!(half(pow2(-25)), 0);
        assert_eq!(half(1.5 * pow2(-24)), 2);
        assert_eq!(half(-0.0), 0x8000);
        assert_eq!(half(f64::NEG_INFINITY), 0xfc00);
        assert_eq!(to_f64(h, &from_f64(h, 0.1)), 0.099_975_585_937_5);
        assert_eq!(bits(neg(h, &from_f64(h, 2.0))), 0xc000);
    }

    #[test]
    fn conversions_keep_a_nan_sign_and_payload() {
        // A signalling float32 NaN with payload bits at the top and the bottom.
        let nan = f32::from_bits(0xff90_0001);
        let half = from_f32(WideFloat::Binary16, nan);

        // Negative, quiet, and the top payload bits kept; the bottom ones do not fit.
        assert_eq!(bits(half), 0xfe80);
        assert_eq!(to_f32(WideFloat::Binary16, &half).to_bits(), 0xffd0_0000);

        for fmt in ALL {
            assert_eq!(
                to_f64(fmt, &from_f64(fmt, -f64::NAN)).to_bits(),
                (-f64::NAN).to_bits()
            );
        }

        // An invalid operation gives the default quiet NaN.
        let zero = from_f64(WideFloat::Binary128, 0.0);
        let q = arith(WideFloat::Binary128, Arith::Div, &zero, &zero);

        assert_eq!(bits(q), 0x7fff_8000_0000_0000_0000_0000_0000_0000);
    }

    #[test]
    fn x87_default_nan_is_negative_and_the_larger_nan_wins() {
        let x87 = |hi: u16, sig: u64| -> Bytes {
            ((u128::from(hi) << 64) | u128::from(sig)).to_le_bytes()
        };
        let zero = x87(0, 0);
        let inf = x87(0x7fff, 1 << 63);
        let snan = |n: u64| x87(0x7fff, (1 << 63) | n);
        let default = (0xffff, 0xc000_0000_0000_0000);
        let fields = |b: Bytes| ((bits(b) >> 64) as u16, bits(b) as u64);

        // Invalid operations give the negative "real indefinite".
        assert_eq!(
            fields(arith(WideFloat::X87, Arith::Mul, &zero, &inf)),
            default
        );
        assert_eq!(
            fields(arith(WideFloat::X87, Arith::Div, &zero, &zero)),
            default
        );
        // Of two NaNs the larger significand wins, quieted; equal ones prefer the positive.
        let r = arith(WideFloat::X87, Arith::Mul, &snan(1), &snan(2));

        assert_eq!(fields(r), (0x7fff, 0xc000_0000_0000_0002));
        let r = arith(WideFloat::X87, Arith::Add, &snan(2), &snan(1));

        assert_eq!(fields(r), (0x7fff, 0xc000_0000_0000_0002));
        let neg = x87(0xffff, (1 << 63) | 1);
        let r = arith(WideFloat::X87, Arith::Div, &neg, &snan(1));

        assert_eq!(fields(r), (0x7fff, 0xc000_0000_0000_0001));
    }

    #[test]
    fn f64_round_trips_exactly() {
        let samples = [
            0.0,
            -0.0,
            1.5,
            -3.25e-300,
            f64::MAX,
            f64::MIN_POSITIVE,
            5e-324,
            f64::INFINITY,
            123_456.789,
        ];

        for fmt in ALL {
            for x in samples {
                let back = to_f64(fmt, &from_f64(fmt, x));

                assert_eq!(back.to_bits(), x.to_bits(), "{fmt:?} {x}");
            }

            assert!(to_f64(fmt, &from_f64(fmt, f64::NAN)).is_nan());
        }
    }

    /// A small deterministic generator (xorshift) of interesting doubles.
    fn doubles(n: usize) -> Vec<f64> {
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut out = Vec::new();

        for _ in 0..n {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let exp = (s >> 52) % 200;
            let x = f64::from_bits((s & ((1 << 52) - 1)) | ((1023 + exp - 100) << 52));

            out.push(if s & 1 == 1 {
                -x
            } else {
                x
            });
        }

        out
    }

    /// binary128 has more than 2 * 53 + 2 bits, so rounding its correctly rounded result to f64
    /// gives the correctly rounded f64 result: every operation must agree with the host's.
    #[test]
    fn binary128_agrees_with_f64_after_rounding() {
        let q = WideFloat::Binary128;
        let xs = doubles(400);

        for w in xs.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (qa, qb) = (from_f64(q, a), from_f64(q, b));

            for (op, want) in [
                (Arith::Add, a + b),
                (Arith::Sub, a - b),
                (Arith::Mul, a * b),
                (Arith::Div, a / b),
            ] {
                let got = to_f64(q, &arith(q, op, &qa, &qb));

                assert_eq!(got.to_bits(), want.to_bits(), "{a} {op:?} {b}");
            }

            assert_eq!(compare(q, &qa, &qb), a.partial_cmp(&b));
        }
    }

    /// A product of two doubles is exact in binary128, so rounding it to x87 once is the
    /// correctly rounded x87 product; sums of nearby doubles are exact too.
    #[test]
    fn x87_matches_binary128_where_that_is_exact() {
        let (x, q) = (WideFloat::X87, WideFloat::Binary128);
        let reround = |b: Bytes| match decode(q, &b) {
            Num::Fin(s, m, e) => encode(x, round(s, m, e, false, P80)),
            other => encode(x, other),
        };
        let xs = doubles(300);

        for w in xs.windows(2) {
            let (a, b) = (w[0], w[1]);
            let exact = arith(q, Arith::Mul, &from_f64(q, a), &from_f64(q, b));
            let got = arith(x, Arith::Mul, &from_f64(x, a), &from_f64(x, b));

            assert_eq!(bits(got), bits(reround(exact)), "{a} * {b}");
            let b2 = a * 1.75;
            let exact = arith(q, Arith::Add, &from_f64(q, a), &from_f64(q, b2));
            let got = arith(x, Arith::Add, &from_f64(x, a), &from_f64(x, b2));

            assert_eq!(bits(got), bits(reround(exact)), "{a} + {b2}");
        }
    }

    #[test]
    fn extra_precision_is_kept() {
        for fmt in ALL {
            // 1 + 2^-60 is exact in both formats, not in f64.
            let one = from_f64(fmt, 1.0);
            let tiny = from_f64(fmt, pow2(-60));
            let sum = arith(fmt, Arith::Add, &one, &tiny);

            assert_eq!(compare(fmt, &sum, &one), Some(Ordering::Greater));
            let back = arith(fmt, Arith::Sub, &sum, &one);

            assert_eq!(to_f64(fmt, &back), pow2(-60));
            assert_eq!(to_f64(fmt, &sum), 1.0);
        }
    }

    #[test]
    fn integers_and_specials() {
        for fmt in ALL {
            let big = from_u64(fmt, u64::MAX);

            assert_eq!(to_u64(fmt, &big), u64::MAX);
            assert_eq!(to_i64(fmt, &from_i64(fmt, i64::MIN)), i64::MIN);
            assert_eq!(to_i64(fmt, &from_f64(fmt, -7.9)), -7);
            // Past the range a conversion saturates, whatever the format, and NaN is 0.
            assert_eq!(to_i64(fmt, &from_f64(fmt, 1e30)), i64::MAX);
            assert_eq!(to_i64(fmt, &from_f64(fmt, -1e30)), i64::MIN);
            assert_eq!(to_i64(fmt, &from_f64(fmt, 9.3e18)), i64::MAX);
            assert_eq!(to_u64(fmt, &from_f64(fmt, -1.0)), 0);
            let zero = from_f64(fmt, 0.0);
            let inf = arith(fmt, Arith::Div, &from_f64(fmt, 1.0), &zero);

            assert_eq!(to_f64(fmt, &inf), f64::INFINITY);
            let nan = arith(fmt, Arith::Mul, &inf, &zero);

            assert_eq!(compare(fmt, &nan, &nan), None);
            assert_eq!(to_f64(fmt, &neg(fmt, &inf)), f64::NEG_INFINITY);
            let minus_zero = neg(fmt, &zero);

            assert_eq!(compare(fmt, &minus_zero, &zero), Some(Ordering::Equal));
            assert_eq!(to_f32(fmt, &from_f64(fmt, 0.1)), 0.1f32);
            // Smallest subnormals survive a round trip through arithmetic.
            let tiny = from_f64(fmt, 5e-324);
            let two = from_f64(fmt, 2.0);
            let t2 = arith(fmt, Arith::Mul, &tiny, &two);

            assert_eq!(to_f64(fmt, &t2), 1e-323);
        }
    }

    #[test]
    fn decimal_text_rounds_once_to_binary128() {
        let q = WideFloat::Binary128;
        let tenth = parse_decimal(q, "0.1").unwrap();

        // binary128's nearest value to 0.1, as C's `0.1L` on a binary128 target.
        assert_eq!(bits(tenth), 0x3ffb_9999_9999_9999_9999_9999_9999_999a);
        assert_eq!(
            bits(parse_decimal(q, "1.5").unwrap()),
            bits(from_f64(q, 1.5))
        );
        assert_eq!(
            bits(parse_decimal(q, "1_000e-3").unwrap()),
            bits(from_f64(q, 1.0))
        );
        assert_eq!(
            bits(parse_decimal(q, "2.5E2").unwrap()),
            bits(from_f64(q, 250.0))
        );
        assert_eq!(
            decode(q, &parse_decimal(q, "1e5000").unwrap()),
            Num::Inf(false)
        );
        assert_eq!(
            decode(q, &parse_decimal(q, "1e-5000").unwrap()),
            Num::Zero(false)
        );
        // The smallest subnormal, 2^-16494, written with enough digits.
        let smallest =
            parse_decimal(q, "6.4751751194380251109244389582276465524996e-4966").unwrap();

        assert_eq!(bits(smallest), 1);
        assert!(parse_decimal(q, "1.2.3").is_none());
        assert!(parse_decimal(q, "").is_none());
    }

    #[test]
    fn integers_of_128_bits() {
        let q = WideFloat::Binary128;

        assert_eq!(to_i128(q, &from_i128(q, i128::MIN)), i128::MIN);
        assert_eq!(to_u128(q, &from_u128(q, 1 << 112)), 1 << 112);
        // u128::MAX rounds up to 2^128, which saturates on the way back.
        assert_eq!(to_u128(q, &from_u128(q, u128::MAX)), u128::MAX);
        assert_eq!(to_i128(q, &from_f64(q, 1e300)), i128::MAX);
        assert_eq!(to_i128(q, &from_f64(q, -1e300)), i128::MIN);
        assert_eq!(to_u128(q, &from_f64(q, -5.0)), 0);
        assert_eq!(to_i128(q, &from_f64(q, -7.9)), -7);
        assert_eq!(to_i128(q, &from_f64(q, f64::NAN)), 0);
    }

    #[test]
    fn subnormal_and_overflow_limits() {
        for fmt in ALL {
            let p = prec(fmt);
            // The smallest subnormal halves to zero (a tie, rounds to even).
            let smallest = encode(fmt, Num::Fin(false, 1, p.min_lsb()));
            let half = arith(fmt, Arith::Div, &smallest, &from_f64(fmt, 2.0));

            assert_eq!(decode(fmt, &half), Num::Zero(false));
            let max = encode(
                fmt,
                Num::Fin(false, (1u128 << p.bits) - 1, p.emax - p.bits as i32 + 1),
            );
            let twice = arith(fmt, Arith::Add, &max, &max);

            assert_eq!(decode(fmt, &twice), Num::Inf(false));
        }
    }
}
