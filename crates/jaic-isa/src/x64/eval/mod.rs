//! What each instruction computes, on a register file in ordinary memory.
//!
//! [`run`] takes the same [`Insn`] the encoder takes, so a test can run one instruction both
//! ways and compare the registers. Instructions whose result depends on the machine they run
//! on (`rdtsc`, `cpuid`, `syscall`) are the caller's: [`run`] returns [`Fault::Host`].
#![allow(
    clippy::disallowed_methods,
    reason = "x86 registers and memory are little-endian on every host"
)]
mod crypto;
mod float;
mod general;
mod mask;
mod memory;
mod numeric;
mod shuffle;
mod strings;
mod vector;

use super::insn::{Address, Insn, Operand};
use super::{
    Arg, Class, Enc, Layout, Op, Sem, Space, VOp, W, Width, alignment, broadcast_element,
    memory_element,
};

/// The arithmetic flags and the direction flag, at their `RFLAGS` positions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Flags(pub u64);

impl Flags {
    pub const AF: u64 = 1 << 4;
    pub const CF: u64 = 1 << 0;
    pub const DF: u64 = 1 << 10;
    pub const OF: u64 = 1 << 11;
    pub const PF: u64 = 1 << 2;
    pub const SF: u64 = 1 << 7;
    /// The flags arithmetic writes.
    pub const STATUS: u64 = Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::OF;
    pub const ZF: u64 = 1 << 6;

    #[must_use]
    pub fn get(self, flag: u64) -> bool {
        self.0 & flag != 0
    }

    pub fn set(&mut self, flag: u64, on: bool) {
        self.0 = if on {
            self.0 | flag
        } else {
            self.0 & !flag
        };
    }
}

/// Why an instruction did not complete.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// `div` or `idiv` by zero, or a quotient too wide.
    Divide,
    /// Memory that cannot be read or written, at this address.
    Memory(u64),
    /// An address the instruction requires to be aligned, and it is not.
    Unaligned(u64),
    /// The result depends on the machine: the caller supplies it.
    Host,
    /// Something this evaluator does not compute, named.
    Unsupported(&'static str),
}

/// The memory instructions read and write.
pub trait Memory {
    /// Fills `bytes` from `address`.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be read.
    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault>;

    /// Writes `bytes` at `address`.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be written.
    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault>;

    /// Reads `length` bytes (at most 16) at `address`, changes them and writes them back as
    /// one step no other thread can come between.
    ///
    /// # Errors
    /// [`Fault::Memory`] when the range cannot be read or written.
    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault>;
}

/// The registers and memory an instruction works on.
pub struct State<'m> {
    pub gpr: [u64; 16],
    /// `zmm0` to `zmm31`; `xmm` and `ymm` are their low bytes.
    pub vector: [[u8; 64]; 32],
    /// `mm0` to `mm7`.
    pub mmx: [[u8; 8]; 8],
    pub mask: [u64; 8],
    pub flags: Flags,
    /// The SSE control and status register.
    pub mxcsr: u32,
    pub memory: &'m mut dyn Memory,
}

impl<'m> State<'m> {
    /// Zeroed registers over `memory`.
    pub fn new(memory: &'m mut dyn Memory) -> State<'m> {
        State {
            gpr: [0; 16],
            vector: [[0; 64]; 32],
            mmx: [[0; 8]; 8],
            mask: [0; 8],
            flags: Flags::default(),
            mxcsr: 0x1f80,
            memory,
        }
    }
}

/// A vector register or a memory operand, as bytes.
pub(super) type Bytes = [u8; 64];

/// Element `i` of `size` bytes, zero-extended.
pub(super) fn lane(value: &Bytes, size: usize, i: usize) -> u64 {
    let mut out = [0; 8];

    out[..size].copy_from_slice(&value[i * size..(i + 1) * size]);
    u64::from_le_bytes(out)
}

pub(super) fn set_lane(value: &mut Bytes, size: usize, i: usize, element: u64) {
    value[i * size..(i + 1) * size].copy_from_slice(&element.to_le_bytes()[..size]);
}

/// The low `bytes` of `value` as a signed number.
pub(super) fn signed(value: u64, bytes: usize) -> i64 {
    let shift = 64 - bytes * 8;
    (value << shift).cast_signed() >> shift
}

/// The mask of the low `bytes`.
pub(super) fn low(bytes: usize) -> u64 {
    if bytes >= 8 {
        u64::MAX
    } else {
        (1 << (bytes * 8)) - 1
    }
}

/// One instruction being run.
pub(super) struct Run<'a, 's, 'm> {
    pub insn: &'a Insn<'a>,
    pub state: &'s mut State<'m>,
    pub shape: Vec<Arg>,
    /// The registers as the instruction found them: its address is made from these, even when
    /// it overwrites one of them.
    pub initial: [u64; 16],
}

