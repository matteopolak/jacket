//! Loads, stores and addresses, as the code generator emits them. A load or store of one
//! register has five addressing forms, which [`Access`] holds together.
use super::Code;
use super::int::IntSize;
use super::table as codes;

/// The bytes a load or store of one register moves.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Width {
    B1,
    B2,
    B4,
    B8,
    /// A whole vector register.
    B16,
}

impl Width {
    /// The width in bytes.
    #[must_use]
    pub const fn bytes(self) -> u32 {
        1 << self as u32
    }
}

/// The loads and stores of atomic accesses: the byte forms, with the size in bits 30 and 31.
/// `Rt` is at bit 0, `Rn` at 5, and the status register of a store-exclusive at 16.
pub const LDXR: Code = codes::LDXRB_LR32_LDSTEXCLR;
pub const LDAXR: Code = codes::LDAXRB_LR32_LDSTEXCLR;
pub const STXR: Code = codes::STXRB_SR32_LDSTEXCLR;
pub const STLXR: Code = codes::STLXRB_SR32_LDSTEXCLR;
pub const LDAR: Code = codes::LDARB_LR32_LDSTORD;
pub const STLR: Code = codes::STLRB_SL32_LDSTORD;

/// One register loaded or stored, in each way its address is written.
#[derive(Clone, Copy, Debug)]
pub struct Access {
    pub name: &'static str,
    /// log2 of the bytes moved: what the scaled offset and the shifted index are multiples of.
    pub scale: u8,
    /// `[n, #imm]`: 12 bits, unsigned, in units of the access.
    pub scaled: Code,
    /// `[n, #imm]`: 9 bits, signed, in bytes.
    pub unscaled: Code,
    /// `[n, #imm]!`: as `unscaled`, and `n` keeps the address.
    pub pre: Code,
    /// `[n], #imm`: at `n`, which then moves by `imm`.
    pub post: Code,
    /// `[n, m, lsl #s]`: `m` is in bits 16 to 20, and bit 12 says it is shifted by `scale`.
    pub register: Code,
}

const fn access(name: &'static str, scale: u8, forms: [Code; 5]) -> Access {
    let [scaled, unscaled, pre, post, register] = forms;

    Access {
        name,
        scale,
        scaled,
        unscaled,
        pre,
        post,
        register,
    }
}

/// Two registers loaded or stored next to each other, the offset 7 bits signed in registers.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub name: &'static str,
    pub scale: u8,
    pub offset: Code,
    pub pre: Code,
    pub post: Code,
}

const fn pair(name: &'static str, scale: u8, forms: [Code; 3]) -> Pair {
    let [offset, pre, post] = forms;

    Pair {
        name,
        scale,
        offset,
        pre,
        post,
    }
}

pub const LDRB: Access = access(
    "ldrb",
    0,
    [
        codes::LDRB_32_LDST_POS,
        codes::LDURB_32_LDST_UNSCALED,
        codes::LDRB_32_LDST_IMMPRE,
        codes::LDRB_32_LDST_IMMPOST,
        codes::LDRB_32BL_LDST_REGOFF,
    ],
);

pub const LDRH: Access = access(
    "ldrh",
    1,
    [
        codes::LDRH_32_LDST_POS,
        codes::LDURH_32_LDST_UNSCALED,
        codes::LDRH_32_LDST_IMMPRE,
        codes::LDRH_32_LDST_IMMPOST,
        codes::LDRH_32_LDST_REGOFF,
    ],
);

pub const LDR_W: Access = access(
    "ldr",
    2,
    [
        codes::LDR_32_LDST_POS,
        codes::LDUR_32_LDST_UNSCALED,
        codes::LDR_32_LDST_IMMPRE,
        codes::LDR_32_LDST_IMMPOST,
        codes::LDR_32_LDST_REGOFF,
    ],
);

pub const LDR_X: Access = access(
    "ldr",
    3,
    [
        codes::LDR_64_LDST_POS,
        codes::LDUR_64_LDST_UNSCALED,
        codes::LDR_64_LDST_IMMPRE,
        codes::LDR_64_LDST_IMMPOST,
        codes::LDR_64_LDST_REGOFF,
    ],
);

pub const STRB: Access = access(
    "strb",
    0,
    [
        codes::STRB_32_LDST_POS,
        codes::STURB_32_LDST_UNSCALED,
        codes::STRB_32_LDST_IMMPRE,
        codes::STRB_32_LDST_IMMPOST,
        codes::STRB_32BL_LDST_REGOFF,
    ],
);

pub const STRH: Access = access(
    "strh",
    1,
    [
        codes::STRH_32_LDST_POS,
        codes::STURH_32_LDST_UNSCALED,
        codes::STRH_32_LDST_IMMPRE,
        codes::STRH_32_LDST_IMMPOST,
        codes::STRH_32_LDST_REGOFF,
    ],
);

