//! The vector instructions.
use super::super::{Operand, Sem, VOp, Widen};
use super::float::{self, Arithmetic};
use super::{Bytes, Run, lane, low, set_lane, signed};
use crate::Fault;

/// A vector instruction that shares its name with a general one.
pub(super) fn shared(run: &mut Run) -> Result<(), Fault> {
    let op = match run.insn.instruction.sem {
        Sem::AddSub(false, false) => VOp::Add,
        Sem::AddSub(true, false) => VOp::Sub,
        Sem::Logic(0, false, _) => VOp::And,
        Sem::Logic(0, true, _) => VOp::Bic,
        Sem::Logic(1, false, _) => VOp::Orr,
        Sem::Logic(1, true, _) => VOp::Orn,
        Sem::Logic(2, false, _) => VOp::Eor,
        Sem::Clz => VOp::Clz,
        Sem::Cls => VOp::Cls,
        Sem::Rbit => VOp::Rbit,
        Sem::Rev(2) => VOp::Rev16,
        Sem::Rev(4) => VOp::Rev32,
        _ => return Err(Fault::Unsupported("this instruction on a vector")),
    };

    self::run(run, op)
}

/// The elements of the arrangement: their size and how many.
fn shape(run: &Run) -> (usize, usize) {
    let size = run.insn.size.element();
    (size, run.insn.size.bytes() / size)
}

/// Writes `d` with one element computed from each position.
fn build(run: &mut Run, f: impl Fn(usize) -> u64) {
    let (size, count) = shape(run);
    let mut out = [0; 16];

    for i in 0..count {
        set_lane(&mut out, size, i, f(i) & low(size));
    }

    run.set_vector(0, &out, run.insn.size.bytes());
}

/// A shift by a signed amount, negative to the right.
fn shifted(value: u64, size: usize, by: i64, is_signed: bool, rounding: bool) -> u64 {
    let v = if is_signed {
        i128::from(signed(value, size))
    } else {
        i128::from(value)
    };
    let out = if by >= 0 {
        if by >= 64 {
            0
        } else {
            v << by
        }
    } else {
        let right = u32::try_from(-by).unwrap_or(127).min(100);
        let round = if rounding {
            1i128 << (right - 1)
        } else {
            0
        };

        (v + round) >> right
    };

    u64::try_from(out & i128::from(low(size))).unwrap_or(0)
}

fn saturate(value: i128, size: usize, is_signed: bool) -> u64 {
    let bits = u32::try_from(size * 8).unwrap_or(64);
    let (lowest, highest) = if is_signed {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    } else {
        (0, (1i128 << bits) - 1)
    };

    u64::try_from(value.clamp(lowest, highest) & i128::from(low(size))).unwrap_or(0)
}

/// An integer operation on one element of each source.
fn integers(op: VOp, size: usize, a: u64, b: u64) -> u64 {
    use VOp as V;

    let (x, y) = (i128::from(signed(a, size)), i128::from(signed(b, size)));
    let (u, v) = (i128::from(a), i128::from(b));
    let bits = |holds: bool| {
        if holds {
            u64::MAX
        } else {
            0
        }
    };
    let cut = |r: i128| u64::try_from(r & i128::from(u64::MAX)).unwrap_or(0);
    // The shift operand is its element's low byte, signed.
    let amount = signed(b & 0xff, 1);

    match op {
        V::Add | V::AddP => a.wrapping_add(b),
        V::Sub => a.wrapping_sub(b),
        V::Mul => a.wrapping_mul(b),
        V::CmEq => bits(a == b),
        V::CmGt => bits(x > y),
        V::CmGe => bits(x >= y),
        V::CmLe => bits(x <= y),
        V::CmLt => bits(x < y),
        V::CmHi => bits(a > b),
        V::CmHs => bits(a >= b),
        V::CmTst => bits(a & b != 0),
        V::SMax | V::SMaxP => cut(x.max(y)),
        V::SMin | V::SMinP => cut(x.min(y)),
        V::UMax | V::UMaxP => a.max(b),
        V::UMin | V::UMinP => a.min(b),
        V::SqAdd => saturate(x + y, size, true),
        V::UqAdd => saturate(u + v, size, false),
        V::SqSub => saturate(x - y, size, true),
        V::UqSub => saturate(u - v, size, false),
        V::SShl => shifted(a, size, amount, true, false),
        V::UShl => shifted(a, size, amount, false, false),
        V::SRShl => shifted(a, size, amount, true, true),
        V::URShl => shifted(a, size, amount, false, true),
        V::SAbd => cut((x - y).abs()),
        V::UAbd => cut((u - v).abs()),
        V::SHAdd => cut((x + y) >> 1),
        V::UHAdd => cut((u + v) >> 1),
        V::SRHAdd => cut((x + y + 1) >> 1),
        V::URHAdd => cut((u + v + 1) >> 1),
        V::And => a & b,
        V::Bic => a & !b,
        V::Orr => a | b,
        V::Orn => a | !b,
        V::Eor => a ^ b,
        _ => 0,
    }
}

