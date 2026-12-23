//! The general-purpose instructions and their flags.
use super::super::sem::{Alu, BitTest, Cond, Op, ShiftKind, Ty, XOp};
use super::{Fault, Flags, Run, low, signed};

/// Which flags an instruction reads, writes with a defined value, and leaves undefined.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FlagUse {
    pub read: u64,
    pub written: u64,
    pub undefined: u64,
}

const fn used(read: u64, written: u64, undefined: u64) -> FlagUse {
    FlagUse {
        read,
        written,
        undefined,
    }
}

use Flags as F;

fn condition_flags(c: Cond) -> u64 {
    match c {
        Cond::O | Cond::No => F::OF,
        Cond::B | Cond::Ae => F::CF,
        Cond::E | Cond::Ne => F::ZF,
        Cond::Be | Cond::A => F::CF | F::ZF,
        Cond::S | Cond::Ns => F::SF,
        Cond::P | Cond::Np => F::PF,
        Cond::L | Cond::Ge => F::SF | F::OF,
        Cond::Le | Cond::G => F::ZF | F::SF | F::OF,
    }
}

fn holds(c: Cond, f: Flags) -> bool {
    let less = f.get(F::SF) != f.get(F::OF);

    match c {
        Cond::O => f.get(F::OF),
        Cond::No => !f.get(F::OF),
        Cond::B => f.get(F::CF),
        Cond::Ae => !f.get(F::CF),
        Cond::E => f.get(F::ZF),
        Cond::Ne => !f.get(F::ZF),
        Cond::Be => f.get(F::CF) || f.get(F::ZF),
        Cond::A => !f.get(F::CF) && !f.get(F::ZF),
        Cond::S => f.get(F::SF),
        Cond::Ns => !f.get(F::SF),
        Cond::P => f.get(F::PF),
        Cond::Np => !f.get(F::PF),
        Cond::L => less,
        Cond::Ge => !less,
        Cond::Le => less || f.get(F::ZF),
        Cond::G => !less && !f.get(F::ZF),
    }
}

/// The flag behaviour of a general-purpose or mask-testing instruction. A shift or rotate by
/// zero writes none, and `of` is defined only for a count of one.
#[must_use]
pub fn flags(sem: super::Sem) -> FlagUse {
    use super::super::sem::{KOp, VOp};
    use super::Sem;

    match sem {
        Sem::Core(op) => match op {
            Op::Alu(Alu::Add | Alu::Sub | Alu::Cmp) | Op::Neg | Op::Xadd | Op::Cmpxchg => {
                used(0, F::STATUS, 0)
            }
            Op::Alu(Alu::Adc | Alu::Sbb) => used(F::CF, F::STATUS, 0),
            Op::Alu(Alu::And | Alu::Or | Alu::Xor | Alu::Test) => {
                used(0, F::STATUS & !F::AF, F::AF)
            }
            Op::Inc | Op::Dec => used(0, F::STATUS & !F::CF, 0),
            Op::Shift(ShiftKind::Shl | ShiftKind::Shr | ShiftKind::Sar) => {
                used(0, F::CF | F::OF | F::ZF | F::SF | F::PF, F::AF)
            }
            Op::Shift(ShiftKind::Rol | ShiftKind::Ror) => used(0, F::CF | F::OF, 0),
            Op::Bt(_) => used(0, F::CF, F::OF | F::SF | F::AF | F::PF),
            Op::Bsf | Op::Bsr => used(0, F::ZF, F::CF | F::OF | F::SF | F::AF | F::PF),
            Op::Popcnt => used(0, F::STATUS, 0),
            Op::Lzcnt | Op::Tzcnt => used(0, F::CF | F::ZF, F::OF | F::SF | F::AF | F::PF),
            Op::Blsr | Op::Blsi | Op::Blsmsk => {
                used(0, F::CF | F::ZF | F::SF | F::OF, F::AF | F::PF)
            }
            Op::Imul | Op::Mul => used(0, F::CF | F::OF, F::ZF | F::SF | F::AF | F::PF),
            Op::Setcc(c) | Op::Cmovcc(c) => used(condition_flags(c), 0, 0),
            Op::SetCarry(None) => used(F::CF, F::CF, 0),
            Op::SetCarry(Some(_)) => used(0, F::CF, 0),
            Op::Rdrand | Op::Rdseed => used(0, F::STATUS, 0),
            _ => FlagUse::default(),
        },
        Sem::Scalar(op) => match op {
            XOp::Div(_) => used(0, 0, F::STATUS),
            XOp::DoubleShift(_) => used(0, F::CF | F::OF | F::ZF | F::SF | F::PF, F::AF),
            XOp::RotateCarry(_) => used(F::CF, F::CF | F::OF, 0),
            XOp::AddCarry(true) => used(F::CF, F::CF, 0),
            XOp::AddCarry(false) => used(F::OF, F::OF, 0),
            XOp::Andn => used(0, F::CF | F::OF | F::ZF | F::SF, F::AF | F::PF),
            XOp::Bextr => used(0, F::CF | F::OF | F::ZF, F::SF | F::AF | F::PF),
            XOp::Bzhi => used(0, F::CF | F::OF | F::ZF | F::SF, F::AF | F::PF),
            XOp::Lahf => used(F::STATUS & !F::OF, 0, 0),
            XOp::Sahf => used(0, F::STATUS & !F::OF, 0),
            XOp::Str(op, _) => {
                if matches!(
                    op,
                    super::super::sem::StrOp::Cmps | super::super::sem::StrOp::Scas
                ) {
                    used(F::DF, F::STATUS, 0)
                } else {
                    used(F::DF, 0, 0)
                }
            }
            XOp::Direction(_) => used(0, F::DF, 0),
            XOp::CmpxchgPair(_) => used(0, F::ZF, 0),
            _ => FlagUse::default(),
        },
        Sem::Mask(KOp::OrTest | KOp::Test, _)
        | Sem::Vector(VOp::Comis(_) | VOp::Ptest | VOp::Pcmpstr(..)) => used(0, F::STATUS, 0),
        Sem::Mask(..) | Sem::Vector(_) => FlagUse::default(),
    }
}

