//! The Advanced SIMD operations on two 128-bit registers that the lowering uses.

/// `dst = a op b`, lane by lane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Neon {
    Add,
    Sub,
    /// Lanes of 1, 2 or 4 bytes.
    Mul,
    /// Lanes of 1, 2 or 4 bytes, as the other minima and maxima.
    SMin,
    UMin,
    SMax,
    UMax,
    /// Comparisons give lanes of all ones or zeros.
    CmEq,
    CmGt,
    CmGe,
    /// Unsigned `>`.
    CmHi,
    /// Unsigned `>=`.
    CmHs,
    /// Bitwise, on any lane size, as `Orr`, `Eor` and `Bsl`.
    And,
    Orr,
    Eor,
    /// `dst` picks its bits from `a` where it has ones and from `b` where it has zeros.
    Bsl,
    /// Sums of adjacent lanes, `a`'s in the low half of `dst` and `b`'s in the high one.
    Addp,
    /// Lanes of 4 or 8 bytes, as every float operation.
    FAdd,
    FSub,
    FMul,
    FCmEq,
    FCmGt,
    FCmGe,
}

/// The arrangement of 16 bytes in lanes of `lane` bytes.
pub(super) fn arrangement(lane: u8) -> &'static str {
    ["16b", "8h", "4s", "2d"][lane.trailing_zeros() as usize]
}

/// The name of one lane of `lane` bytes.
pub(super) fn element(lane: u8) -> &'static str {
    ["b", "h", "s", "d"][lane.trailing_zeros() as usize]
}

impl Neon {
    pub fn name(self) -> &'static str {
        match self {
            Neon::Add => "add",
            Neon::Sub => "sub",
            Neon::Mul => "mul",
            Neon::SMin => "smin",
            Neon::UMin => "umin",
            Neon::SMax => "smax",
            Neon::UMax => "umax",
            Neon::CmEq => "cmeq",
            Neon::CmGt => "cmgt",
            Neon::CmGe => "cmge",
            Neon::CmHi => "cmhi",
            Neon::CmHs => "cmhs",
            Neon::And => "and",
            Neon::Orr => "orr",
            Neon::Eor => "eor",
            Neon::Bsl => "bsl",
            Neon::Addp => "addp",
            Neon::FAdd => "fadd",
            Neon::FSub => "fsub",
            Neon::FMul => "fmul",
            Neon::FCmEq => "fcmeq",
            Neon::FCmGt => "fcmgt",
            Neon::FCmGe => "fcmge",
        }
    }

    fn is_bitwise(self) -> bool {
        matches!(self, Neon::And | Neon::Orr | Neon::Eor | Neon::Bsl)
    }

    fn is_float(self) -> bool {
        matches!(
            self,
            Neon::FAdd | Neon::FSub | Neon::FMul | Neon::FCmEq | Neon::FCmGt | Neon::FCmGe
        )
    }

    /// The arrangement its operands are written with for lanes of `lane` bytes.
    pub(super) fn arrangement(self, lane: u8) -> &'static str {
        if self.is_bitwise() {
            "16b"
        } else {
            arrangement(lane)
        }
    }

    /// The instruction on lanes of `lane` bytes with every register field zero.
    pub(super) fn word(self, lane: u8) -> u32 {
        // The U bit, the size field where the operation fixes it, and the opcode.
        let (u, size, opcode) = match self {
            Neon::Add => (0, None, 0b10000),
            Neon::Sub => (1, None, 0b10000),
            Neon::Mul => (0, None, 0b10011),
            Neon::SMax => (0, None, 0b01100),
            Neon::UMax => (1, None, 0b01100),
            Neon::SMin => (0, None, 0b01101),
            Neon::UMin => (1, None, 0b01101),
            Neon::CmEq => (1, None, 0b10001),
            Neon::CmGt => (0, None, 0b00110),
            Neon::CmHi => (1, None, 0b00110),
            Neon::CmGe => (0, None, 0b00111),
            Neon::CmHs => (1, None, 0b00111),
            Neon::And => (0, Some(0b00), 0b00011),
            Neon::Orr => (0, Some(0b10), 0b00011),
            Neon::Eor => (1, Some(0b00), 0b00011),
            Neon::Bsl => (1, Some(0b01), 0b00011),
            Neon::Addp => (0, None, 0b10111),
            // For floats the size field's low bit is the precision and its high bit is part of
            // the opcode.
            Neon::FAdd => (0, Some(0b00), 0b11010),
            Neon::FSub => (0, Some(0b10), 0b11010),
            Neon::FMul => (1, Some(0b00), 0b11011),
            Neon::FCmEq => (0, Some(0b00), 0b11100),
            Neon::FCmGe => (1, Some(0b00), 0b11100),
            Neon::FCmGt => (1, Some(0b10), 0b11100),
        };
        let lanes = lane.trailing_zeros();
        let size = match size {
            Some(size) if self.is_float() => size | u32::from(lane == 8),
            Some(size) => size,
            None => lanes,
        };

        0x4e20_0400 | (u << 29) | (size << 22) | (opcode << 11)
    }
}