/// A floating-point operation on one element of each source.
fn floats(op: VOp, size: usize, a: u64, b: u64) -> u64 {
    use VOp as V;

    let (x, y) = (float::value(size, a), float::value(size, b));
    let bits = |holds: bool| {
        if holds {
            low(size)
        } else {
            0
        }
    };

    match op {
        V::FAdd | V::FAddP => float::arithmetic(size, Arithmetic::Add, a, b),
        V::FSub => float::arithmetic(size, Arithmetic::Sub, a, b),
        V::FMul => float::arithmetic(size, Arithmetic::Mul, a, b),
        V::FDiv => float::arithmetic(size, Arithmetic::Div, a, b),
        V::FMax | V::FMaxP => float::extreme(size, false, false, a, b),
        V::FMin | V::FMinP => float::extreme(size, true, false, a, b),
        V::FMaxNm | V::FMaxNmP => float::extreme(size, false, true, a, b),
        V::FMinNm | V::FMinNmP => float::extreme(size, true, true, a, b),
        #[expect(clippy::float_cmp, reason = "the processor compares exactly")]
        V::FCmEq => bits(x == y),
        V::FCmGe => bits(x >= y),
        V::FCmGt => bits(x > y),
        V::FAbd => float::arithmetic(size, Arithmetic::Sub, a, b) & !float::sign_bit(size),
        _ => 0,
    }
}

fn is_float(op: VOp) -> bool {
    use VOp as V;

    matches!(
        op,
        V::FAdd
            | V::FSub
            | V::FMul
            | V::FDiv
            | V::FMax
            | V::FMin
            | V::FMaxNm
            | V::FMinNm
            | V::FCmEq
            | V::FCmGe
            | V::FCmGt
            | V::FAbd
            | V::FAddP
            | V::FMaxP
            | V::FMinP
            | V::FMaxNmP
            | V::FMinNmP
    )
}

fn is_pairwise(op: VOp) -> bool {
    use VOp as V;

    matches!(
        op,
        V::AddP
            | V::SMaxP
            | V::SMinP
            | V::UMaxP
            | V::UMinP
            | V::FAddP
            | V::FMaxP
            | V::FMinP
            | V::FMaxNmP
            | V::FMinNmP
    )
}