/// `ZF`, `SF` and `PF` of a result of `bytes`.
fn result_flags(run: &mut Run, result: u64, bytes: usize) {
    let result = result & low(bytes);

    run.state.flags.set(F::ZF, result == 0);
    run.state
        .flags
        .set(F::SF, result >> (bytes * 8 - 1) & 1 != 0);
    run.state.flags.set(
        F::PF,
        result.to_le_bytes()[0].count_ones().is_multiple_of(2),
    );
}

/// `a + b + carry`, setting every status flag.
fn add(run: &mut Run, a: u64, b: u64, carry: bool, bytes: usize) -> u64 {
    let wide = u128::from(a) + u128::from(b) + u128::from(carry);
    let result = u64::try_from(wide & u128::from(low(bytes))).unwrap_or(0);
    let sign = 1 << (bytes * 8 - 1);

    run.state.flags.set(F::CF, wide > u128::from(low(bytes)));
    run.state
        .flags
        .set(F::OF, !(a ^ b) & (a ^ result) & sign != 0);
    run.state.flags.set(F::AF, (a ^ b ^ result) & 0x10 != 0);
    result_flags(run, result, bytes);
    result
}

/// `a - b - borrow`, setting every status flag.
pub(super) fn subtract(run: &mut Run, a: u64, b: u64, borrow: bool, bytes: usize) -> u64 {
    let result = a.wrapping_sub(b).wrapping_sub(u64::from(borrow)) & low(bytes);
    let sign = 1 << (bytes * 8 - 1);

    run.state
        .flags
        .set(F::CF, u128::from(b) + u128::from(borrow) > u128::from(a));
    run.state
        .flags
        .set(F::OF, (a ^ b) & (a ^ result) & sign != 0);
    run.state.flags.set(F::AF, (a ^ b ^ result) & 0x10 != 0);
    result_flags(run, result, bytes);
    result
}

fn logic(run: &mut Run, result: u64, bytes: usize) -> u64 {
    run.state.flags.0 &= !(F::CF | F::OF | F::AF);
    result_flags(run, result, bytes);
    result & low(bytes)
}

