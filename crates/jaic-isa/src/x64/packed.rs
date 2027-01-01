//! The SSE2 instructions the code generator works lanes with, and the AVX2 ones it adds. The
//! `#asm` rows of these take their opcodes from here. All are in the `0F` map but
//! [`VEX_PSHUFB`] and the broadcasts.
use super::float::with;
use super::int::base;
use super::row::Enc;
use super::row::Map::{M0F, M38};
use super::row::Pp::{Np, P66};

/// A packed SSE2 instruction on two `xmm` registers, `dst = dst op src`, for [`Emit::packed`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Packed {
    Movdqa,
    Paddb,
    Paddw,
    Paddd,
    Paddq,
    Psubb,
    Psubw,
    Psubd,
    Psubq,
    Pmullw,
    Pmuludq,
    Pand,
    Pandn,
    Por,
    Pxor,
    Pcmpeqb,
    Pcmpeqw,
    Pcmpeqd,
    Pcmpgtb,
    Pcmpgtw,
    Pcmpgtd,
    Pminub,
    Pmaxub,
    Pminsw,
    Pmaxsw,
    Punpcklbw,
    Punpcklwd,
    Punpckldq,
    Punpcklqdq,
    Punpckhbw,
    Packuswb,
    /// Unsigned bytes added with saturation.
    Paddusb,
    Addps,
    Addpd,
    Subps,
    Subpd,
    Mulps,
    Mulpd,
    Minps,
    Minpd,
    Maxps,
    Maxpd,
}

impl Packed {
    /// Float `+` and `*`, whose source order an assembler must be told to keep.
    pub fn keeps_order(self) -> bool {
        matches!(self, Self::Addps | Self::Addpd | Self::Mulps | Self::Mulpd)
    }

    /// Whether the two sources can be swapped with the same result, bit for bit. Float `+` and
    /// `*` cannot: of two NaNs the processor gives the first source's.
    pub fn commutes(self) -> bool {
        matches!(
            self,
            Self::Paddb
                | Self::Paddw
                | Self::Paddd
                | Self::Paddq
                | Self::Pmullw
                | Self::Pmuludq
                | Self::Pand
                | Self::Por
                | Self::Pxor
                | Self::Pcmpeqb
                | Self::Pcmpeqw
                | Self::Pcmpeqd
                | Self::Pminub
                | Self::Pmaxub
                | Self::Pminsw
                | Self::Pmaxsw
                | Self::Paddusb
        )
    }

    #[must_use]
    pub const fn enc(self) -> Enc {
        let (pp, op) = match self {
            Self::Movdqa => (P66, 0x6f),
            Self::Paddb => (P66, 0xfc),
            Self::Paddw => (P66, 0xfd),
            Self::Paddd => (P66, 0xfe),
            Self::Paddq => (P66, 0xd4),
            Self::Psubb => (P66, 0xf8),
            Self::Psubw => (P66, 0xf9),
            Self::Psubd => (P66, 0xfa),
            Self::Psubq => (P66, 0xfb),
            Self::Pmullw => (P66, 0xd5),
            Self::Pmuludq => (P66, 0xf4),
            Self::Pand => (P66, 0xdb),
            Self::Pandn => (P66, 0xdf),
            Self::Por => (P66, 0xeb),
            Self::Pxor => (P66, 0xef),
            Self::Pcmpeqb => (P66, 0x74),
            Self::Pcmpeqw => (P66, 0x75),
            Self::Pcmpeqd => (P66, 0x76),
            Self::Pcmpgtb => (P66, 0x64),
            Self::Pcmpgtw => (P66, 0x65),
            Self::Pcmpgtd => (P66, 0x66),
            Self::Pminub => (P66, 0xda),
            Self::Pmaxub => (P66, 0xde),
            Self::Pminsw => (P66, 0xea),
            Self::Pmaxsw => (P66, 0xee),
            Self::Punpcklbw => (P66, 0x60),
            Self::Punpcklwd => (P66, 0x61),
            Self::Punpckldq => (P66, 0x62),
            Self::Punpcklqdq => (P66, 0x6c),
            Self::Punpckhbw => (P66, 0x68),
            Self::Packuswb => (P66, 0x67),
            Self::Paddusb => (P66, 0xdc),
            Self::Addps => (Np, 0x58),
            Self::Addpd => (P66, 0x58),
            Self::Subps => (Np, 0x5c),
            Self::Subpd => (P66, 0x5c),
            Self::Mulps => (Np, 0x59),
            Self::Mulpd => (P66, 0x59),
            Self::Minps => (Np, 0x5d),
            Self::Minpd => (P66, 0x5d),
            Self::Maxps => (Np, 0x5f),
            Self::Maxpd => (P66, 0x5f),
        };

        with(pp, base(M0F, op))
    }