/// `d, n, m`, lane by lane or pair by pair.
fn three(run: &mut Run, op: VOp) {
    let (size, count) = shape(run);
    let (d, n) = (run.vector(0), run.vector(1));
    // The compares with zero have no `m`.
    let m = if run.insn.operands.len() == 2 {
        [0; 16]
    } else {
        run.vector(2)
    };
    let apply = |a, b| {
        if is_float(op) {
            floats(op, size, a, b)
        } else {
            integers(op, size, a, b)
        }
    };

    if is_pairwise(op) {
        return build(run, |i| {
            // The pairs of `n`, then those of `m`.
            let (source, at) = if i < count / 2 {
                (&n, i)
            } else {
                (&m, i - count / 2)
            };
            apply(lane(source, size, at * 2), lane(source, size, at * 2 + 1))
        });
    }

    build(run, |i| {
        let [t, a, b] = [&d, &n, &m].map(|v| lane(v, size, i));

        match op {
            VOp::Mla => t.wrapping_add(a.wrapping_mul(b)),
            VOp::Mls => t.wrapping_sub(a.wrapping_mul(b)),
            VOp::Bsl => (t & a) | (!t & b),
            VOp::Bit => (b & a) | (!b & t),
            VOp::Bif => (!b & a) | (b & t),
            VOp::FMla => float::fused(size, t, a, b),
            VOp::FMls => float::fused(size, t, a ^ float::sign_bit(size), b),
            _ => apply(a, b),
        }
    });
}

/// `d, n`.
fn two(run: &mut Run, op: VOp) {
    use VOp as V;

    let (size, _) = shape(run);
    let n = run.vector(1);
    let each = |i| lane(&n, size, i);
    let grouped = |run: &mut Run, group: usize| {
        let per = group / size;

        build(run, |i| lane(&n, size, i / per * per + (per - 1 - i % per)));
    };
    let bits = size * 8;

    match op {
        V::Rev16 => grouped(run, 2),
        V::Rev32 => grouped(run, 4),
        V::Rev64 => grouped(run, 8),
        V::Cls => build(run, |i| {
            let x = signed(each(i), size);
            let differs = (x ^ (x >> 63)).cast_unsigned();

            u64::from(differs.leading_zeros()) - u64::try_from(64 - bits).unwrap_or(0) - 1
        }),
        V::Clz => build(run, |i| {
            u64::from(each(i).leading_zeros()) - u64::try_from(64 - bits).unwrap_or(0)
        }),
        V::Cnt => build(run, |i| u64::from(each(i).count_ones())),
        V::Abs => build(run, |i| {
            signed(each(i), size).wrapping_abs().cast_unsigned()
        }),
        V::Neg => build(run, |i| each(i).wrapping_neg()),
        V::SqAbs => build(run, |i| {
            saturate(i128::from(signed(each(i), size)).abs(), size, true)
        }),
        V::SqNeg => build(run, |i| {
            saturate(-i128::from(signed(each(i), size)), size, true)
        }),
        V::Not => build(run, |i| !each(i)),
        V::Rbit => build(run, |i| each(i).reverse_bits() >> (64 - bits)),
        V::FAbs => build(run, |i| each(i) & !float::sign_bit(size)),
        V::FNeg => build(run, |i| each(i) ^ float::sign_bit(size)),
        V::FSqrt => build(run, |i| float::square_root(size, each(i))),
        V::FRintN => build(run, |i| float::integral(size, each(i), b'n')),
        V::FRintM => build(run, |i| float::integral(size, each(i), b'm')),
        V::FRintP => build(run, |i| float::integral(size, each(i), b'p')),
        V::FRintZ => build(run, |i| float::integral(size, each(i), b'z')),
        V::FRintA => build(run, |i| float::integral(size, each(i), b'a')),
        V::ScvtF => build(run, |i| float::from_integer(size, each(i), false)),
        V::UcvtF => build(run, |i| float::from_integer(size, each(i), true)),
        V::FcvtZs => build(run, |i| float::to_integer(size, each(i), false)),
        V::FcvtZu => build(run, |i| float::to_integer(size, each(i), true)),
        _ => {}
    }
}

