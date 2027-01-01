//! The integer instructions the code generator also emits: arithmetic, compares, shifts, moves,
//! conditions and control transfers. Each is described here once; the `#asm` rows ([`super::table`]) are built from
//! these, and the encoder and printer of `jaic-asm` take their bytes and names from them.
//!
//! An opcode is the 16/32/64-bit one; [`Enc::byte`] says the 8-bit form is one below it. The
//! getters are `const` and inlined, so an instruction chosen by a constant costs nothing to look
//! up.
use super::row::Layout::{M, Mr, O, Zo};
use super::row::Map::{M0F, One};
use super::row::Pp::{Np, P66};
use super::row::Space::Legacy;
use super::row::W::{W0, W1};
use super::row::{Enc, Map, Pp, W};
use super::sem::{Alu, ShiftKind};

const BASE: &str = "x86-64";

pub(super) const fn base(map: Map, op: u8) -> Enc {
    Enc::new(Legacy, BASE, Np, map, op)
}

/// The two-operand operations that share one encoding family; the number is the `/digit`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AluOp {
    Add,
    Or,
    Adc,
    Sbb,
    And,
    Sub,
    Xor,
    Cmp,
}

impl AluOp {
    pub const ALL: [AluOp; 8] = {
        use AluOp::{Adc, Add, And, Cmp, Or, Sbb, Sub, Xor};

        [Add, Or, Adc, Sbb, And, Sub, Xor, Cmp]
    };

    #[must_use]
    pub const fn digit(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        ["add", "or", "adc", "sbb", "and", "sub", "xor", "cmp"][self as usize]
    }

    /// What it computes.
    #[must_use]
    pub const fn sem(self) -> Alu {
        use AluOp::{Adc, Add, And, Cmp, Or, Sbb, Sub, Xor};

        match self {
            Add => Alu::Add,
            Or => Alu::Or,
            Adc => Alu::Adc,
            Sbb => Alu::Sbb,
            And => Alu::And,
            Sub => Alu::Sub,
            Xor => Alu::Xor,
            Cmp => Alu::Cmp,
        }
    }

    /// `op r/m, r`.
    #[inline]
    #[must_use]
    pub const fn mr(self) -> Enc {
        base(One, (self.digit() << 3) + 1).b().lay(Mr)
    }

    /// `op r, r/m`.
    #[inline]
    #[must_use]
    pub const fn rm(self) -> Enc {
        base(One, (self.digit() << 3) + 3).b()
    }

    /// `op r/m, imm8`, sign-extended to the operand size.
    #[inline]
    #[must_use]
    pub const fn imm8(self) -> Enc {
        base(One, 0x83).ext(self.digit()).lay(M).imm(1)
    }

    /// `op r/m, imm`.
    #[inline]
    #[must_use]
    pub const fn imm(self) -> Enc {
        base(One, 0x81).b().ext(self.digit()).lay(M).imm(4)
    }

    /// `op al/ax/eax/rax, imm`: no `ModRM`. Only the code generator picks it.
    #[inline]
    #[must_use]
    pub const fn acc(self) -> Enc {
        base(One, (self.digit() << 3) + 5).b().lay(Zo).imm(4)
    }
}

/// The shifts and rotates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ShiftOp {
    Rol = 0,
    Ror = 1,
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

impl ShiftOp {
    pub const ALL: [ShiftOp; 5] = {
        use ShiftOp::{Rol, Ror, Sar, Shl, Shr};

        [Rol, Ror, Shl, Shr, Sar]
    };

    #[must_use]
    pub const fn name(self) -> &'static str {
        use ShiftOp::{Rol, Ror, Sar, Shl, Shr};

