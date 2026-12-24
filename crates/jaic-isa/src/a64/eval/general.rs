//! Integer, system and memory instructions.
use super::super::{Operand, Sem};
use super::{Run, access, holds, low, nzcv, set_lane, signed};
use crate::Fault;

/// `a + b + carry` in `bytes`, and the flags it gives.
fn add(a: u64, b: u64, carry: bool, bytes: usize) -> (u64, u64) {
    let bits = bytes * 8;
    let wide = u128::from(a) + u128::from(b) + u128::from(carry);
    let result = u64::try_from(wide & u128::from(low(bytes))).unwrap_or(0);
    let sum = i128::from(signed(a, bytes)) + i128::from(signed(b, bytes)) + i128::from(carry);
    let mut flags = 0;

    if result >> (bits - 1) & 1 != 0 {
        flags |= nzcv::N;
    }

    if result == 0 {
        flags |= nzcv::Z;
    }

    if wide >> bits != 0 {
        flags |= nzcv::C;
    }

    if sum != i128::from(signed(result, bytes)) {
        flags |= nzcv::V;
    }

    (result, flags)
}

/// `value` shifted or rotated within `bytes`.
fn shift(value: u64, kind: u8, by: u32, bytes: usize) -> u64 {
    let bits = u32::try_from(bytes * 8).unwrap_or(64);
    let by = by % bits;
    let value = value & low(bytes);

    if by == 0 {
        return value;
    }

    let out = match kind {
        0 => value << by,
        1 => value >> by,
        2 => (signed(value, bytes) >> by).cast_unsigned(),
        _ => value >> by | value << (bits - by),
    };

    out & low(bytes)
}

/// The second operand of a data-processing instruction, shifted if the operands say so.
fn second(run: &Run) -> u64 {
    match run.insn.operands.get(3) {
        Some(&Operand::Shift(kind, by)) => shift(run.value(2), kind, u32::from(by), run.width()),
        _ => run.value(2),
    }
}

/// `sbfm`, `bfm` and `ubfm`: a field of the source rotated into place.
fn bitfield(run: &mut Run, kind: u8) {
    let bytes = run.width();
    let bits = u64::try_from(bytes * 8).unwrap_or(64);
    let (immr, imms) = (run.imm(2) % bits, run.imm(3) % bits);
    let source = run.value(1);
    // With `imms >= immr` the field starts at `immr` and lands at the bottom; otherwise it is
    // the low `imms + 1` bits and lands at `bits - immr`.
    let (length, from, to) = if imms >= immr {
        (imms - immr + 1, immr, 0)
    } else {
        (imms + 1, 0, bits - immr)
    };
    let ones = u64::MAX >> (64 - length);
    let field = (source >> from) & ones;
    let mut out = field << to;

    match kind {
        0 if field >> (length - 1) & 1 != 0 => {
            // Sign bits above the field.
            if to + length < 64 {
                out |= u64::MAX << (to + length);
            }
        }
        1 => out |= run.value(0) & !(ones << to),
        _ => {}
    }

    run.set(0, out);
}

fn crc(mut crc: u32, data: u64, bytes: u8, castagnoli: bool) -> u32 {
    let polynomial = if castagnoli {
        0x82f6_3b78
    } else {
        0xedb8_8320
    };

    for byte in &data.to_le_bytes()[..usize::from(bytes)] {
        crc ^= u32::from(*byte);

        for _ in 0..8 {
            crc = (crc >> 1)
                ^ if crc & 1 != 0 {
                    polynomial
                } else {
                    0
                };
        }
    }

    crc
}

fn load_register(
    run: &mut Run,
    target: usize,
    address: u64,
    bytes: usize,
    sign: bool,
) -> Result<(), Fault> {
    let mut data = [0; 16];

    run.state.memory.load(address, &mut data[..bytes])?;

    match run.operand(target) {
        Operand::Vec(r) => run.state.vector[usize::from(r)] = data,
        Operand::Gpr(r) => {
            let mut value = u64::from_le_bytes(data[..8].try_into().unwrap_or_default());

            if sign {
                value = signed(value, bytes).cast_unsigned();
            }

            // Sign extension goes as far as the destination; `ldpsw` loads into `x`.
            let into = if sign {
                run.width()
            } else {
                8
            };

            run.set_register(r, into, value);
        }
        _ => {}
    }

    Ok(())
}

fn store_register(run: &mut Run, source: usize, address: u64, bytes: usize) -> Result<(), Fault> {
    let mut data = [0; 16];

    match run.operand(source) {
        Operand::Vec(r) => data = run.state.vector[usize::from(r)],
        Operand::Gpr(r) => set_lane(&mut data, 8, 0, run.register(r)),
        _ => {}
    }

    run.state.memory.store(address, &data[..bytes])
}

