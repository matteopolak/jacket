//! What each instruction computes, on a register file in ordinary memory.
//!
//! [`run`] takes the same [`Insn`] the encoder takes, so a test can run one instruction both
//! ways and compare the registers, the flags and the memory.
#![allow(
    clippy::disallowed_methods,
    reason = "arm64 registers and memory are little-endian on every host"
)]
mod crypto;
mod float;
mod general;
mod vector;

use super::{Insn, Memory as Address, Operand, Sem, Size};
use crate::{Fault, Memory};

/// The condition flags, where `NZCV` holds them.
pub mod nzcv {
    pub const N: u64 = 1 << 31;
    pub const Z: u64 = 1 << 30;
    pub const C: u64 = 1 << 29;
    pub const V: u64 = 1 << 28;
}

/// The registers, the flags and the memory an instruction works on.
pub struct State<'m> {
    /// `x0` to `x30`.
    pub gpr: [u64; 31],
    pub vector: [[u8; 16]; 32],
    /// `NZCV` in place: see [`nzcv`].
    pub flags: u64,
    pub memory: &'m mut dyn Memory,
}

impl<'m> State<'m> {
    /// Zeroed registers over `memory`.
    pub fn new(memory: &'m mut dyn Memory) -> Self {
        State {
            gpr: [0; 31],
            vector: [[0; 16]; 32],
            flags: 0,
            memory,
        }
    }
}

pub(super) type Bytes = [u8; 16];

/// Element `i` of `size` bytes, zero-extended.
pub(super) fn lane(value: &Bytes, size: usize, i: usize) -> u64 {
    let mut out = [0; 8];

    out[..size].copy_from_slice(&value[i * size..(i + 1) * size]);
    u64::from_le_bytes(out)
}

pub(super) fn set_lane(value: &mut Bytes, size: usize, i: usize, element: u64) {
    value[i * size..(i + 1) * size].copy_from_slice(&element.to_le_bytes()[..size]);
}

/// The mask of the low `bytes`.
pub(super) fn low(bytes: usize) -> u64 {
    if bytes >= 8 {
        u64::MAX
    } else {
        (1 << (bytes * 8)) - 1
    }
}

/// The low `bytes` of `value` as a signed number.
pub(super) fn signed(value: u64, bytes: usize) -> i64 {
    let shift = 64 - bytes.min(8) * 8;
    (value << shift).cast_signed() >> shift
}

/// Whether condition `code` (0 `eq` to 15) holds.
#[must_use]
pub fn holds(code: u8, flags: u64) -> bool {
    let has = |flag| flags & flag != 0;
    let base = match code >> 1 {
        0 => has(nzcv::Z),
        1 => has(nzcv::C),
        2 => has(nzcv::N),
        3 => has(nzcv::V),
        4 => has(nzcv::C) && !has(nzcv::Z),
        5 => has(nzcv::N) == has(nzcv::V),
        6 => has(nzcv::N) == has(nzcv::V) && !has(nzcv::Z),
        _ => return true,
    };

    base != (code & 1 == 1)
}

/// The flags an instruction reads and writes, in [`nzcv`] positions.
#[must_use]
pub fn flags(sem: Sem, operands: &[Operand]) -> (u64, u64) {
    let all = nzcv::N | nzcv::Z | nzcv::C | nzcv::V;
    let of = |code: u8| match code >> 1 {
        0 => nzcv::Z,
        1 => nzcv::C,
        2 => nzcv::N,
        3 => nzcv::V,
        4 => nzcv::C | nzcv::Z,
        5 => nzcv::N | nzcv::V,
        6 => nzcv::N | nzcv::V | nzcv::Z,
        _ => 0,
    };
    let condition = operands
        .iter()
        .find_map(|o| match o {
            &Operand::Cond(c) => Some(of(c)),
            _ => None,
        })
        .unwrap_or(0);

    match sem {
        Sem::AddSub(_, set) | Sem::Logic(_, _, set) => (
            0,
            if set {
                all
            } else {
                0
            },
        ),
        Sem::Carry(_, set) => (
            nzcv::C,
            if set {
                all
            } else {
                0
            },
        ),
        Sem::CondCmp(_) => (condition, all),
        Sem::CondSel(..) => (condition, 0),
        _ => (0, 0),
    }
}

