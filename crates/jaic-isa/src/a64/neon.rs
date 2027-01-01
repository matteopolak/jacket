//! The Advanced SIMD instructions the code generator emits, on 128-bit registers. `Rd` is at bit
//! 0, `Rn` at 5 and `Rm` at 16.
use super::Code;
use super::table as codes;

/// `dst = a op b`, lane by lane.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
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

impl Neon {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
            Self::SMin => "smin",
            Self::UMin => "umin",
            Self::SMax => "smax",
            Self::UMax => "umax",
            Self::CmEq => "cmeq",
            Self::CmGt => "cmgt",
            Self::CmGe => "cmge",
            Self::CmHi => "cmhi",
            Self::CmHs => "cmhs",
            Self::And => "and",
            Self::Orr => "orr",
            Self::Eor => "eor",
            Self::Bsl => "bsl",
            Self::Addp => "addp",
            Self::FAdd => "fadd",
            Self::FSub => "fsub",
            Self::FMul => "fmul",
            Self::FCmEq => "fcmeq",
            Self::FCmGt => "fcmgt",
            Self::FCmGe => "fcmge",
        }
    }

    #[must_use]
    pub const fn code(self) -> Code {
        match self {
            Self::Add => codes::ADD_ASIMDSAME_ONLY,
            Self::Sub => codes::SUB_ASIMDSAME_ONLY,
            Self::Mul => codes::MUL_ASIMDSAME_ONLY,
            Self::SMin => codes::SMIN_ASIMDSAME_ONLY,
            Self::UMin => codes::UMIN_ASIMDSAME_ONLY,
            Self::SMax => codes::SMAX_ASIMDSAME_ONLY,
            Self::UMax => codes::UMAX_ASIMDSAME_ONLY,
            Self::CmEq => codes::CMEQ_ASIMDSAME_ONLY,
            Self::CmGt => codes::CMGT_ASIMDSAME_ONLY,
            Self::CmGe => codes::CMGE_ASIMDSAME_ONLY,
            Self::CmHi => codes::CMHI_ASIMDSAME_ONLY,
            Self::CmHs => codes::CMHS_ASIMDSAME_ONLY,
            Self::And => codes::AND_ASIMDSAME_ONLY,
            Self::Orr => codes::ORR_ASIMDSAME_ONLY,
            Self::Eor => codes::EOR_ASIMDSAME_ONLY,
            Self::Bsl => codes::BSL_ASIMDSAME_ONLY,
            Self::Addp => codes::ADDP_ASIMDSAME_ONLY,
            Self::FAdd => codes::FADD_ASIMDSAME_ONLY,
            Self::FSub => codes::FSUB_ASIMDSAME_ONLY,
            Self::FMul => codes::FMUL_ASIMDSAME_ONLY,
            Self::FCmEq => codes::FCMEQ_ASIMDSAME_ONLY,
            Self::FCmGt => codes::FCMGT_ASIMDSAME_ONLY,
            Self::FCmGe => codes::FCMGE_ASIMDSAME_ONLY,
        }
    }

    /// Whether it works on the bits, whatever the lanes are.
    #[must_use]
    pub const fn is_bitwise(self) -> bool {
        matches!(self, Self::And | Self::Orr | Self::Eor | Self::Bsl)
    }

    /// The instruction on 16 bytes in lanes of `lane` bytes, with every register field zero.
    #[inline]
    #[must_use]
    pub const fn word(self, lane: u8) -> u32 {
        // A bitwise operation's size field is part of which it is; a float's is the precision.
        let size = match self {
            Self::And | Self::Orr | Self::Eor | Self::Bsl => 0,
            Self::FAdd | Self::FSub | Self::FMul | Self::FCmEq | Self::FCmGt | Self::FCmGe => {
                (lane == 8) as u32
            }
            _ => lane.trailing_zeros(),
        };

        self.code().bits | FULL | (size << 22)
    }
}

/// `Q`: all 128 bits of the registers.
const FULL: u32 = 1 << 30;

/// The 5-bit field naming a lane of `lane` bytes, and which: `size:index` above the marking bit.
const fn element(lane: u8, index: u8) -> u32 {
    (((index as u32) << (lane.trailing_zeros() + 1)) | lane as u32) << 16
}

/// `cnt d.8b, n.8b`: the set bits of each byte.
pub const CNT_8B: u32 = codes::CNT_ASIMDMISC_R.bits;
/// `addv b, n.8b`: the sum of the bytes.
pub const ADDV_8B: u32 = codes::ADDV_ASIMDALL_ONLY.bits;
/// `mvn d.16b, n.16b`.
pub const NOT: u32 = codes::NOT_ASIMDMISC_R.bits | FULL;
/// `tbl d.16b, {n.16b}, m.16b`.
pub const TBL: u32 = codes::TBL_ASIMDTBL_L1_1.bits | FULL;
/// `sshr d.16b, n.16b, #7`: each byte all ones or zeros by its sign.
pub const SIGN_BYTES: u32 = codes::SSHR_ASIMDSHF_R.bits | FULL | (0b000_1001 << 16);

/// `dup d, wn` or `xn`: a general register in every lane.
#[must_use]
pub const fn dup_from_gpr(lane: u8) -> u32 {
    codes::DUP_ASIMDINS_DR_R.bits | FULL | element(lane, 0)
}

/// `dup d, n[0]`: lane 0 in every lane.
#[must_use]
pub const fn dup_lane(lane: u8) -> u32 {
    codes::DUP_ASIMDINS_DV_V.bits | FULL | element(lane, 0)
}

/// `mov xd, n.d[index]`.
#[must_use]
pub const fn umov_d(index: u8) -> u32 {
    codes::UMOV_ASIMDINS_X_X.bits | element(8, index)
}

/// `mov d.d[index], xn`.
#[must_use]
pub const fn ins_d(index: u8) -> u32 {
    codes::INS_ASIMDINS_IR_R.bits | element(8, index)
}
