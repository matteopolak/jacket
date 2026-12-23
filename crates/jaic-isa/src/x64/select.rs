//! Which encoding of an instruction takes the operands a block gives it.
use super::Instruction;
use super::insn::Operand;
use super::row::{Enc, Map, Pp, Space};
use super::sem::{B2, Lane, Sem, Shift, Ty, VOp};
use super::shape::{Arg, Class, Masking, broadcast_element, lengths, masking, operands, sizes};

/// Picks the encoding for `operands`: the first of the instruction's encodings that takes them.
#[must_use]
pub fn select(
    instruction: &Instruction,
    operands_given: &[Operand],
    size: u16,
    length: u16,
    mask: Option<(u8, bool)>,
    broadcast: bool,
) -> Option<&'static Enc> {
    select_in(
        instruction,
        operands_given,
        size,
        length,
        mask,
        broadcast,
        false,
    )
}

/// [`select`] among the `EVEX` encodings only when `evex` asks for one, as a rounding mode does.
pub(super) fn select_in(
    instruction: &Instruction,
    operands_given: &[Operand],
    size: u16,
    length: u16,
    mask: Option<(u8, bool)>,
    broadcast: bool,
    evex: bool,
) -> Option<&'static Enc> {
    let sem = instruction.sem();
    let needs_evex = evex
        || mask.is_some()
        || broadcast
        || (matches!(sem, Sem::Vector(_)) && length == 64)
        || operands_given
            .iter()
            .any(|o| matches!(o, Operand::Vec(16..)));
    let to_memory = matches!(operands_given.first(), Some(Operand::Mem(_)));

    // `k0` in `aaa` means no mask.
    if mask.is_some_and(|(k, _)| !(1..8).contains(&k)) {
        return None;
    }

    if broadcast && !operands_given.iter().any(|o| matches!(o, Operand::Mem(_))) {
        return None;
    }

    // `lock` is only valid with a memory destination.
    if instruction.name.starts_with("lock_")
        && !matches!(operands_given.first(), Some(Operand::Mem(_)))
    {
        return None;
    }

    instruction.encodings().find(|enc| {
        let shape = operands(sem, enc);

        (!needs_evex || enc.space == Space::Evex)
            && sizes(sem, enc).contains(&size)
            && (size != 1 || enc.byte || sizes(sem, enc) == [1])
            && lengths_of(sem, enc).contains(&length)
            && shape.len() == operands_given.len()
            && shape.iter().zip(operands_given).all(|(&arg, &operand)| {
                accepts(enc, arg, operand, size) && encodable(enc, arg, operand, length)
            })
            && mask.is_none_or(|(_, zero)| match masking(sem, enc) {
                Masking::None => false,
                // Memory keeps what a clear mask bit leaves out.
                Masking::Merge => !zero,
                Masking::Zero => !(zero && to_memory),
            })
            && (!broadcast || broadcast_element(sem, enc) != 0)
    })
}

/// Whether the bytes have room for the operand's registers.
fn encodable(enc: &Enc, arg: Arg, operand: Operand, length: u16) -> bool {
    let evex = enc.space == Space::Evex;
    let vectors = match enc.space {
        _ if length == 8 => 8,
        Space::Evex => 32,
        _ => 16,
    };

    match operand {
        Operand::Gpr(n) => n < 16,
        Operand::Mask(n) => n < 8,
        Operand::Vec(n) => n < vectors,
        Operand::Mem(a) => {
            a.base.is_none_or(|b| b < 16)
                && a.index.is_none_or(|(index, scale)| {
                    let exists = match arg {
                        Arg::Vsib(..) if evex => index < 32,
                        Arg::Vsib(..) => index < 16,
                        // 4 in the `SIB` byte says there is no index.
                        _ => index < 16 && index != 4,
                    };

                    exists && matches!(scale, 1 | 2 | 4 | 8)
                })
        }
        Operand::Imm(_) => true,
    }
}