impl Run<'_, '_, '_> {
    pub(super) fn enc(&self) -> &Enc {
        self.insn.enc
    }

    pub(super) fn operand(&self, i: usize) -> Operand {
        self.insn.operands[i]
    }

    /// How many operands are not immediates.
    pub(super) fn places(&self) -> usize {
        self.shape
            .iter()
            .filter(|a| !matches!(a, Arg::Imm(_) | Arg::One | Arg::Cl))
            .count()
    }

    /// The last immediate operand.
    pub(super) fn imm(&self) -> u64 {
        match self.insn.operands.last() {
            Some(&Operand::Imm(value)) => value.cast_unsigned(),
            _ => 0,
        }
    }

    /// The bytes operand `i` covers.
    pub(super) fn width(&self, i: usize) -> usize {
        let size = self.insn.size;
        let length = self.insn.length;
        let of = |w: Width| usize::from(w.bytes(size, length));
        let memory = matches!(self.insn.operands[i], Operand::Mem(_));

        match self.shape[i] {
            Arg::Reg(_, w) => of(w),
            Arg::RegMem(_, _, w) if memory => of(w),
            Arg::RegMem(_, w, _) => of(w),
            Arg::Mem(w) => of(w),
            Arg::Vsib(_, element) => usize::from(element),
            Arg::Cl => 1,
            Arg::One => 1,
            Arg::Imm(0) => usize::from(size.min(4)),
            Arg::Imm(n) => usize::from(n),
        }
    }

    /// The address a memory operand names; `index` is the vector index element of a gather.
    pub(super) fn address(&self, address: Address, index: Option<u64>) -> u64 {
        let base = address.base.map_or(0, |b| self.initial[usize::from(b)]);
        let scaled = address.index.map_or(0, |(register, scale)| {
            index
                .unwrap_or_else(|| self.initial[usize::from(register)])
                .wrapping_mul(u64::from(scale))
        });

        base.wrapping_add(scaled)
            .wrapping_add(i64::from(address.disp).cast_unsigned())
    }

    /// The address operand `i`, which is in memory, names.
    pub(super) fn address_of(&self, i: usize) -> u64 {
        match self.operand(i) {
            Operand::Mem(address) => self.address(address, None),
            _ => 0,
        }
    }

    pub(super) fn load(&mut self, address: u64, bytes: usize) -> Result<Bytes, Fault> {
        let mut out = [0; 64];

        self.state.memory.load(address, &mut out[..bytes])?;
        Ok(out)
    }

    pub(super) fn store(&mut self, address: u64, value: &[u8]) -> Result<(), Fault> {
        self.state.memory.store(address, value)
    }

    /// Operand `i` as bytes, zero past its width.
    pub(super) fn read(&mut self, i: usize) -> Result<Bytes, Fault> {
        let width = self.width(i);
        let mut out = [0; 64];

        match self.operand(i) {
            Operand::Gpr(r) => {
                out[..8].copy_from_slice(&self.state.gpr[usize::from(r)].to_le_bytes());
                out[width.min(8)..8].fill(0);
            }
            Operand::Vec(r) if self.insn.length == 8 => {
                out[..8].copy_from_slice(&self.state.mmx[usize::from(r)]);
            }
            Operand::Vec(r) => {
                out[..width].copy_from_slice(&self.state.vector[usize::from(r)][..width]);
            }
            Operand::Mask(r) => {
                out[..8].copy_from_slice(&self.state.mask[usize::from(r)].to_le_bytes());
            }
            Operand::Mem(address) => {
                let address = self.address(address, None);
                return self.load_operand(address, width);
            }
            Operand::Imm(value) => out[..8].copy_from_slice(&value.to_le_bytes()),
        }

        Ok(out)
    }

    /// The memory source of `width` bytes: one element repeated under a broadcast, and only
    /// the selected elements where the write mask keeps the processor off the others.
    fn load_operand(&mut self, address: u64, width: usize) -> Result<Bytes, Fault> {
        let sem = self.insn.instruction.sem();
        let element = usize::from(memory_element(sem, self.enc()));
        let suppresses = self.insn.mask.is_some() && element != 0 && element <= width;
        let selected = self.lane_mask();
        // Whether the mask selects any of the lanes `first`, `first + step`... below `lanes`.
        let wanted = |first: usize, step: usize, lanes: usize| {
            (first..lanes)
                .step_by(step)
                .any(|lane| selected >> lane & 1 != 0)
        };
        let mut out = [0; 64];

        if self.insn.broadcast {
            let one = usize::from(broadcast_element(sem, self.enc()));

            if !suppresses || wanted(0, 1, width / one) {
                let value = self.load(address, one)?;

                for chunk in out[..width].chunks_mut(one) {
                    chunk.copy_from_slice(&value[..one]);
                }
            }

            return Ok(out);
        }

        if !suppresses {
            return self.load(address, width);
        }

        // A broadcast instruction repeats its source, so several lanes read one element.
        let lanes = if matches!(sem, Sem::Vector(VOp::Broadcast(_))) {
            usize::from(self.insn.length) / element
        } else {
            width / element
        };

        for at in (0..width).step_by(element) {
            if wanted(at / element, width / element, lanes) {
                let from = address.wrapping_add(u64::try_from(at).unwrap_or(0));

                self.state.memory.load(from, &mut out[at..at + element])?;
            }
        }

        Ok(out)
    }

    /// Operand `i` as a number of at most 8 bytes.
    pub(super) fn value(&mut self, i: usize) -> Result<u64, Fault> {
        let width = self.width(i).min(8);
        let bytes = self.read(i)?;

        Ok(lane(&bytes, 8, 0) & low(width))
    }

    /// Writes a general-purpose register as the processor does: 32-bit results clear the upper
    /// half, narrower ones keep it.
    pub(super) fn set_gpr(&mut self, register: u8, bytes: usize, value: u64) {
        let old = self.state.gpr[usize::from(register)];

        self.state.gpr[usize::from(register)] = match bytes {
            1 | 2 => old & !low(bytes) | value & low(bytes),
            4 => value & low(4),
            _ => value,
        };
    }

    /// Writes operand `i`: the whole register for a vector one (the legacy encodings keep the
    /// bytes above their width, `VEX` and `EVEX` clear them), and no lane mask.
    pub(super) fn write(&mut self, i: usize, value: &Bytes) -> Result<(), Fault> {
        let width = self.width(i);

        match self.operand(i) {
            Operand::Gpr(r) => self.set_gpr(r, width, lane(value, 8, 0)),
            Operand::Vec(r) if self.insn.length == 8 => {
                self.state.mmx[usize::from(r)].copy_from_slice(&value[..8]);
            }
            Operand::Vec(r) => {
                let register = &mut self.state.vector[usize::from(r)];

                register[..width].copy_from_slice(&value[..width]);

                if self.insn.enc.space != Space::Legacy {
                    register[width..].fill(0);
                }
            }
            Operand::Mask(r) => self.state.mask[usize::from(r)] = lane(value, 8, 0),
            Operand::Mem(address) => {
                let address = self.address(address, None);

                self.store(address, &value[..width])?;
            }
            Operand::Imm(_) => {}
        }

        Ok(())
    }

    pub(super) fn set(&mut self, i: usize, value: u64) -> Result<(), Fault> {
        let mut bytes = [0; 64];

        bytes[..8].copy_from_slice(&value.to_le_bytes());
        self.write(i, &bytes)
    }

    /// The write mask's bits, all ones without one.
    pub(super) fn lane_mask(&self) -> u64 {
        self.insn
            .mask
            .map_or(u64::MAX, |(k, _)| self.state.mask[usize::from(k)])
    }

    /// Writes a vector result of `element`-byte lanes through the write mask.
    pub(super) fn write_lanes(
        &mut self,
        i: usize,
        mut value: Bytes,
        element: usize,
    ) -> Result<(), Fault> {
        // Memory keeps what a clear mask bit leaves out: those elements are not touched.
        if let (Some(_), Operand::Mem(address)) = (self.insn.mask, self.operand(i)) {
            let address = self.address(address, None);
            let selected = self.lane_mask();

            // The extracts check the whole destination, whatever the mask.
            if matches!(self.insn.instruction.sem(), Sem::Vector(VOp::Extract(..))) {
                self.load(address, self.width(i))?;
            }

            for lane_at in (0..self.width(i) / element).filter(|&n| selected >> n & 1 != 0) {
                let at = lane_at * element;
                let to = address.wrapping_add(u64::try_from(at).unwrap_or(0));

                self.store(to, &value[at..at + element])?;
            }

            return Ok(());
        }

        if let Some((_, zero)) = self.insn.mask {
            let selected = self.lane_mask();
            let old = if zero {
                [0; 64]
            } else {
                self.read(i)?
            };

            for lane_at in 0..self.width(i) / element {
                if selected >> lane_at & 1 == 0 {
                    let kept = lane(&old, element, lane_at);

                    set_lane(&mut value, element, lane_at, kept);
                }
            }
        }

        self.write(i, &value)
    }

    /// The two sources: `dst, src` of the legacy form reads `dst` too, `dst, a, b` does not.
    pub(super) fn sources(&mut self) -> Result<(Bytes, Bytes), Fault> {
        let first = usize::from(self.places() == 3);
        Ok((self.read(first)?, self.read(first + 1)?))
    }
}

