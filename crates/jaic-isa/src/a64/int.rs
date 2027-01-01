//! The integer instructions the code generator also emits: arithmetic, logic, compares, moves,
//! shifts, bit operations and conditional selects. Each names its generated encodings once; the
//! encoder and printer of `jaic-asm` take their bits and names from here. The getters are
//! `const` and inlined, so an instruction chosen by a constant costs nothing to look up.
//!
//! Operand fields are where the manual puts them for each group: `Rd` at bit 0, `Rn` at 5, `Rm`
//! at 16 and `Ra` at 10.
use super::Code;
use super::table as codes;

/// A general register as 32 or 64 bits (`w` or `x`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IntSize {
    W,
    X,
}

impl IntSize {
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            IntSize::W => 32,
            IntSize::X => 64,
        }
    }
}

/// An instruction's encodings for 32-bit and for 64-bit registers.
#[derive(Clone, Copy, Debug)]
pub struct ByWidth {
    pub w: Code,
    pub x: Code,
}

impl ByWidth {
    #[inline]
    #[must_use]
    pub const fn of(self, size: IntSize) -> Code {
        match size {
            IntSize::W => self.w,
            IntSize::X => self.x,
        }
    }
}

const fn by(w: Code, x: Code) -> ByWidth {
    ByWidth {
        w,
        x,
    }
}

/// `add` and `sub`, with and without setting the flags.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AddSubOp {
    Add,
    Adds,
    Sub,
    Subs,
}

impl AddSubOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["add", "adds", "sub", "subs"][self as usize]
    }

    #[must_use]
    pub const fn sets_flags(self) -> bool {
        matches!(self, Self::Adds | Self::Subs)
    }

    /// The operation that gives the same result for the negated operand.
    #[must_use]
    pub const fn negated(self) -> AddSubOp {
        match self {
            Self::Add => Self::Sub,
            Self::Adds => Self::Subs,
            Self::Sub => Self::Add,
            Self::Subs => Self::Adds,
        }
    }

    /// `d, n, m` with `m` shifted left.
    #[inline]
    #[must_use]
    pub const fn shifted(self, size: IntSize) -> Code {
        match self {
            Self::Add => by(codes::ADD_32_ADDSUB_SHIFT, codes::ADD_64_ADDSUB_SHIFT),
            Self::Adds => by(codes::ADDS_32_ADDSUB_SHIFT, codes::ADDS_64_ADDSUB_SHIFT),
            Self::Sub => by(codes::SUB_32_ADDSUB_SHIFT, codes::SUB_64_ADDSUB_SHIFT),
            Self::Subs => by(codes::SUBS_32_ADDSUB_SHIFT, codes::SUBS_64_ADDSUB_SHIFT),
        }
        .of(size)
    }

    /// `d, n, imm12`, the immediate optionally times 4096.
    #[inline]
    #[must_use]
    pub const fn immediate(self, size: IntSize) -> Code {
        match self {
            Self::Add => by(codes::ADD_32_ADDSUB_IMM, codes::ADD_64_ADDSUB_IMM),
            Self::Adds => by(codes::ADDS_32S_ADDSUB_IMM, codes::ADDS_64S_ADDSUB_IMM),
            Self::Sub => by(codes::SUB_32_ADDSUB_IMM, codes::SUB_64_ADDSUB_IMM),
            Self::Subs => by(codes::SUBS_32S_ADDSUB_IMM, codes::SUBS_64S_ADDSUB_IMM),
        }
        .of(size)
    }

    /// `d, n, m` with `m` extended: the form that reads and writes `sp`.
    #[inline]
    #[must_use]
    pub const fn extended(self, size: IntSize) -> Code {
        match self {
            Self::Add => by(codes::ADD_32_ADDSUB_EXT, codes::ADD_64_ADDSUB_EXT),
            Self::Adds => by(codes::ADDS_32S_ADDSUB_EXT, codes::ADDS_64S_ADDSUB_EXT),
            Self::Sub => by(codes::SUB_32_ADDSUB_EXT, codes::SUB_64_ADDSUB_EXT),
            Self::Subs => by(codes::SUBS_32S_ADDSUB_EXT, codes::SUBS_64S_ADDSUB_EXT),
        }
        .of(size)
    }
}