/// [`lengths`], with the MMX length of the legacy integer instructions that have one.
fn lengths_of(sem: Sem, enc: &Enc) -> Vec<u16> {
    let mut out = lengths(sem, enc).to_vec();

    if mmx(sem, enc) {
        out.push(8);
    }

    out
}

/// Whether the legacy encoding has a 64-bit MMX form: the same opcode without `66`.
#[must_use]
pub fn mmx(sem: Sem, enc: &Enc) -> bool {
    let Sem::Vector(op) = sem else {
        return false;
    };

    // `andpd` and its family are SSE only.
    let float_logic = enc.map == Map::M0F && (0x54..=0x57).contains(&enc.op);

    if enc.space != Space::Legacy || enc.pp != Pp::P66 || float_logic {
        return false;
    }

    match op {
        // `movd` and `movq` between an MMX register and a general register or memory.
        VOp::MovScalarInt(_) => matches!(enc.op, 0x6e | 0x7e),
        VOp::Lanes(lane, ty, false) => match lane {
            Lane::Add | Lane::Sub => true,
            Lane::And | Lane::Or | Lane::Xor | Lane::AndNot => true,
            Lane::CmpEq | Lane::CmpGt => ty != Ty::I64,
            Lane::Mul => ty == Ty::I16,
            Lane::MinS | Lane::MaxS => ty == Ty::I16,
            Lane::MinU | Lane::MaxU => ty == Ty::I8,
            _ => false,
        },
        VOp::Shift(kind, ty) => !(kind == Shift::Arith && ty == Ty::I64),
        VOp::Bin(b, ty) => !matches!(b, B2::Shlv | B2::Shrv | B2::Sarv) && ty != Ty::I64,
        VOp::Horizontal(_, _, ty) => matches!(ty, Ty::I16 | Ty::I32),
        VOp::Pmaddwd
        | VOp::Pmaddubsw
        | VOp::Psadbw
        | VOp::MulEven(false)
        | VOp::Pshufb
        | VOp::Palignr => true,
        VOp::Unpack(_, ty) => ty != Ty::I64,
        VOp::Pack(from, unsigned) => !(from == Ty::I32 && unsigned),
        _ => false,
    }
}

/// The bytes an immediate operand of `arg` takes at this operand size.
#[must_use]
pub fn immediate_bytes(arg: u8, size: u16) -> u16 {
    if arg == 0 {
        size.min(4)
    } else {
        u16::from(arg)
    }
}

fn accepts(enc: &Enc, arg: Arg, operand: Operand, size: u16) -> bool {
    match (arg, operand) {
        (Arg::Reg(class, _) | Arg::RegMem(class, ..), Operand::Gpr(_)) => class == Class::Gpr,
        (Arg::Reg(class, _) | Arg::RegMem(class, ..), Operand::Vec(_)) => class == Class::Vec,
        (Arg::Reg(class, _) | Arg::RegMem(class, ..), Operand::Mask(_)) => class == Class::Mask,
        (Arg::Mem(_) | Arg::RegMem(..) | Arg::Vsib(..), Operand::Mem(_)) => true,
        (Arg::Cl, Operand::Gpr(register)) => register == 1,
        (Arg::One, Operand::Imm(value)) => value == 1,
        (Arg::Imm(bytes), Operand::Imm(value)) => {
            let bytes = immediate_bytes(bytes, size);

            if bytes >= 8 {
                return true;
            }

            let bits = u32::from(bytes) * 8;
            // Sign-extended immediates must be signed values; the others may be either.
            let sign_extended =
                matches!(enc.op, 0x83 | 0x6b) && enc.map == Map::One || (size == 8 && bytes == 4);
            let high = if sign_extended {
                (1i64 << (bits - 1)) - 1
            } else {
                (1i64 << bits) - 1
            };

            (-(1i64 << (bits - 1))..=high).contains(&value)
        }
        _ => false,
    }
}