        match self {
            Rol => "rol",
            Ror => "ror",
            Shl => "shl",
            Shr => "shr",
            Sar => "sar",
        }
    }

    /// What it computes.
    #[must_use]
    pub const fn sem(self) -> ShiftKind {
        use ShiftOp::{Rol, Ror, Sar, Shl, Shr};

        match self {
            Rol => ShiftKind::Rol,
            Ror => ShiftKind::Ror,
            Shl => ShiftKind::Shl,
            Shr => ShiftKind::Shr,
            Sar => ShiftKind::Sar,
        }
    }

    const fn of(self, op: u8) -> Enc {
        base(One, op).b().ext(self as u8).lay(M)
    }

    #[inline]
    #[must_use]
    pub const fn by_one(self) -> Enc {
        self.of(0xd1)
    }

    #[inline]
    #[must_use]
    pub const fn by_cl(self) -> Enc {
        self.of(0xd3)
    }

    #[inline]
    #[must_use]
    pub const fn by_imm(self) -> Enc {
        self.of(0xc1).imm(1)
    }
}

/// The one-operand operations of opcode `F7`; the number is the `/digit`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum UnaryOp {
    Not = 2,
    Neg = 3,
    Mul = 4,
    Imul = 5,
    Div = 6,
    Idiv = 7,
}

impl UnaryOp {
    pub const ALL: [UnaryOp; 6] = {
        use UnaryOp::{Div, Idiv, Imul, Mul, Neg, Not};

        [Not, Neg, Mul, Imul, Div, Idiv]
    };

    #[must_use]
    pub const fn name(self) -> &'static str {
        use UnaryOp::{Div, Idiv, Imul, Mul, Neg, Not};

        match self {
            Not => "not",
            Neg => "neg",
            Mul => "mul",
            Imul => "imul",
            Div => "div",
            Idiv => "idiv",
        }
    }

    #[inline]
    #[must_use]
    pub const fn rm(self) -> Enc {
        base(One, 0xf7).b().ext(self as u8).lay(M)
    }
}

pub const MOV_MR: Enc = base(One, 0x89).b().lay(Mr);
pub const MOV_RM: Enc = base(One, 0x8b).b();
pub const MOV_MI: Enc = base(One, 0xc7).b().ext(0).lay(M).imm(4);
/// `mov r, imm`, the register in the opcode.
pub const MOV_OI: Enc = base(One, 0xb8).lay(O).imm(8);
/// `mov r8, imm8`. Only the code generator picks it.
pub const MOV_OI8: Enc = base(One, 0xb0).lay(O).imm(1);
/// `movzx r, r/m8`.
pub const MOVZX8: Enc = base(M0F, 0xb6);
/// `movzx r, r/m16`.
pub const MOVZX16: Enc = base(M0F, 0xb7);
pub const MOVSX8: Enc = base(M0F, 0xbe);
pub const MOVSX16: Enc = base(M0F, 0xbf);
pub const MOVSXD: Enc = base(One, 0x63).w(W1);
pub const LEA: Enc = base(One, 0x8d);
/// The three a locked access is made of; `xchg` with memory locks by itself.
pub const XCHG: Enc = base(One, 0x87).b().lay(Mr);
pub const XADD: Enc = base(M0F, 0xc1).b().lay(Mr);
pub const CMPXCHG: Enc = base(M0F, 0xb1).b().lay(Mr);

pub const TEST_MR: Enc = base(One, 0x85).b().lay(Mr);
pub const TEST_MI: Enc = base(One, 0xf7).b().ext(0).lay(M).imm(4);
/// `test al/ax/eax/rax, imm`: no `ModRM`. Only the code generator picks it.
pub const TEST_ACC: Enc = base(One, 0xa9).b().lay(Zo).imm(4);

/// `imul r, r/m`.
pub const IMUL_RM: Enc = base(M0F, 0xaf);
pub const IMUL_RMI8: Enc = base(One, 0x6b).imm(1);
pub const IMUL_RMI: Enc = base(One, 0x69).imm(4);

pub const BSF: Enc = base(M0F, 0xbc);
pub const BSR: Enc = base(M0F, 0xbd);
pub const BSWAP: Enc = base(M0F, 0xc8).lay(O);