/// The bitwise operations of two registers.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LogicOp {
    And,
    Orr,
    Eor,
    Ands,
    Bic,
    Orn,
    Eon,
    Bics,
}

impl LogicOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["and", "orr", "eor", "ands", "bic", "orn", "eon", "bics"][self as usize]
    }

    /// `d, n, m`.
    #[inline]
    #[must_use]
    pub const fn shifted(self, size: IntSize) -> Code {
        match self {
            Self::And => by(codes::AND_32_LOG_SHIFT, codes::AND_64_LOG_SHIFT),
            Self::Orr => by(codes::ORR_32_LOG_SHIFT, codes::ORR_64_LOG_SHIFT),
            Self::Eor => by(codes::EOR_32_LOG_SHIFT, codes::EOR_64_LOG_SHIFT),
            Self::Ands => by(codes::ANDS_32_LOG_SHIFT, codes::ANDS_64_LOG_SHIFT),
            Self::Bic => by(codes::BIC_32_LOG_SHIFT, codes::BIC_64_LOG_SHIFT),
            Self::Orn => by(codes::ORN_32_LOG_SHIFT, codes::ORN_64_LOG_SHIFT),
            Self::Eon => by(codes::EON_32_LOG_SHIFT, codes::EON_64_LOG_SHIFT),
            Self::Bics => by(codes::BICS_32_LOG_SHIFT, codes::BICS_64_LOG_SHIFT),
        }
        .of(size)
    }
}

/// The bitwise operations that have a bitmask-immediate form (`bic` and the others do not).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BitmaskOp {
    And,
    Orr,
    Eor,
    Ands,
}

impl BitmaskOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["and", "orr", "eor", "ands"][self as usize]
    }

    /// `d, n, imm`.
    #[inline]
    #[must_use]
    pub const fn immediate(self, size: IntSize) -> Code {
        match self {
            Self::And => by(codes::AND_32_LOG_IMM, codes::AND_64_LOG_IMM),
            Self::Orr => by(codes::ORR_32_LOG_IMM, codes::ORR_64_LOG_IMM),
            Self::Eor => by(codes::EOR_32_LOG_IMM, codes::EOR_64_LOG_IMM),
            Self::Ands => by(codes::ANDS_32S_LOG_IMM, codes::ANDS_64S_LOG_IMM),
        }
        .of(size)
    }
}

/// The moves of 16 bits of a constant: with zeros, inverted, or keeping the rest.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MovOp {
    Z,
    N,
    K,
}

impl MovOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["movz", "movn", "movk"][self as usize]
    }

    #[inline]
    #[must_use]
    pub const fn code(self, size: IntSize) -> Code {
        match self {
            Self::Z => by(codes::MOVZ_32_MOVEWIDE, codes::MOVZ_64_MOVEWIDE),
            Self::N => by(codes::MOVN_32_MOVEWIDE, codes::MOVN_64_MOVEWIDE),
            Self::K => by(codes::MOVK_32_MOVEWIDE, codes::MOVK_64_MOVEWIDE),
        }
        .of(size)
    }
}

/// Shifts and rotates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ShiftOp {
    Lsl,
    Lsr,
    Asr,
    Ror,
}

impl ShiftOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["lsl", "lsr", "asr", "ror"][self as usize]
    }

    /// `d, n, m`: by the low bits of a register (`lslv` and its relatives). By a constant these
    /// are aliases of [`UBFM`], [`SBFM`] and [`EXTR`].
    #[inline]
    #[must_use]
    pub const fn register(self, size: IntSize) -> Code {
        match self {
            Self::Lsl => by(codes::LSLV_32_DP_2SRC, codes::LSLV_64_DP_2SRC),
            Self::Lsr => by(codes::LSRV_32_DP_2SRC, codes::LSRV_64_DP_2SRC),
            Self::Asr => by(codes::ASRV_32_DP_2SRC, codes::ASRV_64_DP_2SRC),
            Self::Ror => by(codes::RORV_32_DP_2SRC, codes::RORV_64_DP_2SRC),
        }
        .of(size)
    }
}

