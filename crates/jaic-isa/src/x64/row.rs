//! A table row and its encodings.
use std::borrow::Cow;

use super::sem::Sem;

/// How an encoding's prefixes are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Space {
    /// Legacy prefixes and REX.
    Legacy,
    Vex,
    Evex,
}

/// The mandatory prefix.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pp {
    Np,
    P66,
    F3,
    F2,
}

/// The opcode map: the one-byte map, `0F`, `0F 38` or `0F 3A`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Map {
    One,
    M0F,
    M38,
    M3A,
}

/// `REX.W`, `VEX.W` or `EVEX.W`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum W {
    /// Ignored, or chosen by the operand size.
    Ig,
    W0,
    W1,
}

/// Where each operand goes. Operands are in the order `#asm` writes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// The destination in `ModRM.reg`, the last register or memory source in `ModRM.rm`, any
    /// middle source in `vvvv`, then any immediate.
    Def,
    /// The destination in `ModRM.rm`, the source in `ModRM.reg` (stores, and `op r/m, r`).
    Mr,
    /// Destination, `ModRM.rm` source, `vvvv` second source (`bextr`, `shlx`).
    Rmv,
    /// The destination in `vvvv`, the source in `ModRM.rm`, `/ext` in `ModRM.reg`.
    Vm,
    /// One `ModRM.rm` operand, `/ext` in `ModRM.reg`.
    M,
    /// The register is the low bits of the opcode.
    O,
    /// Fixed bytes: no `ModRM` operand (`op` then `ext` when it is a third opcode byte).
    Zo,
    /// Four registers, the last one in the immediate's high nibble (`vpblendvb`).
    Is4,
    /// A vector-indexed memory operand (gathers and scatters).
    Vsib,
    /// A string instruction: its operands are the implicit registers.
    Str,
    /// No processor has this instruction.
    Missing,
}

/// One way to encode an instruction.
#[derive(Clone, Copy, Debug)]
pub struct Enc {
    pub space: Space,
    pub pp: Pp,
    pub map: Map,
    pub op: u8,
    pub w: W,
    /// The `/digit` of `ModRM.reg`, or the third opcode byte of a [`Layout::Zo`]; 0xff: none.
    pub ext: u8,
    pub layout: Layout,
    /// Immediate bytes after the instruction.
    pub imm: u8,
    /// The 8-bit operand form exists, at `op - 1` (general-purpose instructions).
    pub byte: bool,
    /// `VEX.L1` of a mask instruction (vector instructions take `L` from their width).
    pub l1: bool,
    /// The CPU feature a processor needs.
    pub feature: &'static str,
}

/// No `/digit`.
pub const NO_EXT: u8 = 0xff;

impl Enc {
    #[must_use]
    pub const fn new(space: Space, feature: &'static str, pp: Pp, map: Map, op: u8) -> Enc {
        Enc {
            space,
            pp,
            map,
            op,
            w: W::Ig,
            ext: NO_EXT,
            layout: Layout::Def,
            imm: 0,
            byte: false,
            l1: false,
            feature,
        }
    }

    #[must_use]
    pub const fn w(mut self, w: W) -> Enc {
        self.w = w;
        self
    }

    #[must_use]
    pub const fn ext(mut self, ext: u8) -> Enc {
        self.ext = ext;
        self
    }

    #[must_use]
    pub const fn lay(mut self, layout: Layout) -> Enc {
        self.layout = layout;
        self
    }

    #[must_use]
    pub const fn imm(mut self, bytes: u8) -> Enc {
        self.imm = bytes;
        self
    }

    #[must_use]
    pub const fn b(mut self) -> Enc {
        self.byte = true;
        self
    }

    #[must_use]
    pub const fn l1(mut self) -> Enc {
        self.l1 = true;
        self
    }
}

/// One instruction: every spelling of it (`paddd`, `vpaddd`) and its encodings.
#[derive(Clone, Debug)]
pub struct Row {
    /// The name without the `v` of the vector extensions.
    pub name: Cow<'static, str>,
    pub sem: Sem,
    pub encs: Vec<Enc>,
}