fn alu(run: &mut Run, op: Alu) -> Result<(), Fault> {
    let bytes = run.width(0);
    let a = run.value(0)?;
    // Immediates are sign-extended to the operand size.
    let b = if matches!(run.operand(1), super::Operand::Imm(_)) {
        signed(run.value(1)?, run.width(1)).cast_unsigned() & low(bytes)
    } else {
        run.value(1)?
    };
    let carry = run.state.flags.get(F::CF);
    let result = match op {
        Alu::Add => add(run, a, b, false, bytes),
        Alu::Adc => add(run, a, b, carry, bytes),
        Alu::Sub | Alu::Cmp => subtract(run, a, b, false, bytes),
        Alu::Sbb => subtract(run, a, b, carry, bytes),
        Alu::And | Alu::Test => logic(run, a & b, bytes),
        Alu::Or => logic(run, a | b, bytes),
        Alu::Xor => logic(run, a ^ b, bytes),
    };

    if matches!(op, Alu::Cmp | Alu::Test) {
        return Ok(());
    }

    run.set(0, result)
}

fn shift(run: &mut Run, kind: ShiftKind) -> Result<(), Fault> {
    let bytes = run.width(0);
    let bits = u32::try_from(bytes * 8).unwrap_or(64);
    let a = run.value(0)?;
    let count = u32::try_from(
        run.value(1)?
            & if bytes == 8 {
                63
            } else {
                31
            },
    )
    .unwrap_or(0);

    if count == 0 {
        // The destination is still written, which clears the upper half of a 32-bit one.
        return run.set(0, a);
    }

    let bit = |value: u64, at: u32| at < 64 && value >> at & 1 != 0;
    let top = bits - 1;
    let (result, carry, overflow) = match kind {
        ShiftKind::Shl => {
            let result = if count < bits {
                a << count
            } else {
                0
            } & low(bytes);
            let carry = count <= bits && bit(a, bits - count);

            (result, carry, bit(result, top) != carry)
        }
        ShiftKind::Shr => {
            let result = if count < bits {
                a >> count
            } else {
                0
            };
            (result, count <= bits && bit(a, count - 1), bit(a, top))
        }
        ShiftKind::Sar => {
            let wide = signed(a, bytes);
            let result = (wide >> count.min(63)).cast_unsigned() & low(bytes);
            let carry = (wide >> (count - 1).min(63)) & 1 != 0;

            (result, carry, false)
        }
        ShiftKind::Rol => {
            let n = count % bits;
            let result = if n == 0 {
                a
            } else {
                (a << n | a >> (bits - n)) & low(bytes)
            };
            let carry = bit(result, 0);

            (result, carry, bit(result, top) != carry)
        }
        ShiftKind::Ror => {
            let n = count % bits;
            let result = if n == 0 {
                a
            } else {
                (a >> n | a << (bits - n)) & low(bytes)
            };
            let carry = bit(result, top);

            (result, carry, carry != bit(result, top - 1))
        }
    };

    run.state.flags.set(F::CF, carry);
    run.state.flags.set(F::OF, overflow);

    if matches!(kind, ShiftKind::Shl | ShiftKind::Shr | ShiftKind::Sar) {
        result_flags(run, result, bytes);
    }

    run.set(0, result)
}

/// The operand-sized piece of memory a bit test with a register offset reaches.
pub(super) fn bit_address(run: &mut Run) -> Result<u64, Fault> {
    let bytes = i64::try_from(run.width(0)).unwrap_or(8);
    let offset = signed(run.value(1)?, run.width(1));

    Ok(run
        .address_of(0)
        .wrapping_add_signed(offset.div_euclid(bytes * 8) * bytes))
}

fn bit_test(run: &mut Run, test: BitTest) -> Result<(), Fault> {
    let bytes = run.width(0);
    let bits = i64::try_from(bytes * 8).unwrap_or(64);
    let offset = run.value(1)?;
    // With a register offset, a memory operand is a bit string: the offset reaches beyond it.
    let in_memory = matches!(run.operand(0), super::Operand::Mem(_));
    let immediate = matches!(run.operand(1), super::Operand::Imm(_));
    let (value, address) = if in_memory && !immediate {
        let address = bit_address(run)?;

        (super::lane(&run.load(address, bytes)?, 8, 0), Some(address))
    } else {
        (run.value(0)?, None)
    };
    let at = offset % bits.cast_unsigned();
    let mask = 1u64 << at;

    run.state.flags.set(F::CF, value & mask != 0);

    let result = match test {
        BitTest::Bt => return Ok(()),
        BitTest::Bts => value | mask,
        BitTest::Btr => value & !mask,
        BitTest::Btc => value ^ mask,
    };

    match address {
        Some(address) => run.store(address, &result.to_le_bytes()[..bytes]),
        None => run.set(0, result),
    }
}