/// One instruction being run.
pub(super) struct Run<'a, 's, 'm> {
    pub insn: &'a Insn<'a>,
    pub state: &'s mut State<'m>,
}

impl Run<'_, '_, '_> {
    pub(super) fn operand(&self, i: usize) -> Operand {
        self.insn.operands[i]
    }

    /// The bytes of a general register at this size.
    pub(super) fn width(&self) -> usize {
        self.insn.size.element().min(8)
    }

    /// General register `r`; 31 reads as zero.
    pub(super) fn register(&self, r: u8) -> u64 {
        self.state.gpr.get(usize::from(r)).copied().unwrap_or(0)
    }

    /// Writes general register `r` with `bytes` of `value`, clearing the rest; 31 takes
    /// nothing.
    pub(super) fn set_register(&mut self, r: u8, bytes: usize, value: u64) {
        if let Some(register) = self.state.gpr.get_mut(usize::from(r)) {
            *register = value & low(bytes);
        }
    }

    /// Operand `i`, a register or an immediate, cut to `bytes`.
    pub(super) fn value_of(&self, i: usize, bytes: usize) -> u64 {
        match self.operand(i) {
            Operand::Gpr(r) => self.register(r) & low(bytes),
            Operand::Imm(v) => v.cast_unsigned() & low(bytes),
            _ => 0,
        }
    }

    pub(super) fn value(&self, i: usize) -> u64 {
        self.value_of(i, self.width())
    }

    pub(super) fn set(&mut self, i: usize, value: u64) {
        if let Operand::Gpr(r) = self.operand(i) {
            self.set_register(r, self.width(), value);
        }
    }

    pub(super) fn imm(&self, i: usize) -> u64 {
        match self.insn.operands.get(i) {
            Some(&Operand::Imm(v)) => v.cast_unsigned(),
            _ => 0,
        }
    }

    pub(super) fn vector(&self, i: usize) -> Bytes {
        match self.operand(i) {
            Operand::Vec(r) => self.state.vector[usize::from(r)],
            _ => [0; 16],
        }
    }

    /// Writes the low `bytes` of `value` to vector operand `i`, clearing the rest.
    pub(super) fn set_vector(&mut self, i: usize, value: &Bytes, bytes: usize) {
        if let Operand::Vec(r) = self.operand(i) {
            let mut out = [0; 16];

            out[..bytes].copy_from_slice(&value[..bytes]);
            self.state.vector[usize::from(r)] = out;
        }
    }

    /// The address a memory operand names.
    pub(super) fn address(&self, i: usize) -> u64 {
        let Operand::Mem(Address {
            base,
            index,
            offset,
        }) = self.operand(i)
        else {
            return 0;
        };
        let scaled = index.map_or(0, |(r, shift)| self.register(r) << shift);

        self.register(base)
            .wrapping_add(scaled)
            .wrapping_add(i64::from(offset).cast_unsigned())
    }
}

/// Runs one instruction. The operands must be ones `encode` accepts.
///
/// # Errors
/// [`Fault`] when memory cannot be reached or the instruction needs the machine.
pub fn run(insn: &Insn, state: &mut State) -> Result<(), Fault> {
    let mut run = Run {
        insn,
        state,
    };

    match insn.instruction.sem {
        Sem::Vector(op) => vector::run(&mut run, op),
        Sem::Widen(op, is_signed, high) => {
            vector::widen(&mut run, op, is_signed, high);
            Ok(())
        }
        Sem::Aes(_)
        | Sem::Sha1(_)
        | Sem::Sha256(_)
        | Sem::Sha512(_)
        | Sem::Rax1
        | Sem::Eor3
        | Sem::Bcax
        | Sem::Xar => {
            crypto::run(&mut run);
            Ok(())
        }
        // The names shared with a vector instruction.
        _ if insn.size.is_arrangement() => vector::shared(&mut run),
        _ => general::run(&mut run),
    }
}

/// The size of an operation on a register, for loads that name it.
pub(super) fn access(bytes: u8, size: Size) -> usize {
    if bytes == 0 {
        size.element()
    } else {
        usize::from(bytes)
    }
}
