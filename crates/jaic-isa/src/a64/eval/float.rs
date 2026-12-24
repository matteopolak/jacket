//! Floating point as arm64 computes it with `FPCR` at zero, on bit patterns: which `NaN` comes
//! out and the default `NaN` are Arm's.

/// A lane's bytes: 4 or 8.
pub(super) type Width = usize;

fn low32(bits: u64) -> u32 {
    u32::try_from(bits & 0xffff_ffff).unwrap_or(0)
}

/// The value of a lane, exactly.
pub(super) fn value(size: Width, bits: u64) -> f64 {
    if size == 4 {
        f64::from(f32::from_bits(low32(bits)))
    } else {
        f64::from_bits(bits)
    }
}

pub(super) fn is_nan(size: Width, bits: u64) -> bool {
    value(size, bits).is_nan()
}

fn quiet_bit(size: Width) -> u64 {
    if size == 4 {
        1 << 22
    } else {
        1 << 51
    }
}

fn is_signalling(size: Width, bits: u64) -> bool {
    is_nan(size, bits) && bits & quiet_bit(size) == 0
}

fn default_nan(size: Width) -> u64 {
    if size == 4 {
        0x7fc0_0000
    } else {
        0x7ff8_0000_0000_0000
    }
}

pub(super) fn sign_bit(size: Width) -> u64 {
    1 << (size * 8 - 1)
}

/// The `NaN` the operands pass on: the first signalling one, quieted, else the first.
pub(super) fn nan_of(size: Width, operands: &[u64]) -> Option<u64> {
    operands
        .iter()
        .find(|&&o| is_signalling(size, o))
        .or_else(|| operands.iter().find(|&&o| is_nan(size, o)))
        .map(|&o| o | quiet_bit(size))
}

fn rounded(size: Width, single: impl Fn() -> f32, double: impl Fn() -> f64) -> u64 {
    if size == 4 {
        let r = single();

        if r.is_nan() {
            default_nan(size)
        } else {
            u64::from(r.to_bits())
        }
    } else {
        let r = double();

        if r.is_nan() {
            default_nan(size)
        } else {
            r.to_bits()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Arithmetic {
    Add,
    Sub,
    Mul,
    Div,
}

pub(super) fn arithmetic(size: Width, op: Arithmetic, a: u64, b: u64) -> u64 {
    if let Some(nan) = nan_of(size, &[a, b]) {
        return nan;
    }

    let (x, y) = (f32::from_bits(low32(a)), f32::from_bits(low32(b)));
    let (p, q) = (f64::from_bits(a), f64::from_bits(b));

    rounded(
        size,
        || match op {
            Arithmetic::Add => x + y,
            Arithmetic::Sub => x - y,
            Arithmetic::Mul => x * y,
            Arithmetic::Div => x / y,
        },
        || match op {
            Arithmetic::Add => p + q,
            Arithmetic::Sub => p - q,
            Arithmetic::Mul => p * q,
            Arithmetic::Div => p / q,
        },
    )
}

/// `fmax` and `fmin`; `number` is their `nm` forms, where a quiet `NaN` loses to a number.
pub(super) fn extreme(size: Width, smallest: bool, number: bool, a: u64, b: u64) -> u64 {
    let (mut a, mut b) = (a, b);

    if number {
        let quiet = |v| is_nan(size, v) && !is_signalling(size, v);
        // The other operand's absence: the infinity that always loses.
        let losing = if size == 4 {
            u64::from(
                if smallest {
                    f32::INFINITY
                } else {
                    f32::NEG_INFINITY
                }
                .to_bits(),
            )
        } else {
            (if smallest {
                f64::INFINITY
            } else {
                f64::NEG_INFINITY
            })
            .to_bits()
        };

        if quiet(a) && !quiet(b) {
            a = losing;
        } else if quiet(b) && !quiet(a) {
            b = losing;
        }
    }

    if let Some(nan) = nan_of(size, &[a, b]) {
        return nan;
    }

    let (x, y) = (value(size, a), value(size, b));

    if x == 0.0 && y == 0.0 {
        // `-0` is the smaller zero.
        return if smallest {
            a | b
        } else {
            a & b
        };
    }

    if (x < y) == smallest {
        a
    } else {
        b
    }
}

/// `addend + a * b`, rounded once.
pub(super) fn fused(size: Width, addend: u64, a: u64, b: u64) -> u64 {
    let invalid = {
        let (x, y) = (value(size, a), value(size, b));
        x.is_infinite() && y == 0.0 || x == 0.0 && y.is_infinite()
    };

    // A quiet addend does not hide an invalid product.
    if invalid && is_nan(size, addend) && !is_signalling(size, addend) {
        return default_nan(size);
    }

    if let Some(nan) = nan_of(size, &[addend, a, b]) {
        return nan;
    }

    rounded(
        size,
        || {
            f32::from_bits(low32(a))
                .mul_add(f32::from_bits(low32(b)), f32::from_bits(low32(addend)))
        },
        || f64::from_bits(a).mul_add(f64::from_bits(b), f64::from_bits(addend)),
    )
}

pub(super) fn square_root(size: Width, a: u64) -> u64 {
    nan_of(size, &[a]).unwrap_or_else(|| {
        rounded(
            size,
            || f32::from_bits(low32(a)).sqrt(),
            || f64::from_bits(a).sqrt(),
        )
    })
}

/// `frint`: `mode` is `n`, `m`, `p`, `z` or `a`.
pub(super) fn integral(size: Width, a: u64, mode: u8) -> u64 {
    if let Some(nan) = nan_of(size, &[a]) {
        return nan;
    }

    let x = value(size, a);
    let r = match mode {
        b'n' => x.round_ties_even(),
        b'm' => x.floor(),
        b'p' => x.ceil(),
        b'z' => x.trunc(),
        _ => x.round(),
    }
    .copysign(x);

    if size == 4 {
        u64::from(narrow(r).to_bits())
    } else {
        r.to_bits()
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the value is already integral"
)]
fn narrow(x: f64) -> f32 {
    x as f32
}

/// `fcvtzs` and `fcvtzu`: toward zero, saturating, `NaN` to zero.
#[expect(
    clippy::cast_possible_truncation,
    reason = "`as` saturates, as the instruction does"
)]
#[expect(
    clippy::cast_sign_loss,
    reason = "`as` gives zero below zero, as the instruction does"
)]
pub(super) fn to_integer(size: Width, a: u64, unsigned: bool) -> u64 {
    let x = value(size, a);

    match (size, unsigned) {
        (4, false) => u64::from((x as i32).cast_unsigned()),
        (4, true) => u64::from(x as u32),
        (_, false) => (x as i64).cast_unsigned(),
        (_, true) => x as u64,
    }
}

/// `scvtf` and `ucvtf`.
#[expect(clippy::cast_precision_loss, reason = "the rounding is the point")]
pub(super) fn from_integer(size: Width, a: u64, unsigned: bool) -> u64 {
    if size == 4 {
        let out = if unsigned {
            low32(a) as f32
        } else {
            low32(a).cast_signed() as f32
        };
        u64::from(out.to_bits())
    } else {
        let out = if unsigned {
            a as f64
        } else {
            a.cast_signed() as f64
        };
        out.to_bits()
    }
}