/// Atomics and acquire and release accesses fault on an unaligned address.
fn aligned(address: u64, bytes: usize) -> Result<u64, Fault> {
    if address.is_multiple_of(u64::try_from(bytes).unwrap_or(1)) {
        Ok(address)
    } else {
        Err(Fault::Unaligned(address))
    }
}

/// Reads `bytes` at `address` and writes what `change` makes of them, as one step. Returns
/// what was there.
fn exchange(
    run: &mut Run,
    address: u64,
    bytes: usize,
    change: impl Fn(u64) -> Option<u64>,
) -> Result<u64, Fault> {
    let mut old = 0;

    run.state.memory.update(address, bytes, &mut |current| {
        let mut data = [0; 8];

        data[..current.len()].copy_from_slice(current);
        old = u64::from_le_bytes(data);

        if let Some(new) = change(old) {
            current.copy_from_slice(&new.to_le_bytes()[..current.len()]);
        }
    })?;
    Ok(old)
}

fn memory(run: &mut Run) -> Result<(), Fault> {
    let size = run.insn.size;

    match run.insn.instruction.sem {
        Sem::Load(bytes, sign) => {
            let address = run.address(1);
            load_register(run, 0, address, access(bytes, size), sign)
        }
        Sem::Store(bytes) => {
            let address = run.address(1);
            store_register(run, 0, address, access(bytes, size))
        }
        Sem::LoadPair(sign) => {
            let address = run.address(2);
            let bytes = if sign {
                4
            } else {
                size.element()
            };
            let second = address.wrapping_add(u64::try_from(bytes).unwrap_or(0));

            load_register(run, 0, address, bytes, sign)?;
            load_register(run, 1, second, bytes, sign)
        }
        Sem::StorePair => {
            let address = run.address(2);
            let bytes = size.element();
            let second = address.wrapping_add(u64::try_from(bytes).unwrap_or(0));

            store_register(run, 0, address, bytes)?;
            store_register(run, 1, second, bytes)
        }
        Sem::LoadAcquire(bytes) => {
            let address = aligned(run.address(1), access(bytes, size))?;
            load_register(run, 0, address, access(bytes, size), false)
        }
        Sem::StoreRelease(bytes) => {
            let address = aligned(run.address(1), access(bytes, size))?;
            store_register(run, 0, address, access(bytes, size))
        }
        // `cas s, t, [n]`: store `t` if memory holds `s`; `s` gets what was there.
        Sem::Cas(bytes) => {
            let bytes = access(bytes, size);
            let address = aligned(run.address(2), bytes)?;
            let expected = run.value_of(0, bytes);
            let new = run.value_of(1, bytes);
            let old = exchange(run, address, bytes, |old| (old == expected).then_some(new))?;

            if let Operand::Gpr(r) = run.operand(0) {
                run.set_register(r, 8, old);
            }

            Ok(())
        }
        // `ldadd s, t, [n]`: `t` gets what was there, memory the combination with `s`.
        Sem::Atomic(op, bytes) => {
            let bytes = access(bytes, size);
            let address = aligned(run.address(2), bytes)?;
            let operand = run.value_of(0, bytes);
            let old = exchange(run, address, bytes, |old| {
                Some(match op {
                    0 => old.wrapping_add(operand),
                    1 => old & !operand,
                    2 => old ^ operand,
                    3 => old | operand,
                    _ => operand,
                })
            })?;

            if let Operand::Gpr(r) = run.operand(1) {
                run.set_register(r, 8, old);
            }

            Ok(())
        }
        _ => Err(Fault::Unsupported("this instruction")),
    }
}