/// The one-operand bit operations.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BitOp {
    Rbit,
    Rev16,
    /// Reverses all the bytes of the register.
    Rev,
    Clz,
}

impl BitOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["rbit", "rev16", "rev", "clz"][self as usize]
    }

    /// `d, n`.
    #[inline]
    #[must_use]
    pub const fn code(self, size: IntSize) -> Code {
        match self {
            Self::Rbit => by(codes::RBIT_32_DP_1SRC, codes::RBIT_64_DP_1SRC),
            Self::Rev16 => by(codes::REV16_32_DP_1SRC, codes::REV16_64_DP_1SRC),
            Self::Rev => by(codes::REV_32_DP_1SRC, codes::REV_64_DP_1SRC),
            Self::Clz => by(codes::CLZ_32_DP_1SRC, codes::CLZ_64_DP_1SRC),
        }
        .of(size)
    }
}

pub const SDIV: ByWidth = by(codes::SDIV_32_DP_2SRC, codes::SDIV_64_DP_2SRC);
pub const UDIV: ByWidth = by(codes::UDIV_32_DP_2SRC, codes::UDIV_64_DP_2SRC);
/// `d, n, m, a`: `a + n * m`.
pub const MADD: ByWidth = by(codes::MADD_32A_DP_3SRC, codes::MADD_64A_DP_3SRC);
/// `d, n, m, a`: `a - n * m`.
pub const MSUB: ByWidth = by(codes::MSUB_32A_DP_3SRC, codes::MSUB_64A_DP_3SRC);
/// The high 64 bits of a signed product.
pub const SMULH: Code = codes::SMULH_64_DP_3SRC;
pub const UMULH: Code = codes::UMULH_64_DP_3SRC;
/// `d, n, immr, imms`.
pub const UBFM: ByWidth = by(codes::UBFM_32M_BITFIELD, codes::UBFM_64M_BITFIELD);
pub const SBFM: ByWidth = by(codes::SBFM_32M_BITFIELD, codes::SBFM_64M_BITFIELD);
/// `d, n, m, lsb`.
pub const EXTR: ByWidth = by(codes::EXTR_32_EXTRACT, codes::EXTR_64_EXTRACT);
/// `d, n, m, cond`: `n` if the condition holds, else `m`.
pub const CSEL: ByWidth = by(codes::CSEL_32_CONDSEL, codes::CSEL_64_CONDSEL);
/// As [`CSEL`], but `m + 1`.
pub const CSINC: ByWidth = by(codes::CSINC_32_CONDSEL, codes::CSINC_64_CONDSEL);

/// A condition code, in hardware order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cond {
    Eq,
    Ne,
    /// Carry set (unsigned higher or same).
    Hs,
    /// Carry clear (unsigned lower).
    Lo,
    Mi,
    Pl,
    Vs,
    Vc,
    Hi,
    Ls,
    Ge,
    Lt,
    Gt,
    Le,
    Al,
    Nv,
}

impl Cond {
    pub const ALL: [Cond; 16] = {
        use Cond::{Al, Eq, Ge, Gt, Hi, Hs, Le, Lo, Ls, Lt, Mi, Ne, Nv, Pl, Vc, Vs};

        [
            Eq, Ne, Hs, Lo, Mi, Pl, Vs, Vc, Hi, Ls, Ge, Lt, Gt, Le, Al, Nv,
        ]
    };

    /// The condition that holds when this one does not (not for `Al` and `Nv`).
    #[must_use]
    pub const fn negate(self) -> Cond {
        Cond::ALL[(self as usize) ^ 1]
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        [
            "eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le",
            "al", "nv",
        ][self as usize]
    }

    /// The condition `name` spells; `cs` and `cc` are `hs` and `lo`.
    #[must_use]
    pub fn named(name: &str) -> Option<Cond> {
        let name = match name {
            "cs" => "hs",
            "cc" => "lo",
            other => other,
        };

        Cond::ALL.into_iter().find(|c| c.name() == name)
    }
}