pub const STR_W: Access = access(
    "str",
    2,
    [
        codes::STR_32_LDST_POS,
        codes::STUR_32_LDST_UNSCALED,
        codes::STR_32_LDST_IMMPRE,
        codes::STR_32_LDST_IMMPOST,
        codes::STR_32_LDST_REGOFF,
    ],
);

pub const STR_X: Access = access(
    "str",
    3,
    [
        codes::STR_64_LDST_POS,
        codes::STUR_64_LDST_UNSCALED,
        codes::STR_64_LDST_IMMPRE,
        codes::STR_64_LDST_IMMPOST,
        codes::STR_64_LDST_REGOFF,
    ],
);

pub const LDRSB_W: Access = access(
    "ldrsb",
    0,
    [
        codes::LDRSB_32_LDST_POS,
        codes::LDURSB_32_LDST_UNSCALED,
        codes::LDRSB_32_LDST_IMMPRE,
        codes::LDRSB_32_LDST_IMMPOST,
        codes::LDRSB_32BL_LDST_REGOFF,
    ],
);

pub const LDRSB_X: Access = access(
    "ldrsb",
    0,
    [
        codes::LDRSB_64_LDST_POS,
        codes::LDURSB_64_LDST_UNSCALED,
        codes::LDRSB_64_LDST_IMMPRE,
        codes::LDRSB_64_LDST_IMMPOST,
        codes::LDRSB_64BL_LDST_REGOFF,
    ],
);

pub const LDRSH_W: Access = access(
    "ldrsh",
    1,
    [
        codes::LDRSH_32_LDST_POS,
        codes::LDURSH_32_LDST_UNSCALED,
        codes::LDRSH_32_LDST_IMMPRE,
        codes::LDRSH_32_LDST_IMMPOST,
        codes::LDRSH_32_LDST_REGOFF,
    ],
);

pub const LDRSH_X: Access = access(
    "ldrsh",
    1,
    [
        codes::LDRSH_64_LDST_POS,
        codes::LDURSH_64_LDST_UNSCALED,
        codes::LDRSH_64_LDST_IMMPRE,
        codes::LDRSH_64_LDST_IMMPOST,
        codes::LDRSH_64_LDST_REGOFF,
    ],
);

pub const LDRSW: Access = access(
    "ldrsw",
    2,
    [
        codes::LDRSW_64_LDST_POS,
        codes::LDURSW_64_LDST_UNSCALED,
        codes::LDRSW_64_LDST_IMMPRE,
        codes::LDRSW_64_LDST_IMMPOST,
        codes::LDRSW_64_LDST_REGOFF,
    ],
);

pub const LDR_B: Access = access(
    "ldr",
    0,
    [
        codes::LDR_B_LDST_POS,
        codes::LDUR_B_LDST_UNSCALED,
        codes::LDR_B_LDST_IMMPRE,
        codes::LDR_B_LDST_IMMPOST,
        codes::LDR_BL_LDST_REGOFF,
    ],
);

pub const LDR_H: Access = access(
    "ldr",
    1,
    [
        codes::LDR_H_LDST_POS,
        codes::LDUR_H_LDST_UNSCALED,
        codes::LDR_H_LDST_IMMPRE,
        codes::LDR_H_LDST_IMMPOST,
        codes::LDR_H_LDST_REGOFF,
    ],
);

pub const LDR_S: Access = access(
    "ldr",
    2,
    [
        codes::LDR_S_LDST_POS,
        codes::LDUR_S_LDST_UNSCALED,
        codes::LDR_S_LDST_IMMPRE,
        codes::LDR_S_LDST_IMMPOST,
        codes::LDR_S_LDST_REGOFF,
    ],
);

pub const LDR_D: Access = access(
    "ldr",
    3,
    [
        codes::LDR_D_LDST_POS,
        codes::LDUR_D_LDST_UNSCALED,
        codes::LDR_D_LDST_IMMPRE,
        codes::LDR_D_LDST_IMMPOST,
        codes::LDR_D_LDST_REGOFF,
    ],
);

pub const LDR_Q: Access = access(
    "ldr",
    4,
    [
        codes::LDR_Q_LDST_POS,
        codes::LDUR_Q_LDST_UNSCALED,
        codes::LDR_Q_LDST_IMMPRE,
        codes::LDR_Q_LDST_IMMPOST,
        codes::LDR_Q_LDST_REGOFF,
    ],
);

pub const STR_B: Access = access(
    "str",
    0,
    [
        codes::STR_B_LDST_POS,
        codes::STUR_B_LDST_UNSCALED,
        codes::STR_B_LDST_IMMPRE,
        codes::STR_B_LDST_IMMPOST,
        codes::STR_BL_LDST_REGOFF,
    ],
);