/// Writes a double-width product to `rdx:rax` (`ax` for bytes).
fn wide_result(run: &mut Run, product: u128, bytes: usize) {
    if bytes == 1 {
        run.set_gpr(0, 2, u64::try_from(product & 0xffff).unwrap_or(0));
        return;
    }

    let part = |v: u128| u64::try_from(v & u128::from(u64::MAX)).unwrap_or(0);

    run.set_gpr(0, bytes, part(product) & low(bytes));
    run.set_gpr(2, bytes, part(product >> (bytes * 8)) & low(bytes));
}

fn multiply(run: &mut Run, is_signed: bool) -> Result<(), Fault> {
    let places = run.places();
    let bytes = run.width(0);

    if places == 1 {
        let a = run.state.gpr[0] & low(bytes);
        let b = run.value(0)?;
        let (product, overflow) = if is_signed {
            let product = i128::from(signed(a, bytes)) * i128::from(signed(b, bytes));
            let low_half = i128::from(signed(
                u64::try_from(product & i128::from(low(bytes))).unwrap_or(0),
                bytes,
            ));

            (product.cast_unsigned(), product != low_half)
        } else {
            let product = u128::from(a) * u128::from(b);
            (product, product > u128::from(low(bytes)))
        };

        run.state.flags.set(F::CF, overflow);
        run.state.flags.set(F::OF, overflow);
        wide_result(run, product, bytes);

        return Ok(());
    }

    // Two and three operand forms: `dst = dst * src` or `dst = src * imm`.
    let first = usize::from(run.insn.operands.len() == 3);
    let a = signed(run.value(first)?, bytes);
    let b = signed(run.value(first + 1)?, run.width(first + 1));
    let product = i128::from(a) * i128::from(b);
    let result = u64::try_from(product & i128::from(low(bytes))).unwrap_or(0);
    let overflow = product != i128::from(signed(result, bytes));

    run.state.flags.set(F::CF, overflow);
    run.state.flags.set(F::OF, overflow);
    run.set(0, result)
}

