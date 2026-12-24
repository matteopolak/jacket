//! One instruction with its operands.
use super::{Enc, Instruction};

/// A `.size` suffix: a register width, a scalar width, or an arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    X,
    W,
    B,
    H,
    S,
    D,
    Q,
    V8B,
    V16B,
    V4H,
    V8H,
    V2S,
    V4S,
    V1D,
    V2D,
}

impl Size {
    /// Every size, in the order of their bits in [`Sizes`].
    pub const ALL: [Size; 15] = [
        Size::X,
        Size::W,
        Size::B,
        Size::H,
        Size::S,
        Size::D,
        Size::Q,
        Size::V8B,
        Size::V16B,
        Size::V4H,
        Size::V8H,
        Size::V2S,
        Size::V4S,
        Size::V1D,
        Size::V2D,
    ];

    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Size::X => "x",
            Size::W => "w",
            Size::B => "b",
            Size::H => "h",
            Size::S => "s",
            Size::D => "d",
            Size::Q => "q",
            Size::V8B => "8b",
            Size::V16B => "16b",
            Size::V4H => "4h",
            Size::V8H => "8h",
            Size::V2S => "2s",
            Size::V4S => "4s",
            Size::V1D => "1d",
            Size::V2D => "2d",
        }
    }

    /// The bytes of one element, or of the register.
    #[must_use]
    pub const fn element(self) -> usize {
        match self {
            Size::B | Size::V8B | Size::V16B => 1,
            Size::H | Size::V4H | Size::V8H => 2,
            Size::W | Size::S | Size::V2S | Size::V4S => 4,
            Size::X | Size::D | Size::V1D | Size::V2D => 8,
            Size::Q => 16,
        }
    }

    /// The bytes the whole of it covers.
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Size::V8B | Size::V4H | Size::V2S | Size::V1D => 8,
            Size::V16B | Size::V8H | Size::V4S | Size::V2D => 16,
            _ => self.element(),
        }
    }

    #[must_use]
    pub const fn is_arrangement(self) -> bool {
        matches!(
            self,
            Size::V8B
                | Size::V16B
                | Size::V4H
                | Size::V8H
                | Size::V2S
                | Size::V4S
                | Size::V1D
                | Size::V2D
        )
    }
}

/// A set of [`Size`]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes(pub u16);

impl Sizes {
    #[must_use]
    pub const fn of(sizes: &[Size]) -> Sizes {
        let mut bits = 0;
        let mut i = 0;

        while i < sizes.len() {
            bits |= 1 << sizes[i] as u16;
            i += 1;
        }

        Sizes(bits)
    }

    #[must_use]
    pub const fn has(self, size: Size) -> bool {
        self.0 >> size as u16 & 1 != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Size> {
        Size::ALL.into_iter().filter(move |&s| self.has(s))
    }
}

/// A memory operand. `index` is a register and how far it is shifted left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub base: u8,
    pub index: Option<(u8, u8)>,
    pub offset: i32,
}

/// One operand. Register 31 is the zero register, which only aliases name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    Gpr(u8),
    Vec(u8),
    Imm(i64),
    Mem(Memory),
    /// `lsl 3` and the like: 0 `lsl`, 1 `lsr`, 2 `asr`, 3 `ror`.
    Shift(u8, u8),
    /// A condition code, 0 (`eq`) to 15.
    Cond(u8),
}

/// An instruction with its operands, ready to encode or to run.
#[derive(Clone, Copy, Debug)]
pub struct Insn<'a> {
    pub instruction: &'static Instruction,
    pub enc: &'static Enc,
    pub operands: &'a [Operand],
    pub size: Size,
}