/// `xtn` and the saturating narrows: the arrangement is the destination's.
fn narrow(run: &mut Run, op: VOp, high: bool) {
    let size = run.insn.size.element();
    let count = 8 / size;
    let n = run.vector(1);
    let mut out = if high {
        run.vector(0)
    } else {
        [0; 16]
    };

    for i in 0..count {
        let wide = lane(&n, size * 2, i);
        let as_signed = i128::from(signed(wide, size * 2));
        let value = match op {
            VOp::Xtn(_) => wide,
            VOp::SqXtn(_) => saturate(as_signed, size, true),
            VOp::UqXtn(_) => saturate(i128::from(wide), size, false),
            _ => saturate(as_signed, size, false),
        };

        set_lane(
            &mut out,
            size,
            i + if high {
                count
            } else {
                0
            },
            value & low(size),
        );
    }

    run.set_vector(0, &out, 16);
}

fn shift_right(run: &mut Run, op: VOp) {
    let (size, _) = shape(run);
    let by = u32::try_from(run.imm(2)).unwrap_or(0).max(1);
    let (d, n) = (run.vector(0), run.vector(1));
    let logical = |v: u64| v.checked_shr(by).unwrap_or(0);

    build(run, |i| {
        let (t, v) = (lane(&d, size, i), lane(&n, size, i));
        let arithmetic = (signed(v, size) >> by.min(63)).cast_unsigned();

        match op {
            VOp::SShr => arithmetic,
            VOp::SSra => t.wrapping_add(arithmetic),
            VOp::UShr => logical(v),
            VOp::USra => t.wrapping_add(logical(v)),
            // `sri` keeps the bits the shifted value does not reach.
            _ => (t & !logical(low(size))) | logical(v),
        }
    });
}

fn shift_left(run: &mut Run, op: VOp) {
    let (size, _) = shape(run);
    let by = u32::try_from(run.imm(2)).unwrap_or(0);
    let (d, n) = (run.vector(0), run.vector(1));

    build(run, |i| {
        let v = lane(&n, size, i) << by;

        match op {
            VOp::Sli => (lane(&d, size, i) & !(low(size) << by)) | v,
            _ => v,
        }
    });
}

/// `shll`: the arrangement is the source's; the result is twice as wide.
fn shift_long(run: &mut Run, is_signed: bool, high: bool) {
    let size = run.insn.size.element();
    let count = 8 / size;
    let by = u32::try_from(run.imm(2)).unwrap_or(0);
    let n = run.vector(1);
    let mut out = [0; 16];

    for i in 0..count {
        let v = lane(
            &n,
            size,
            i + if high {
                count
            } else {
                0
            },
        );
        let v = if is_signed {
            signed(v, size).cast_unsigned()
        } else {
            v
        };

        set_lane(&mut out, size * 2, i, (v << by) & low(size * 2));
    }

    run.set_vector(0, &out, 16);
}

fn shift_narrow(run: &mut Run, high: bool) {
    let size = run.insn.size.element();
    let count = 8 / size;
    let by = u32::try_from(run.imm(2)).unwrap_or(0);
    let n = run.vector(1);
    let mut out = if high {
        run.vector(0)
    } else {
        [0; 16]
    };

    for i in 0..count {
        let v = lane(&n, size * 2, i).checked_shr(by).unwrap_or(0);

        set_lane(
            &mut out,
            size,
            i + if high {
                count
            } else {
                0
            },
            v & low(size),
        );
    }

    run.set_vector(0, &out, 16);
}

fn permute(run: &mut Run, op: VOp) {
    let (size, count) = shape(run);
    let (n, m) = (run.vector(1), run.vector(2));
    // Element `i` of `n` followed by `m`.
    let both = |i: usize| {
        if i < count {
            lane(&n, size, i)
        } else {
            lane(&m, size, i - count)
        }
    };

    build(run, |i| match op {
        VOp::Uzp(odd) => both(i * 2 + usize::from(odd)),
        VOp::Trn(odd) => both(
            i / 2 * 2
                + usize::from(odd)
                + if i % 2 == 0 {
                    0
                } else {
                    count
                },
        ),
        VOp::Zip(upper) => {
            let from = i / 2
                + if upper {
                    count / 2
                } else {
                    0
                };

            both(
                from + if i % 2 == 0 {
                    0
                } else {
                    count
                },
            )
        }
        _ => 0,
    });
}