/// Runs one instruction.
///
/// # Errors
/// See [`Fault`]. Registers and memory written before a fault stay written.
pub fn run(insn: &Insn<'_>, state: &mut State<'_>) -> Result<(), Fault> {
    if insn.enc.layout == Layout::Missing {
        return Err(Fault::Unsupported("an instruction no processor has"));
    }

    let sem = insn.instruction.sem();
    // `lock`, and `xchg` with memory, read and write as one step.
    let atomic = insn.instruction.name.starts_with("lock_") || matches!(sem, Sem::Core(Op::Xchg));
    let memory = insn
        .operands
        .iter()
        .position(|o| matches!(o, Operand::Mem(_)));

    if let Some(at) = memory {
        check_alignment(insn, state, at)?;

        if atomic {
            return locked(insn, state, at);
        }
    }

    plain(insn, state)
}

/// Faults where the processor demands an aligned address and this one is not.
fn check_alignment(insn: &Insn<'_>, state: &mut State<'_>, at: usize) -> Result<(), Fault> {
    let sem = insn.instruction.sem();
    let required = alignment(sem, insn.enc, insn.length);

    // A masked move that selects nothing touches nothing, so nothing is unaligned.
    let lanes = usize::from(insn.length) / usize::from(memory_element(sem, insn.enc).max(1));
    let nothing = insn.mask.is_some_and(|(k, _)| {
        (0..lanes.min(64)).all(|lane| state.mask[usize::from(k)] >> lane & 1 == 0)
    });

    if required == 0 || nothing {
        return Ok(());
    }

    let initial = state.gpr;
    let run = Run {
        insn,
        state,
        shape: insn.shape(),
        initial,
    };
    let address = run.address_of(at);

    if address.is_multiple_of(u64::from(required)) {
        Ok(())
    } else {
        Err(Fault::Unaligned(address))
    }
}