pub(super) fn core(run: &mut Run, op: Op) -> Result<(), Fault> {
    match op {
        Op::Mov => {
            let value = run.value(1)?;
            let value = if matches!(run.operand(1), super::Operand::Imm(_)) {
                signed(value, run.width(1)).cast_unsigned()
            } else {
                value
            };

            run.set(0, value)
        }
        Op::Movzx => {
            let value = run.value(1)?;
            run.set(0, value)
        }
        Op::Movsx => {
            let value = run.value(1)?;
            let value = signed(value, run.width(1)).cast_unsigned();

            run.set(0, value)
        }
        Op::Movbe => {
            let bytes = run.width(1);
            let value = run.value(1)?.swap_bytes() >> (64 - bytes * 8);

            run.set(0, value)
        }
        Op::Lea => {
            let address = run.address_of(1);
            run.set(0, address)
        }
        Op::Xchg => {
            let (a, b) = (run.value(0)?, run.value(1)?);

            run.set(0, b)?;
            run.set(1, a)
        }
        Op::Xadd => {
            let bytes = run.width(0);
            let (a, b) = (run.value(0)?, run.value(1)?);
            let sum = add(run, a, b, false, bytes);

            run.set(1, a)?;
            run.set(0, sum)
        }
        Op::Cmpxchg => {
            let bytes = run.width(0);
            let (old, new) = (run.value(0)?, run.value(1)?);
            let expected = run.state.gpr[0] & low(bytes);

            subtract(run, expected, old, false, bytes);

            if expected == old {
                run.set(0, new)
            } else {
                run.set_gpr(0, bytes, old);
                Ok(())
            }
        }
        Op::Alu(op) => alu(run, op),
        Op::Inc | Op::Dec => {
            let bytes = run.width(0);
            let a = run.value(0)?;
            let carry = run.state.flags.get(F::CF);
            let result = if op == Op::Inc {
                add(run, a, 1, false, bytes)
            } else {
                subtract(run, a, 1, false, bytes)
            };

            run.state.flags.set(F::CF, carry);
            run.set(0, result)
        }
        Op::Neg => {
            let bytes = run.width(0);
            let a = run.value(0)?;
            let result = subtract(run, 0, a, false, bytes);

            run.set(0, result)
        }
        Op::Not => {
            let a = run.value(0)?;
            run.set(0, !a)
        }
        Op::Shift(kind) => shift(run, kind),
        Op::Bt(test) => bit_test(run, test),
        Op::Bsf | Op::Bsr => {
            let a = run.value(1)?;

            run.state.flags.set(F::ZF, a == 0);

            // A zero source leaves the destination as it was.
            if a == 0 {
                return Ok(());
            }

            let at = if op == Op::Bsf {
                a.trailing_zeros()
            } else {
                a.ilog2()
            };
            run.set(0, u64::from(at))
        }
        Op::Popcnt => {
            let a = run.value(1)?;

            run.state.flags.0 &= !F::STATUS;
            run.state.flags.set(F::ZF, a == 0);
            run.set(0, u64::from(a.count_ones()))
        }
        Op::Lzcnt | Op::Tzcnt => {
            let bits = u32::try_from(run.width(1) * 8).unwrap_or(64);
            let a = run.value(1)?;
            let count = if op == Op::Lzcnt {
                a.leading_zeros() - (64 - bits)
            } else {
                a.trailing_zeros().min(bits)
            };

            run.state.flags.set(F::CF, a == 0);
            run.state.flags.set(F::ZF, count == 0);
            run.set(0, u64::from(count))
        }
        Op::Bswap => {
            let bytes = run.width(0);
            let value = run.value(0)?.swap_bytes() >> (64 - bytes * 8);

            run.set(0, value)
        }
        Op::Blsr | Op::Blsi | Op::Blsmsk => {
            let bytes = run.width(1);
            let a = run.value(1)?;
            let result = match op {
                Op::Blsr => a & a.wrapping_sub(1),
                Op::Blsi => a.isolate_lowest_one(),
                _ => a ^ a.wrapping_sub(1),
            } & low(bytes);

            logic(run, result, bytes);
            // `blsi` carries when the source was not zero, the others when it was.
            run.state.flags.set(F::CF, (a == 0) != (op == Op::Blsi));
            run.set(0, result)
        }
        Op::Imul => multiply(run, true),
        Op::Mul => multiply(run, false),
        Op::Setcc(c) => {
            let on = holds(c, run.state.flags);
            run.set(0, u64::from(on))
        }
        Op::Cmovcc(c) => {
            let value = if holds(c, run.state.flags) {
                run.value(1)?
            } else {
                run.value(0)?
            };
            // A 32-bit destination is written either way.
            run.set(0, value)
        }
        Op::SetCarry(to) => {
            let on = to.unwrap_or(!run.state.flags.get(F::CF));

            run.state.flags.set(F::CF, on);
            Ok(())
        }
        Op::Nop | Op::Pause | Op::Fence(_) => Ok(()),
        Op::Int3 | Op::Rdtsc | Op::Rdtscp | Op::Rdrand | Op::Rdseed | Op::Cpuid | Op::Syscall => {
            Err(Fault::Host)
        }
    }
}

fn divide(run: &mut Run, is_signed: bool) -> Result<(), Fault> {
    let bytes = run.width(0);
    let divisor = run.value(0)?;
    let bits = bytes * 8;
    let dividend = if bytes == 1 {
        u128::from(run.state.gpr[0] & 0xffff)
    } else {
        u128::from(run.state.gpr[2] & low(bytes)) << bits
            | u128::from(run.state.gpr[0] & low(bytes))
    };

    if divisor == 0 {
        return Err(Fault::Divide);
    }

    let (quotient, remainder) = if is_signed {
        let shift = 128 - bits * 2;
        let dividend = (dividend << shift).cast_signed() >> shift;
        let divisor = i128::from(signed(divisor, bytes));
        let quotient = dividend.checked_div(divisor).ok_or(Fault::Divide)?;
        let limit = 1i128 << (bits - 1);

        if !(-limit..limit).contains(&quotient) {
            return Err(Fault::Divide);
        }

        (
            quotient.cast_unsigned(),
            (dividend % divisor).cast_unsigned(),
        )
    } else {
        let divisor = u128::from(divisor);
        let quotient = dividend / divisor;

        if quotient > u128::from(low(bytes)) {
            return Err(Fault::Divide);
        }

        (quotient, dividend % divisor)
    };
    let part = |v: u128| u64::try_from(v & u128::from(low(bytes))).unwrap_or(0);

    if bytes == 1 {
        run.set_gpr(0, 2, part(remainder) << 8 | part(quotient));
    } else {
        run.set_gpr(0, bytes, part(quotient));
        run.set_gpr(2, bytes, part(remainder));
    }

    Ok(())
}

