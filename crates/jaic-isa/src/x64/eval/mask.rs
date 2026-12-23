//! The op-mask register instructions.
use super::super::sem::{KOp, Logic, Ty};
use super::{Fault, Flags, Run, low};

pub(super) fn run(run: &mut Run, op: KOp, ty: Ty) -> Result<(), Fault> {
    let bytes = usize::try_from(ty.numeric_size()).unwrap_or(8);
    let bits = u64::try_from(bytes * 8).unwrap_or(64);
    let all = low(bytes);

    let result = match op {
        KOp::Mov => run.value(1)? & all,
        KOp::Not => !run.value(1)? & all,
        KOp::Bin(op) => {
            let (a, b) = (run.value(1)?, run.value(2)?);

            match op {
                Logic::And => a & b & all,
                Logic::Or => (a | b) & all,
                Logic::Xor => (a ^ b) & all,
            }
        }
        KOp::AndNot => !run.value(1)? & run.value(2)? & all,
        KOp::Xnor => !(run.value(1)? ^ run.value(2)?) & all,
        KOp::Add => run.value(1)?.wrapping_add(run.value(2)?) & all,
        KOp::Unpack => {
            // `kunpck` takes its width from the result: half from each source.
            let half = bytes / 2;
            (run.value(1)? & low(half)) << (half * 8) | run.value(2)? & low(half)
        }
        KOp::ShiftLeft | KOp::ShiftRight => {
            let a = run.value(1)? & all;
            let count = run.imm() & 0xff;

            if count >= bits {
                0
            } else if op == KOp::ShiftLeft {
                a << count & all
            } else {
                a >> count
            }
        }
        KOp::OrTest | KOp::Test => {
            let (a, b) = (run.value(0)? & all, run.value(1)? & all);
            let (zero, carry) = if op == KOp::OrTest {
                ((a | b) == 0, (a | b) == all)
            } else {
                (a & b == 0, !a & b == 0)
            };

            run.state.flags.0 &= !Flags::STATUS;
            run.state.flags.set(Flags::ZF, zero);
            run.state.flags.set(Flags::CF, carry);

            return Ok(());
        }
    };

    run.set(0, result)
}