    /// The mnemonic.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Movdqa => "movdqa",
            Self::Paddb => "paddb",
            Self::Paddw => "paddw",
            Self::Paddd => "paddd",
            Self::Paddq => "paddq",
            Self::Psubb => "psubb",
            Self::Psubw => "psubw",
            Self::Psubd => "psubd",
            Self::Psubq => "psubq",
            Self::Pmullw => "pmullw",
            Self::Pmuludq => "pmuludq",
            Self::Pand => "pand",
            Self::Pandn => "pandn",
            Self::Por => "por",
            Self::Pxor => "pxor",
            Self::Pcmpeqb => "pcmpeqb",
            Self::Pcmpeqw => "pcmpeqw",
            Self::Pcmpeqd => "pcmpeqd",
            Self::Pcmpgtb => "pcmpgtb",
            Self::Pcmpgtw => "pcmpgtw",
            Self::Pcmpgtd => "pcmpgtd",
            Self::Pminub => "pminub",
            Self::Pmaxub => "pmaxub",
            Self::Pminsw => "pminsw",
            Self::Pmaxsw => "pmaxsw",
            Self::Punpcklbw => "punpcklbw",
            Self::Punpcklwd => "punpcklwd",
            Self::Punpckldq => "punpckldq",
            Self::Punpcklqdq => "punpcklqdq",
            Self::Punpckhbw => "punpckhbw",
            Self::Packuswb => "packuswb",
            Self::Paddusb => "paddusb",
            Self::Addps => "addps",
            Self::Addpd => "addpd",
            Self::Subps => "subps",
            Self::Subpd => "subpd",
            Self::Mulps => "mulps",
            Self::Mulpd => "mulpd",
            Self::Minps => "minps",
            Self::Minpd => "minpd",
            Self::Maxps => "maxps",
            Self::Maxpd => "maxpd",
        }
    }
}

/// A packed instruction that takes an immediate byte, for [`Emit::packed_imm`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PackedImm {
    /// `dst` is the dwords of `src` the immediate picks.
    Pshufd,
    /// Lane masks of `dst` compared with `src`: 0 `==`, 1 `<`, 2 `<=`, 4 `!=` (true for a NaN).
    Cmpps,
    Cmppd,
}

impl PackedImm {
    #[must_use]
    pub const fn enc(self) -> Enc {
        let (pp, op) = match self {
            Self::Pshufd => (P66, 0x70),
            Self::Cmpps => (Np, 0xc2),
            Self::Cmppd => (P66, 0xc2),
        };

        with(pp, base(M0F, op))
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pshufd => "pshufd",
            Self::Cmpps => "cmpps",
            Self::Cmppd => "cmppd",
        }
    }
}

/// A packed shift by an immediate, for [`Emit::packed_shift`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PackedShift {
    Psllw,
    Psrlw,
    Psllq,
    Psrlq,
}

impl PackedShift {
    /// The form with an immediate count: an opcode shared by a group, which `/digit` picks from.
    #[must_use]
    pub const fn enc(self) -> Enc {
        let (op, digit) = match self {
            Self::Psllw => (0x71, 6),
            Self::Psrlw => (0x71, 2),
            Self::Psllq => (0x73, 6),
            Self::Psrlq => (0x73, 2),
        };

        with(P66, base(M0F, op)).ext(digit)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Psllw => "psllw",
            Self::Psrlw => "psrlw",
            Self::Psllq => "psllq",
            Self::Psrlq => "psrlq",
        }
    }
}

/// `vpbroadcast{b,w,d,q} ymm, xmm`, by the lane's size.
#[must_use]
pub const fn broadcast(lane: u8) -> Enc {
    let op = match lane {
        1 => 0x78,
        2 => 0x79,
        4 => 0x58,
        _ => 0x59,
    };

    with(P66, base(M38, op))
}

/// `vbroadcasti128 ymm, m128`.
pub const VEX_BROADCASTI128: Enc = with(P66, base(M38, 0x5a));
/// `vpshufb ymm, ymm, ymm`.
pub const VEX_PSHUFB: Enc = with(P66, base(M38, 0x00));
