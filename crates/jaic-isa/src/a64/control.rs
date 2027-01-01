//! Branches, hints, barriers and system moves, as the code generator emits them. The register and
//! offset fields are zero.
use super::table as codes;

pub const B: u32 = codes::B_ONLY_BRANCH_IMM.bits;
pub const BL: u32 = codes::BL_ONLY_BRANCH_IMM.bits;
/// `b.cond`: the condition is at bit 0.
pub const B_COND: u32 = codes::B_ONLY_CONDBRANCH.bits;
/// `cbz` and `cbnz` of a `w` register; bit 31 makes it an `x` one.
pub const CBZ: u32 = codes::CBZ_32_COMPBRANCH.bits;
pub const CBNZ: u32 = codes::CBNZ_32_COMPBRANCH.bits;
pub const TBZ: u32 = codes::TBZ_ONLY_TESTBRANCH.bits;
pub const TBNZ: u32 = codes::TBNZ_ONLY_TESTBRANCH.bits;
pub const BR: u32 = codes::BR_64_BRANCH_REG.bits;
pub const BLR: u32 = codes::BLR_64_BRANCH_REG.bits;
/// `ret`, which returns to `x30`.
pub const RET: u32 = codes::RET_64R_BRANCH_REG.bits | (30 << 5);
/// `brk #imm`: the immediate is at bit 5.
pub const BRK: u32 = codes::BRK_EX_EXCEPTION.bits;
pub const NOP: u32 = codes::NOP_HI_HINTS.bits;
pub const YIELD: u32 = codes::YIELD_HI_HINTS.bits;
/// `isb sy`.
pub const ISB: u32 = codes::ISB_BI_BARRIERS.bits | (0b1111 << 8);
/// `mrs x, cntvct_el0`, the virtual counter.
pub const MRS_CNTVCT: u32 = codes::MRS_RS_SYSTEMMOVE.bits | 0x000b_e040;

/// A `dmb` option.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Barrier {
    /// `ish`: loads and stores.
    Ish,
    /// `ishld`: loads.
    IshLd,
    /// `ishst`: stores.
    IshSt,
}

impl Barrier {
    /// `dmb` with this option.
    #[must_use]
    pub const fn word(self) -> u32 {
        let option = match self {
            Self::Ish => 0b1011,
            Self::IshLd => 0b1001,
            Self::IshSt => 0b1010,
        };

        codes::DMB_BO_BARRIERS.bits | (option << 8)
    }
}