pub(super) fn run(run: &mut Run) -> Result<(), Fault> {
    let bytes = run.width();
    let bits = bytes * 8;

    match run.insn.instruction.sem {
        Sem::AddSub(subtract, set) => {
            let b = second(run);
            let b = if subtract {
                !b & low(bytes)
            } else {
                b
            };
            let (result, flags) = add(run.value(1), b, subtract, bytes);

            run.set(0, result);

            if set {
                run.state.flags = flags;
            }
        }
        Sem::Carry(subtract, set) => {
            let b = run.value(2);
            let b = if subtract {
                !b & low(bytes)
            } else {
                b
            };
            let carry = run.state.flags & nzcv::C != 0;
            let (result, flags) = add(run.value(1), b, carry, bytes);

            run.set(0, result);

            if set {
                run.state.flags = flags;
            }
        }
        Sem::Logic(op, invert, set) => {
            let b = second(run);
            let b = if invert {
                !b
            } else {
                b
            };
            let a = run.value(1);
            let result = match op {
                0 => a & b,
                1 => a | b,
                _ => a ^ b,
            } & low(bytes);

            run.set(0, result);

            if set {
                let negative = result >> (bits - 1) & 1 != 0;

                run.state.flags = if negative {
                    nzcv::N
                } else {
                    0
                } | if result == 0 {
                    nzcv::Z
                } else {
                    0
                };
            }
        }
        Sem::MoveWide(kind) => {
            let by = match run.insn.operands.get(2) {
                Some(&Operand::Shift(_, by)) => u32::from(by),
                _ => 0,
            };
            let part = (run.imm(1) & 0xffff) << by;
            let value = match kind {
                0 => !part,
                2 => part,
                _ => run.value(0) & !(0xffff << by) | part,
            };

            run.set(0, value);
        }
        Sem::Bitfield(kind) => bitfield(run, kind),
        Sem::Extr => {
            let lsb = u32::try_from(run.imm(3)).unwrap_or(0) % u32::try_from(bits).unwrap_or(64);
            let wide = u128::from(run.value(1)) << bits | u128::from(run.value(2));

            run.set(
                0,
                u64::try_from((wide >> lsb) & u128::from(u64::MAX)).unwrap_or(0),
            );
        }
        Sem::ShiftReg(kind) => {
            let by = u32::try_from(run.value(2) % u64::try_from(bits).unwrap_or(64)).unwrap_or(0);

            run.set(0, shift(run.value(1), kind, by, bytes));
        }
        Sem::Div(false) => {
            run.set(0, run.value(1).checked_div(run.value(2)).unwrap_or(0));
        }
        Sem::Div(true) => {
            let (a, b) = (signed(run.value(1), bytes), signed(run.value(2), bytes));
            let quotient = if b == 0 {
                0
            } else {
                a.wrapping_div(b)
            };

            run.set(0, quotient.cast_unsigned());
        }
        Sem::Crc(size, castagnoli) => {
            let so_far = u32::try_from(run.value_of(1, 4)).unwrap_or(0);
            let out = crc(so_far, run.value_of(2, 8), size, castagnoli);

            run.set(0, u64::from(out));
        }
        Sem::Rbit => {
            let out = run.value(1).reverse_bits() >> (64 - bits);

            run.set(0, out);
        }
        Sem::Rev(group) => {
            let mut data = run.value(1).to_le_bytes();
            // `rev` reverses the whole register.
            let group = if group == 0 {
                bytes
            } else {
                usize::from(group)
            };

            for chunk in data[..bytes].chunks_mut(group) {
                chunk.reverse();
            }

            run.set(0, u64::from_le_bytes(data));
        }
        Sem::Clz => {
            let zeros = u64::from(run.value(1).leading_zeros());

            run.set(0, zeros - u64::try_from(64 - bits).unwrap_or(0));
        }
        Sem::Cls => {
            // The bits after the top one that equal it.
            let v = signed(run.value(1), bytes);
            let differs = (v ^ (v >> 63)).cast_unsigned();
            let same = u64::from(differs.leading_zeros()) - u64::try_from(64 - bits).unwrap_or(0);

            run.set(0, same - 1);
        }
        Sem::MulAdd(subtract) => {
            let product = run.value(1).wrapping_mul(run.value(2));
            let a = run.value(3);

            run.set(
                0,
                if subtract {
                    a.wrapping_sub(product)
                } else {
                    a.wrapping_add(product)
                },
            );
        }
        Sem::MulAddLong(is_signed, subtract) => {
            let widen = |v: u64| {
                if is_signed {
                    signed(v, 4).cast_unsigned()
                } else {
                    v & low(4)
                }
            };
            let product = widen(run.value_of(1, 4)).wrapping_mul(widen(run.value_of(2, 4)));
            let a = run.value(3);

            run.set(
                0,
                if subtract {
                    a.wrapping_sub(product)
                } else {
                    a.wrapping_add(product)
                },
            );
        }
        Sem::MulHigh(is_signed) => {
            let product = if is_signed {
                (i128::from(run.value(1).cast_signed()) * i128::from(run.value(2).cast_signed()))
                    .cast_unsigned()
            } else {
                u128::from(run.value(1)) * u128::from(run.value(2))
            };

            run.set(0, u64::try_from(product >> 64).unwrap_or(0));
        }
        Sem::CondCmp(negative) => {
            let code = match run.operand(3) {
                Operand::Cond(c) => c,
                _ => 14,
            };

            run.state.flags = if holds(code, run.state.flags) {
                let b = run.value(1);
                let b = if negative {
                    b
                } else {
                    !b & low(bytes)
                };

                add(run.value(0), b, !negative, bytes).1
            } else {
                run.imm(2) << 28
            };
        }
        Sem::CondSel(invert, increment) => {
            let code = match run.operand(3) {
                Operand::Cond(c) => c,
                _ => 14,
            };
            let out = if holds(code, run.state.flags) {
                run.value(1)
            } else {
                let b = run.value(2);
                let b = if invert {
                    !b
                } else {
                    b
                };

                b.wrapping_add(u64::from(increment))
            };

            run.set(0, out);
        }
        // Hints and barriers change no register; ordering is the caller's to provide.
        Sem::Nop | Sem::Barrier | Sem::Prefetch => {}
        _ => return memory(run),
    }

    Ok(())
}
