//! One instruction with its operands: what the encoder writes and the evaluator runs.
use super::row::Enc;
use super::{Arg, Instruction, operands};

/// A memory operand: `base + index * scale + disp`, or `rip + disp`. The index of a gather is a
/// vector register.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Address {
    pub base: Option<u8>,
    pub index: Option<(u8, u8)>,
    pub disp: i32,
    /// Relative to the instruction pointer, with no base or index.
    pub rip: bool,
}

impl Address {
    /// `[rip + disp]`. An encoder writes `disp` as it stands: it is relative to the end of the
    /// instruction there, and whoever writes a relocation for it accounts for the distance.
    #[must_use]
    pub fn relative(disp: i32) -> Self {
        Address {
            disp,
            rip: true,
            ..Address::default()
        }
    }
}

/// An operand, with its register by hardware number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operand {
    Gpr(u8),
    Vec(u8),
    Mask(u8),
    Mem(Address),
    Imm(i64),
}

/// An encoding's operands at a size.
#[derive(Clone, Copy, Debug)]
pub struct Insn<'a> {
    pub instruction: &'a Instruction,
    pub enc: &'a Enc,
    /// Every operand the encoding's shape names, implicit `cl` and counts of one included.
    pub operands: &'a [Operand],
    /// The general-purpose operand size in bytes.
    pub size: u16,
    /// The vector length in bytes; 8 for the MMX form.
    pub length: u16,
    /// The write mask register, and whether unmasked lanes are zeroed.
    pub mask: Option<(u8, bool)>,
    /// The memory operand is one element, repeated to the vector length (`{1to16}`).
    pub broadcast: bool,
    /// An embedded rounding mode as `MXCSR` numbers them (`!n`, `!d`, `!u`, `!z`): 0 to
    /// nearest, 1 down, 2 up, 3 toward zero. It implies that exceptions are suppressed.
    pub round: Option<u8>,
}

impl Insn<'_> {
    /// The encoding's shape, one [`Arg`] per operand.
    #[must_use]
    pub fn shape(&self) -> Vec<Arg> {
        operands(self.instruction.sem(), self.enc)
    }
}