fn double_shift(run: &mut Run, left: bool) -> Result<(), Fault> {
    let bytes = run.width(0);
    let bits = u32::try_from(bytes * 8).unwrap_or(64);
    let (a, b) = (run.value(0)?, run.value(1)?);
    let count = u32::try_from(
        run.value(2)?
            & if bytes == 8 {
                63
            } else {
                31
            },
    )
    .unwrap_or(0);

    if count == 0 {
        return run.set(0, a);
    }

    // A 16-bit count above 16 is undefined; this repeats the destination, as Intel's parts do.
    let wide = if left {
        u128::from(a) << bits | u128::from(b)
    } else {
        u128::from(b) << bits | u128::from(a)
    };
    let result = if left {
        (wide << count) >> bits
    } else {
        wide >> count
    };
    let result = u64::try_from(result & u128::from(low(bytes))).unwrap_or(0);
    let carry = if left {
        a >> (bits.wrapping_sub(count) & 63) & 1
    } else {
        a >> (count - 1) & 1
    } != 0;

    run.state.flags.set(F::CF, carry);
    run.state
        .flags
        .set(F::OF, (a ^ result) >> (bits - 1) & 1 != 0);
    result_flags(run, result, bytes);
    run.set(0, result)
}

fn rotate_carry(run: &mut Run, left: bool) -> Result<(), Fault> {
    let bytes = run.width(0);
    let bits = bytes * 8;
    let a = run.value(0)?;
    let masked = run.value(1)?
        & if bytes == 8 {
            63
        } else {
            31
        };
    let count = usize::try_from(masked).unwrap_or(0) % (bits + 1);

    if count == 0 {
        return run.set(0, a);
    }

    let carry = run.state.flags.get(F::CF);
    let wide = u128::from(carry) << bits | u128::from(a);
    let all = (1u128 << (bits + 1)) - 1;
    let rotated = if left {
        wide << count | wide >> (bits + 1 - count)
    } else {
        wide >> count | wide << (bits + 1 - count)
    } & all;
    let result = u64::try_from(rotated & u128::from(low(bytes))).unwrap_or(0);
    let new_carry = rotated >> bits & 1 != 0;

    run.state.flags.set(F::CF, new_carry);

    let top = result >> (bits - 1) & 1 != 0;
    let overflow = if left {
        top != new_carry
    } else {
        top != (result >> (bits - 2) & 1 != 0)
    };

    run.state.flags.set(F::OF, overflow);
    run.set(0, result)
}

