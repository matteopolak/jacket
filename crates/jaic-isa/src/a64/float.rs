//! The scalar float instructions the code generator emits, each for `s` and for `d` registers.
//! Operand fields are where the manual puts them: `Rd` at bit 0, `Rn` at 5, `Rm` at 16, and `Ra`
//! at 10.
use super::Code;
use super::int::IntSize;
use super::table as codes;
use crate::Prec;

/// An instruction's encodings for the two precisions.
#[derive(Clone, Copy, Debug)]
pub struct ByPrec {
    pub s: Code,
    pub d: Code,
}

impl ByPrec {
    #[inline]
    #[must_use]
    pub const fn of(self, p: Prec) -> Code {
        match p {
            Prec::F32 => self.s,
            Prec::F64 => self.d,
        }
    }
}

const fn by(s: Code, d: Code) -> ByPrec {
    ByPrec {
        s,
        d,
    }
}

/// `d, n, m`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FArith {
    Add,
    Sub,
    Mul,
    Div,
    Max,
    Min,
}

impl FArith {
    #[must_use]
    pub const fn name(self) -> &'static str {
        ["fadd", "fsub", "fmul", "fdiv", "fmax", "fmin"][self as usize]
    }

    #[inline]
    #[must_use]
    pub const fn code(self, p: Prec) -> Code {
        match self {
            Self::Add => by(codes::FADD_S_FLOATDP2, codes::FADD_D_FLOATDP2),
            Self::Sub => by(codes::FSUB_S_FLOATDP2, codes::FSUB_D_FLOATDP2),
            Self::Mul => by(codes::FMUL_S_FLOATDP2, codes::FMUL_D_FLOATDP2),
            Self::Div => by(codes::FDIV_S_FLOATDP2, codes::FDIV_D_FLOATDP2),
            Self::Max => by(codes::FMAX_S_FLOATDP2, codes::FMAX_D_FLOATDP2),
            Self::Min => by(codes::FMIN_S_FLOATDP2, codes::FMIN_D_FLOATDP2),
        }
        .of(p)
    }
}

/// The rounding of `frint*`: to nearest even, toward minus infinity, toward plus infinity,
/// toward zero, to nearest away from zero, using the current mode (inexact), using the current mode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rint {
    N,
    M,
    P,
    Z,
    A,
    X,
    I,
}

/// `d, n`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FloatUnary {
    Abs,
    Neg,
    Sqrt,
    Round(Rint),
}

impl FloatUnary {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Abs => "fabs",
            Self::Neg => "fneg",
            Self::Sqrt => "fsqrt",
            Self::Round(Rint::N) => "frintn",
            Self::Round(Rint::M) => "frintm",
            Self::Round(Rint::P) => "frintp",
            Self::Round(Rint::Z) => "frintz",
            Self::Round(Rint::A) => "frinta",
            Self::Round(Rint::X) => "frintx",
            Self::Round(Rint::I) => "frinti",
        }
    }

    #[inline]
    #[must_use]
    pub const fn code(self, p: Prec) -> Code {
        match self {
            Self::Abs => by(codes::FABS_S_FLOATDP1, codes::FABS_D_FLOATDP1),
            Self::Neg => by(codes::FNEG_S_FLOATDP1, codes::FNEG_D_FLOATDP1),
            Self::Sqrt => by(codes::FSQRT_S_FLOATDP1, codes::FSQRT_D_FLOATDP1),
            Self::Round(Rint::N) => by(codes::FRINTN_S_FLOATDP1, codes::FRINTN_D_FLOATDP1),
            Self::Round(Rint::M) => by(codes::FRINTM_S_FLOATDP1, codes::FRINTM_D_FLOATDP1),
            Self::Round(Rint::P) => by(codes::FRINTP_S_FLOATDP1, codes::FRINTP_D_FLOATDP1),
            Self::Round(Rint::Z) => by(codes::FRINTZ_S_FLOATDP1, codes::FRINTZ_D_FLOATDP1),
            Self::Round(Rint::A) => by(codes::FRINTA_S_FLOATDP1, codes::FRINTA_D_FLOATDP1),
            Self::Round(Rint::X) => by(codes::FRINTX_S_FLOATDP1, codes::FRINTX_D_FLOATDP1),
            Self::Round(Rint::I) => by(codes::FRINTI_S_FLOATDP1, codes::FRINTI_D_FLOATDP1),
        }
        .of(p)
    }
}