/// `tbl` and `tbx`: bytes looked up in one to four registers taken as one table.
fn table(run: &mut Run, keep: bool) {
    let registers = run.insn.operands.len() - 2;
    let mut bytes = Vec::with_capacity(registers * 16);

    for i in 0..registers {
        bytes.extend_from_slice(&run.vector(1 + i));
    }

    let indices = run.vector(registers + 1);
    let d = run.vector(0);

    build(run, |i| {
        let at = usize::from(indices[i]);
        let missed = if keep {
            d[i]
        } else {
            0
        };

        u64::from(bytes.get(at).copied().unwrap_or(missed))
    });
}

/// Moves of elements between vectors and general registers.
fn elements(run: &mut Run, op: VOp) {
    let size = run.insn.size.element();

    match (op, run.operand(1)) {
        (VOp::Dup, Operand::Gpr(r)) => {
            let value = run.register(r);

            build(run, |_| value);
        }
        (VOp::Dup, _) => {
            let n = run.vector(1);
            let at = usize::try_from(run.imm(2)).unwrap_or(0) % (16 / size);
            let value = lane(&n, size, at);

            build(run, |_| value);
        }
        // `ins d, i, gpr` or `ins d, i, n, j`; the other elements stay.
        (VOp::Ins, _) => {
            let into = usize::try_from(run.imm(1)).unwrap_or(0) % (16 / size);
            let value = if let Operand::Gpr(r) = run.operand(2) {
                run.register(r)
            } else {
                let from = usize::try_from(run.imm(3)).unwrap_or(0) % (16 / size);
                lane(&run.vector(2), size, from)
            };
            let mut out = run.vector(0);

            set_lane(&mut out, size, into, value & low(size));
            run.set_vector(0, &out, 16);
        }
        _ => {
            let at = usize::try_from(run.imm(2)).unwrap_or(0) % (16 / size);
            let value = lane(&run.vector(1), size, at);
            let (value, into) = if op == VOp::SMov {
                (
                    signed(value, size).cast_unsigned(),
                    if size == 4 {
                        8
                    } else {
                        4
                    },
                )
            } else {
                (value, 8)
            };

            if let Operand::Gpr(r) = run.operand(0) {
                run.set_register(r, into, value);
            }
        }
    }
}

/// Across the elements of a vector to one value.
fn across(run: &mut Run, op: VOp) {
    let (size, count) = shape(run);
    let n = run.vector(1);
    let values = (0..count).map(|i| lane(&n, size, i));
    let signed_values = values.clone().map(|v| i128::from(signed(v, size)));
    let cut = |v: i128| u64::try_from(v & i128::from(u64::MAX)).unwrap_or(0);
    let (result, width) = match op {
        VOp::AddV => (values.fold(0, u64::wrapping_add), size),
        VOp::SAddLv => (cut(signed_values.sum()), size * 2),
        VOp::UAddLv => (values.sum(), size * 2),
        VOp::SMaxV => (cut(signed_values.max().unwrap_or(0)), size),
        VOp::SMinV => (cut(signed_values.min().unwrap_or(0)), size),
        VOp::UMaxV => (values.max().unwrap_or(0), size),
        _ => (values.min().unwrap_or(0), size),
    };
    let mut out = [0; 16];

    set_lane(&mut out, width, 0, result & low(width));
    run.set_vector(0, &out, width);
}