pub(super) fn scalar(run: &mut Run, op: XOp) -> Result<(), Fault> {
    match op {
        XOp::Div(is_signed) => divide(run, is_signed),
        XOp::WidenA(ty) => {
            let to = usize::try_from(ty.numeric_size()).unwrap_or(8);
            let value = signed(run.state.gpr[0], to / 2).cast_unsigned();

            run.set_gpr(0, to, value);
            Ok(())
        }
        XOp::SignFill(ty) => {
            let bytes = usize::try_from(ty.numeric_size()).unwrap_or(8);
            let sign = run.state.gpr[0] >> (bytes * 8 - 1) & 1;

            run.set_gpr(2, bytes, 0u64.wrapping_sub(sign));
            Ok(())
        }
        XOp::DoubleShift(left) => double_shift(run, left),
        XOp::RotateCarry(left) => rotate_carry(run, left),
        XOp::Mulx => {
            let bytes = run.width(0);
            let a = run.state.gpr[2] & low(bytes);
            let product = u128::from(a) * u128::from(run.value(2)?);
            let part = |v: u128| u64::try_from(v & u128::from(low(bytes))).unwrap_or(0);

            // When both destinations are one register, it keeps the high half.
            run.set(1, part(product))?;
            run.set(0, part(product >> (bytes * 8)))
        }
        XOp::AddCarry(cf) => {
            let bytes = run.width(0);
            let flag = if cf {
                F::CF
            } else {
                F::OF
            };
            let carry = run.state.flags.get(flag);
            let wide = u128::from(run.value(0)?) + u128::from(run.value(1)?) + u128::from(carry);

            run.state.flags.set(flag, wide > u128::from(low(bytes)));
            run.set(0, u64::try_from(wide & u128::from(low(bytes))).unwrap_or(0))
        }
        XOp::Andn => {
            let bytes = run.width(0);
            let result = !run.value(1)? & run.value(2)?;
            let result = logic(run, result, bytes);

            run.set(0, result)
        }
        XOp::Bextr => {
            let bytes = run.width(0);
            let (source, control) = (run.value(1)?, run.value(2)?);
            let (start, length) = (control & 0xff, control >> 8 & 0xff);
            let shifted = if start < 64 {
                source >> start
            } else {
                0
            };
            let result = if length < 64 {
                shifted & ((1 << length) - 1)
            } else {
                shifted
            };

            logic(run, result, bytes);
            run.set(0, result)
        }
        XOp::Bzhi => {
            let bytes = run.width(0);
            let (source, index) = (run.value(1)?, run.value(2)? & 0xff);
            let bits = u64::try_from(bytes * 8).unwrap_or(64);
            let result = if index < bits {
                source & ((1 << index) - 1)
            } else {
                source
            };

            logic(run, result, bytes);
            run.state.flags.set(F::CF, index >= bits);
            run.set(0, result)
        }
        XOp::Pdep | XOp::Pext => {
            let (source, mut mask) = (run.value(1)?, run.value(2)?);
            let mut result = 0;
            let mut bit = 1u64;

            while mask != 0 {
                let lowest = mask.isolate_lowest_one();

                if op == XOp::Pdep {
                    if source & bit != 0 {
                        result |= lowest;
                    }
                } else if source & lowest != 0 {
                    result |= bit;
                }

                bit <<= 1;
                mask &= mask - 1;
            }

            run.set(0, result)
        }
        XOp::ShiftX(kind) => {
            let bytes = run.width(0);
            let source = run.value(1)?;
            let count = run.value(2)?
                & if bytes == 8 {
                    63
                } else {
                    31
                };
            let result = match kind {
                ShiftKind::Shl => source << count,
                ShiftKind::Sar => (signed(source, bytes) >> count).cast_unsigned(),
                _ => source >> count,
            };

            run.set(0, result & low(bytes))
        }
        XOp::Rorx => {
            let bytes = run.width(0);
            let bits = u64::try_from(bytes * 8).unwrap_or(64);
            let source = run.value(1)?;
            let n = run.imm() % bits;
            let result = if n == 0 {
                source
            } else {
                source >> n | source << (bits - n)
            };

            run.set(0, result & low(bytes))
        }
        XOp::Crc32 => {
            // CRC-32C, the Castagnoli polynomial, reflected.
            let mut crc = run.state.gpr[usize::from(match run.operand(0) {
                super::Operand::Gpr(r) => r,
                _ => 0,
            })] & low(4);
            let bytes = run.width(1);
            let source = run.value(1)?.to_le_bytes();

            for &byte in &source[..bytes] {
                crc ^= u64::from(byte);

                for _ in 0..8 {
                    crc = crc >> 1 ^ (0x82f6_3b78 & 0u64.wrapping_sub(crc & 1));
                }
            }

            run.set(0, crc)
        }
        XOp::Lahf => {
            let ah = run.state.flags.0 & (F::STATUS & 0xff) | 2;

            run.state.gpr[0] = run.state.gpr[0] & !0xff00 | ah << 8;
            Ok(())
        }
        XOp::Sahf => {
            let kept = F::CF | F::PF | F::AF | F::ZF | F::SF;

            run.state.flags.0 = run.state.flags.0 & !kept | run.state.gpr[0] >> 8 & kept;
            Ok(())
        }
        XOp::Xlat => {
            let address = run.state.gpr[3].wrapping_add(run.state.gpr[0] & 0xff);
            let byte = run.load(address, 1)?[0];

            run.set_gpr(0, 1, u64::from(byte));
            Ok(())
        }
        XOp::Hint => Ok(()),
        XOp::Direction(down) => {
            run.state.flags.set(F::DF, down);
            Ok(())
        }
        XOp::CmpxchgPair(ty) => super::strings::compare_exchange_pair(run, ty == Ty::I64),
        XOp::Str(op, rep) => super::strings::run(run, op, rep),
        XOp::Stmxcsr => {
            let value = u64::from(run.state.mxcsr);
            run.set(0, value)
        }
        XOp::Ldmxcsr => {
            run.state.mxcsr = u32::try_from(run.value(0)?).unwrap_or(0x1f80);
            Ok(())
        }
        XOp::Int | XOp::Xgetbv | XOp::Rdpid => Err(Fault::Host),
    }
}