/// `fmov d, n` between two float registers.
pub const FMOV: ByPrec = by(codes::FMOV_S_FLOATDP1, codes::FMOV_D_FLOATDP1);
/// `fcmp n, m`.
pub const FCMP: ByPrec = by(codes::FCMP_S_FLOATCMP, codes::FCMP_D_FLOATCMP);
/// `fmadd d, n, m, a`: `a + n * m`, rounded once.
pub const FMADD: ByPrec = by(codes::FMADD_S_FLOATDP3, codes::FMADD_D_FLOATDP3);
/// `fcsel d, n, m, cond`.
pub const FCSEL: ByPrec = by(codes::FCSEL_S_FLOATSEL, codes::FCSEL_D_FLOATSEL);

/// `fcvt` from `from` to the other precision.
#[inline]
#[must_use]
pub const fn fcvt(from: Prec) -> Code {
    // The names give the destination first.
    match from {
        Prec::F32 => codes::FCVT_DS_FLOATDP1,
        Prec::F64 => codes::FCVT_SD_FLOATDP1,
    }
}

/// The bits of a float register, unchanged, in a general register of the same size.
pub const FMOV_TO_GPR: ByPrec = by(codes::FMOV_32S_FLOAT2INT, codes::FMOV_64D_FLOAT2INT);
/// The bits of a general register in a float register.
pub const FMOV_FROM_GPR: ByPrec = by(codes::FMOV_S32_FLOAT2INT, codes::FMOV_D64_FLOAT2INT);

/// `scvtf` and `ucvtf`: a signed or unsigned integer register as a float.
#[inline]
#[must_use]
pub const fn int_to_float(signed: bool, from: IntSize, to: Prec) -> Code {
    let (signed_code, unsigned_code) = match from {
        IntSize::W => (
            by(codes::SCVTF_S32_FLOAT2INT, codes::SCVTF_D32_FLOAT2INT),
            by(codes::UCVTF_S32_FLOAT2INT, codes::UCVTF_D32_FLOAT2INT),
        ),
        IntSize::X => (
            by(codes::SCVTF_S64_FLOAT2INT, codes::SCVTF_D64_FLOAT2INT),
            by(codes::UCVTF_S64_FLOAT2INT, codes::UCVTF_D64_FLOAT2INT),
        ),
    };

    if signed {
        signed_code.of(to)
    } else {
        unsigned_code.of(to)
    }
}

/// `fcvtzs` and `fcvtzu`: a float rounded toward zero, saturating, as an integer.
#[inline]
#[must_use]
pub const fn float_to_int(signed: bool, from: Prec, to: IntSize) -> Code {
    let (signed_code, unsigned_code) = match to {
        IntSize::W => (
            by(codes::FCVTZS_32S_FLOAT2INT, codes::FCVTZS_32D_FLOAT2INT),
            by(codes::FCVTZU_32S_FLOAT2INT, codes::FCVTZU_32D_FLOAT2INT),
        ),
        IntSize::X => (
            by(codes::FCVTZS_64S_FLOAT2INT, codes::FCVTZS_64D_FLOAT2INT),
            by(codes::FCVTZU_64S_FLOAT2INT, codes::FCVTZU_64D_FLOAT2INT),
        ),
    };

    if signed {
        signed_code.of(from)
    } else {
        unsigned_code.of(from)
    }
}