pub(super) fn run(run: &mut Run, op: VOp) -> Result<(), Fault> {
    use VOp as V;

    match op {
        V::Rev16
        | V::Rev32
        | V::Rev64
        | V::Cls
        | V::Clz
        | V::Cnt
        | V::Abs
        | V::Neg
        | V::SqAbs
        | V::SqNeg
        | V::Not
        | V::Rbit
        | V::FAbs
        | V::FNeg
        | V::FSqrt
        | V::FRintN
        | V::FRintM
        | V::FRintP
        | V::FRintZ
        | V::FRintA
        | V::ScvtF
        | V::UcvtF
        | V::FcvtZs
        | V::FcvtZu => two(run, op),
        V::Xtn(high) | V::SqXtn(high) | V::UqXtn(high) | V::SqXtun(high) => narrow(run, op, high),
        V::SShr | V::UShr | V::SSra | V::USra | V::Sri => shift_right(run, op),
        V::Shl | V::Sli => shift_left(run, op),
        V::Shll(is_signed, high) => shift_long(run, is_signed, high),
        V::Shrn(high) => shift_narrow(run, high),
        V::Uzp(_) | V::Trn(_) | V::Zip(_) => permute(run, op),
        V::Ext => {
            let (n, m) = (run.vector(1), run.vector(2));
            let bytes = run.insn.size.bytes();
            let by = usize::try_from(run.imm(3)).unwrap_or(0) % bytes;

            build(run, |i| {
                let at = i + by;

                u64::from(if at < bytes {
                    n[at]
                } else {
                    m[at - bytes]
                })
            });
        }
        V::Tbl => table(run, false),
        V::Tbx => table(run, true),
        V::Dup | V::Ins | V::SMov | V::UMov => elements(run, op),
        V::MovI | V::MvnI => {
            let by = match run.insn.operands.get(2) {
                Some(&Operand::Shift(_, by)) => by,
                _ => 0,
            };
            let value = (run.imm(1) & 0xff) << by;
            let value = if op == V::MvnI {
                !value
            } else {
                value
            };

            build(run, |_| value);
        }
        V::AddV | V::SAddLv | V::UAddLv | V::SMaxV | V::SMinV | V::UMaxV | V::UMinV => {
            across(run, op);
        }
        _ => three(run, op),
    }

    Ok(())
}

/// The widening operations: the arrangement is the narrow sources'.
pub(super) fn widen(run: &mut Run, op: Widen, is_signed: bool, high: bool) {
    let size = run.insn.size.element();
    let count = 8 / size;
    let (d, n, m): (Bytes, Bytes, Bytes) = (run.vector(0), run.vector(1), run.vector(2));
    let base = if high {
        count
    } else {
        0
    };
    let extend = |v: u64| {
        if is_signed {
            signed(v, size).cast_unsigned()
        } else {
            v
        }
    };
    let mut out = [0; 16];

    if op == Widen::Poly {
        // Each element's carry-less product, twice as wide.
        for i in 0..count {
            let (a, b) = (lane(&n, size, base + i), lane(&m, size, base + i));
            let product = (0..size * 8).fold(0u128, |sum, bit| {
                if a >> bit & 1 != 0 {
                    sum ^ u128::from(b) << bit
                } else {
                    sum
                }
            });

            out[i * size * 2..(i + 1) * size * 2]
                .copy_from_slice(&product.to_le_bytes()[..size * 2]);
        }

        return run.set_vector(0, &out, 16);
    }

    for i in 0..count {
        let b = extend(lane(&m, size, base + i));
        let a = if op == Widen::AddWide {
            lane(&n, size * 2, i)
        } else {
            extend(lane(&n, size, base + i))
        };
        let t = lane(&d, size * 2, i);
        let value = match op {
            Widen::Add | Widen::AddWide => a.wrapping_add(b),
            Widen::Sub => a.wrapping_sub(b),
            Widen::Mul => a.wrapping_mul(b),
            Widen::MulAdd => t.wrapping_add(a.wrapping_mul(b)),
            _ => t.wrapping_sub(a.wrapping_mul(b)),
        };

        set_lane(&mut out, size * 2, i, value & low(size * 2));
    }

    run.set_vector(0, &out, 16);
}
