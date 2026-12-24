//! The string instructions and the double-width compare-exchange.
use super::super::sem::{Rep, StrOp};
use super::general::subtract;
use super::{Fault, Flags, Run, lane, low};

/// The most elements one `rep` runs before it is taken for a runaway count.
const LIMIT: u64 = 1 << 32;

pub(super) fn run(run: &mut Run, op: StrOp, rep: Rep) -> Result<(), Fault> {
    let bytes = usize::from(run.insn.size);
    let step = if run.state.flags.get(Flags::DF) {
        0u64.wrapping_sub(u64::from(run.insn.size))
    } else {
        u64::from(run.insn.size)
    };
    let mut done = 0;

    loop {
        if rep != Rep::Once {
            if run.state.gpr[1] == 0 {
                return Ok(());
            }

            if done == LIMIT {
                return Err(Fault::Unsupported(
                    "a string instruction repeating 2^32 times",
                ));
            }
        }

        let (rax, rsi, rdi) = (run.state.gpr[0], run.state.gpr[6], run.state.gpr[7]);

        match op {
            StrOp::Movs => {
                let value = run.load(rsi, bytes)?;

                run.store(rdi, &value[..bytes])?;
                run.state.gpr[6] = rsi.wrapping_add(step);
                run.state.gpr[7] = rdi.wrapping_add(step);
            }
            StrOp::Stos => {
                run.store(rdi, &rax.to_le_bytes()[..bytes])?;
                run.state.gpr[7] = rdi.wrapping_add(step);
            }
            StrOp::Lods => {
                let value = lane(&run.load(rsi, bytes)?, 8, 0);

                run.set_gpr(0, bytes, value);
                run.state.gpr[6] = rsi.wrapping_add(step);
            }
            StrOp::Cmps => {
                let a = lane(&run.load(rsi, bytes)?, 8, 0);
                let b = lane(&run.load(rdi, bytes)?, 8, 0);

                subtract(run, a, b, false, bytes);
                run.state.gpr[6] = rsi.wrapping_add(step);
                run.state.gpr[7] = rdi.wrapping_add(step);
            }
            StrOp::Scas => {
                let b = lane(&run.load(rdi, bytes)?, 8, 0);

                subtract(run, rax & low(bytes), b, false, bytes);
                run.state.gpr[7] = rdi.wrapping_add(step);
            }
        }

        done += 1;

        if rep == Rep::Once {
            return Ok(());
        }

        run.state.gpr[1] = run.state.gpr[1].wrapping_sub(1);
        let equal = run.state.flags.get(Flags::ZF);

        if matches!(rep, Rep::Repe) && !equal || matches!(rep, Rep::Repne) && equal {
            return Ok(());
        }
    }
}

/// `cmpxchg8b` and `cmpxchg16b`: `rdx:rax` against memory, `rcx:rbx` stored when equal.
pub(super) fn compare_exchange_pair(run: &mut Run, quad: bool) -> Result<(), Fault> {
    let half = if quad {
        8
    } else {
        4
    };
    let address = run.address_of(0);

    if quad && !address.is_multiple_of(16) {
        return Err(Fault::Memory(address));
    }

    let old = run.load(address, half * 2)?;
    let (old_low, old_high) = (lane(&old, half, 0), lane(&old, half, 1));
    let equal = old_low == run.state.gpr[0] & low(half) && old_high == run.state.gpr[2] & low(half);

    run.state.flags.set(Flags::ZF, equal);

    let mut new = old;

    if equal {
        new[..half].copy_from_slice(&run.state.gpr[3].to_le_bytes()[..half]);
        new[half..half * 2].copy_from_slice(&run.state.gpr[1].to_le_bytes()[..half]);
    } else {
        run.set_gpr(0, half, old_low);
        run.set_gpr(2, half, old_high);
    }

    run.store(address, &new[..half * 2])
}