pub const STR_H: Access = access(
    "str",
    1,
    [
        codes::STR_H_LDST_POS,
        codes::STUR_H_LDST_UNSCALED,
        codes::STR_H_LDST_IMMPRE,
        codes::STR_H_LDST_IMMPOST,
        codes::STR_H_LDST_REGOFF,
    ],
);

pub const STR_S: Access = access(
    "str",
    2,
    [
        codes::STR_S_LDST_POS,
        codes::STUR_S_LDST_UNSCALED,
        codes::STR_S_LDST_IMMPRE,
        codes::STR_S_LDST_IMMPOST,
        codes::STR_S_LDST_REGOFF,
    ],
);

pub const STR_D: Access = access(
    "str",
    3,
    [
        codes::STR_D_LDST_POS,
        codes::STUR_D_LDST_UNSCALED,
        codes::STR_D_LDST_IMMPRE,
        codes::STR_D_LDST_IMMPOST,
        codes::STR_D_LDST_REGOFF,
    ],
);

pub const STR_Q: Access = access(
    "str",
    4,
    [
        codes::STR_Q_LDST_POS,
        codes::STUR_Q_LDST_UNSCALED,
        codes::STR_Q_LDST_IMMPRE,
        codes::STR_Q_LDST_IMMPOST,
        codes::STR_Q_LDST_REGOFF,
    ],
);

pub const LDP_W: Pair = pair(
    "ldp",
    2,
    [
        codes::LDP_32_LDSTPAIR_OFF,
        codes::LDP_32_LDSTPAIR_PRE,
        codes::LDP_32_LDSTPAIR_POST,
    ],
);

pub const LDP_X: Pair = pair(
    "ldp",
    3,
    [
        codes::LDP_64_LDSTPAIR_OFF,
        codes::LDP_64_LDSTPAIR_PRE,
        codes::LDP_64_LDSTPAIR_POST,
    ],
);

pub const STP_W: Pair = pair(
    "stp",
    2,
    [
        codes::STP_32_LDSTPAIR_OFF,
        codes::STP_32_LDSTPAIR_PRE,
        codes::STP_32_LDSTPAIR_POST,
    ],
);

pub const STP_X: Pair = pair(
    "stp",
    3,
    [
        codes::STP_64_LDSTPAIR_OFF,
        codes::STP_64_LDSTPAIR_PRE,
        codes::STP_64_LDSTPAIR_POST,
    ],
);

/// `ldr` of a general register: narrower than 32 bits it clears the rest.
#[inline]
#[must_use]
pub const fn load(width: Width) -> &'static Access {
    match width {
        Width::B1 => &LDRB,
        Width::B2 => &LDRH,
        Width::B4 => &LDR_W,
        Width::B8 | Width::B16 => &LDR_X,
    }
}

/// `str` of a general register.
#[inline]
#[must_use]
pub const fn store(width: Width) -> &'static Access {
    match width {
        Width::B1 => &STRB,
        Width::B2 => &STRH,
        Width::B4 => &STR_W,
        Width::B8 | Width::B16 => &STR_X,
    }
}

/// A load that sign-extends to `to`; `None` where there is none (`ldrsw` has only an `x` form,
/// and eight bytes have nothing to extend).
#[inline]
#[must_use]
pub const fn load_signed(width: Width, to: IntSize) -> Option<&'static Access> {
    match (width, to) {
        (Width::B1, IntSize::W) => Some(&LDRSB_W),
        (Width::B1, IntSize::X) => Some(&LDRSB_X),
        (Width::B2, IntSize::W) => Some(&LDRSH_W),
        (Width::B2, IntSize::X) => Some(&LDRSH_X),
        (Width::B4, IntSize::X) => Some(&LDRSW),
        (Width::B4, IntSize::W) | (Width::B8 | Width::B16, _) => None,
    }
}

/// `ldr` of a float or vector register.
#[inline]
#[must_use]
pub const fn load_float(width: Width) -> &'static Access {
    match width {
        Width::B1 => &LDR_B,
        Width::B2 => &LDR_H,
        Width::B4 => &LDR_S,
        Width::B8 => &LDR_D,
        Width::B16 => &LDR_Q,
    }
}

/// `str` of a float or vector register.
#[inline]
#[must_use]
pub const fn store_float(width: Width) -> &'static Access {
    match width {
        Width::B1 => &STR_B,
        Width::B2 => &STR_H,
        Width::B4 => &STR_S,
        Width::B8 => &STR_D,
        Width::B16 => &STR_Q,
    }
}

/// The 4 KiB page of an address, relative to the instruction's; and the address itself.
pub const ADRP: Code = codes::ADRP_ONLY_PCRELADDR;
pub const ADR: Code = codes::ADR_ONLY_PCRELADDR;