// Control transfers and the stack. `#asm` has none of them; `int3` is the exception.
/// `jmp rel32`.
pub const JMP_REL: Enc = base(One, 0xe9).lay(Zo).imm(4);
/// `jcc rel32`: the condition is the opcode's low four bits.
pub const JCC_REL: Enc = base(M0F, 0x80).lay(Zo).imm(4);
pub const CALL_REL: Enc = base(One, 0xe8).lay(Zo).imm(4);
/// `call r/m64`.
pub const CALL_RM: Enc = base(One, 0xff).ext(2).lay(M);
/// `jmp r/m64`.
pub const JMP_RM: Enc = base(One, 0xff).ext(4).lay(M);
pub const RET: Enc = base(One, 0xc3).lay(Zo);
/// `push r64`, the register in the opcode.
pub const PUSH: Enc = base(One, 0x50).lay(O);
pub const POP: Enc = base(One, 0x58).lay(O);
pub const UD2: Enc = base(M0F, 0x0b).lay(Zo);
pub const INT3: Enc = base(One, 0xcc).lay(Zo);

const fn fixed(pp: Pp, op: u8, w: W) -> Enc {
    Enc::new(Legacy, BASE, pp, One, op).w(w).lay(Zo)
}

// Sign extension within the accumulator (`cbw`) and into `dx`/`edx`/`rdx`.
pub const CBW: Enc = fixed(P66, 0x98, W0);
pub const CWDE: Enc = fixed(Np, 0x98, W0);
pub const CDQE: Enc = fixed(Np, 0x98, W1);
pub const CWD: Enc = fixed(P66, 0x99, W0);
pub const CDQ: Enc = fixed(Np, 0x99, W0);
pub const CQO: Enc = fixed(Np, 0x99, W1);

/// A condition code, in hardware order (the low nibble of `jcc`, `setcc` and `cmovcc`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cond {
    O,
    No,
    B,
    Ae,
    E,
    Ne,
    Be,
    A,
    S,
    Ns,
    P,
    Np,
    L,
    Ge,
    Le,
    G,
}

impl Cond {
    pub const ALL: [Cond; 16] = {
        use Cond::{A, Ae, B, Be, E, G, Ge, L, Le, Ne, No, Np, Ns, O, P, S};

        [O, No, B, Ae, E, Ne, Be, A, S, Ns, P, Np, L, Ge, Le, G]
    };

    /// The hardware number.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The condition that holds when this one does not.
    #[must_use]
    pub const fn negate(self) -> Cond {
        Cond::ALL[(self as usize) ^ 1]
    }

    /// Every spelling that follows `j`, `set` or `cmov`; the first is the one printed.
    #[must_use]
    pub const fn spellings(self) -> &'static [&'static str] {
        use Cond::{A, Ae, B, Be, E, G, Ge, L, Le, Ne, No, Np, Ns, O, P, S};

        match self {
            O => &["o"],
            No => &["no"],
            B => &["b", "c", "nae"],
            Ae => &["ae", "nb", "nc"],
            E => &["e", "z"],
            Ne => &["ne", "nz"],
            Be => &["be", "na"],
            A => &["a", "nbe"],
            S => &["s"],
            Ns => &["ns"],
            P => &["p", "pe"],
            Np => &["np", "po"],
            L => &["l", "nge"],
            Ge => &["ge", "nl"],
            Le => &["le", "ng"],
            G => &["g", "nle"],
        }
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.spellings()[0]
    }

    /// `set<cc> r/m8`.
    #[inline]
    #[must_use]
    pub const fn set(self) -> Enc {
        base(M0F, 0x90 + self.code()).ext(0).lay(M)
    }

    /// `cmov<cc> r, r/m`.
    #[inline]
    #[must_use]
    pub const fn mov(self) -> Enc {
        Enc::new(Legacy, "CMOV", Np, M0F, 0x40 + self.code())
    }
}
