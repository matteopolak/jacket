//! The scalar float instructions the code generator emits (SSE, and the two x87 moves of an
//! 80-bit value). The precision picks the mandatory prefix.
use super::int::base;
use super::row::Map::{M0F, One};
use super::row::Pp::{F2, F3, Np, P66};
use super::row::{Enc, Pp};
use crate::Prec;

pub(super) const fn with(pp: Pp, mut enc: Enc) -> Enc {
    enc.pp = pp;
    enc
}

/// The `ss` or `sd` form of `0F op`.
const fn scalar(p: Prec, op: u8) -> Enc {
    let pp = match p {
        Prec::F32 => F3,
        Prec::F64 => F2,
    };

    with(pp, base(M0F, op))
}

/// The `ps` or `pd` form of `0F op`.
const fn packed(p: Prec, op: u8) -> Enc {
    let pp = match p {
        Prec::F32 => Np,
        Prec::F64 => P66,
    };

    with(pp, base(M0F, op))
}

/// The operations `addss` and its relatives do.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FArith {
    Add,
    Sub,
    Mul,
    Div,
    /// Of the source alone.
    Sqrt,
}

impl FArith {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["add", "sub", "mul", "div", "sqrt"][self as usize]
    }

    /// The opcode in the `0F` map, of the scalar and the packed forms alike.
    #[must_use]
    pub const fn opcode(self) -> u8 {
        match self {
            Self::Add => 0x58,
            Self::Mul => 0x59,
            Self::Sub => 0x5c,
            Self::Div => 0x5e,
            Self::Sqrt => 0x51,
        }
    }

    /// `op xmm, xmm/m`.
    #[inline]
    #[must_use]
    pub const fn code(self, p: Prec) -> Enc {
        scalar(p, self.opcode())
    }
}

/// `movaps xmm, xmm`: the whole register, which is how one float register is copied.
pub const MOVAPS: Enc = base(M0F, 0x28);
/// `movdqu xmm, m128`.
pub const MOVDQU_RM: Enc = with(F3, base(M0F, 0x6f));
/// `movdqu m128, xmm`.
pub const MOVDQU_MR: Enc = with(F3, base(M0F, 0x7f));
/// `pmovmskb r32, xmm`.
pub const PMOVMSKB: Enc = with(P66, base(M0F, 0xd7));
/// `movd`/`movq xmm, r/m`: `REX.W` picks `movq`.
pub const MOVD_FROM_GPR: Enc = with(P66, base(M0F, 0x6e));
/// `movd`/`movq r/m, xmm`.
pub const MOVD_TO_GPR: Enc = with(P66, base(M0F, 0x7e));

/// `movss`/`movsd xmm, m`.
#[must_use]
pub const fn load_scalar(p: Prec) -> Enc {
    scalar(p, 0x10)
}

/// `movss`/`movsd m, xmm`.
#[must_use]
pub const fn store_scalar(p: Prec) -> Enc {
    scalar(p, 0x11)
}

/// `ucomiss`/`ucomisd`.
#[must_use]
pub const fn compare(p: Prec) -> Enc {
    packed(p, 0x2e)
}

/// `andps`/`andpd`.
#[must_use]
pub const fn and_bits(p: Prec) -> Enc {
    packed(p, 0x54)
}

/// `xorps`/`xorpd`.
#[must_use]
pub const fn xor_bits(p: Prec) -> Enc {
    packed(p, 0x57)
}

/// `cvtsi2ss`/`cvtsi2sd xmm, r/m`.
#[must_use]
pub const fn int_to_float(to: Prec) -> Enc {
    scalar(to, 0x2a)
}

/// `cvttss2si`/`cvttsd2si r, xmm/m`: toward zero.
#[must_use]
pub const fn float_to_int(from: Prec) -> Enc {
    scalar(from, 0x2c)
}

/// `cvtss2sd`/`cvtsd2ss`, from `from` to the other precision.
#[must_use]
pub const fn convert(from: Prec) -> Enc {
    scalar(from, 0x5a)
}

/// `fld m80`.
pub const FLD_M80: Enc = base(One, 0xdb).ext(5);
/// `fstp m80`.
pub const FSTP_M80: Enc = base(One, 0xdb).ext(7);