/// The bytes one instruction works on, standing in for memory.
struct Copied {
    address: u64,
    bytes: [u8; 16],
    length: usize,
}

impl Copied {
    fn range(&self, address: u64, length: usize) -> Result<std::ops::Range<usize>, Fault> {
        usize::try_from(address.wrapping_sub(self.address))
            .ok()
            .filter(|&at| at + length <= self.length)
            .map(|at| at..at + length)
            .ok_or(Fault::Memory(address))
    }
}

impl Memory for Copied {
    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        bytes.copy_from_slice(&self.bytes[range]);
        Ok(())
    }

    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        self.bytes[range].copy_from_slice(bytes);
        Ok(())
    }

    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        let range = self.range(address, length)?;

        change(&mut self.bytes[range]);
        Ok(())
    }
}

/// Runs a read-modify-write as a compare-and-swap loop over the memory operand: the
/// instruction works on a copy, which replaces the original only if that did not change.
fn locked(insn: &Insn<'_>, state: &mut State<'_>, at: usize) -> Result<(), Fault> {
    let (address, length) = {
        let initial = state.gpr;
        let mut run = Run {
            insn,
            state: &mut *state,
            shape: insn.shape(),
            initial,
        };

        let reaches_past = matches!(insn.instruction.sem(), Sem::Core(Op::Bt(_)))
            && matches!(run.operand(1), Operand::Gpr(_));
        let address = if reaches_past {
            general::bit_address(&mut run)?
        } else {
            run.address_of(at)
        };

        (address, run.width(at))
    };

    loop {
        let mut copy = Copied {
            address,
            bytes: [0; 16],
            length,
        };

        state.memory.load(address, &mut copy.bytes[..length])?;

        let before = copy.bytes;
        let mut attempt = State {
            gpr: state.gpr,
            vector: state.vector,
            mmx: state.mmx,
            mask: state.mask,
            flags: state.flags,
            mxcsr: state.mxcsr,
            memory: &mut copy,
        };

        plain(insn, &mut attempt)?;

        let registers = (attempt.gpr, attempt.flags);
        let mut unchanged = false;

        state.memory.update(address, length, &mut |current| {
            unchanged = current == &before[..length];

            if unchanged {
                current.copy_from_slice(&copy.bytes[..length]);
            }
        })?;

        if unchanged {
            (state.gpr, state.flags) = registers;
            return Ok(());
        }
    }
}

fn plain(insn: &Insn<'_>, state: &mut State<'_>) -> Result<(), Fault> {
    let shape = insn.shape();
    let initial = state.gpr;
    let mut run = Run {
        insn,
        state,
        shape,
        initial,
    };

    match insn.instruction.sem() {
        Sem::Core(op) => general::core(&mut run, op),
        Sem::Scalar(op) => general::scalar(&mut run, op),
        Sem::Mask(op, ty) => mask::run(&mut run, op, ty),
        Sem::Vector(op) => vector::run(&mut run, op),
    }
}

pub use general::flags;
