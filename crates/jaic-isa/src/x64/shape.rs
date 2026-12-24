//! The operands each encoding takes, and the sizes it comes in.
use super::row::{Enc, Layout, Pp, Space, W};
use super::sem::{Alu, B2, Conv, GfOp, KOp, Lane, Op, Sem, Ty, U1, VOp, XOp};

/// How wide an operand is, relative to the instruction's sizes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Width {
    /// The vector length.
    Full,
    Half,
    Quarter,
    Eighth,
    /// The vector length, or 8 bytes for a 128-bit vector (`movddup`'s memory source).
    FullPast16,
    /// The general-purpose operand size.
    Size,
    /// The general-purpose operand size, at least 32 bits.
    AtLeast32,
    /// So many bytes.
    Bytes(u16),
}

impl Width {
    /// The width in bytes at operand size `size` and vector length `length`.
    #[must_use]
    pub fn bytes(self, size: u16, length: u16) -> u16 {
        match self {
            Width::Full => length,
            Width::Half => length / 2,
            Width::Quarter => length / 4,
            Width::Eighth => length / 8,
            Width::FullPast16 if length <= 16 => 8,
            Width::FullPast16 => length,
            Width::Size => size,
            Width::AtLeast32 => size.max(4),
            Width::Bytes(n) => n,
        }
    }
}

/// What a register operand is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Gpr,
    /// `mm`, `xmm`, `ymm` or `zmm` by its width.
    Vec,
    Mask,
}

/// One operand, in the order `#asm` and Intel syntax write them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arg {
    Reg(Class, Width),
    RegMem(Class, Width, Width),
    Mem(Width),
    /// An immediate of so many bytes.
    Imm(u8),
    /// The count in `cl`.
    Cl,
    /// A shift by one, not encoded.
    One,
    /// A memory operand indexed by a vector: index width, element bytes.
    Vsib(Width, u16),
}

use Arg::{Cl, Imm, Mem, One, Reg, RegMem, Vsib};
use Class::{Gpr, Mask, Vec as V};
use Width::{AtLeast32, Bytes, Eighth, Full, FullPast16, Half, Quarter, Size};

const R: Arg = Reg(Gpr, Size);
const RM: Arg = RegMem(Gpr, Size, Size);
const R32: Arg = Reg(Gpr, AtLeast32);
const K: Arg = Reg(Mask, Bytes(8));
const VV: Arg = Reg(V, Full);
const VM: Arg = RegMem(V, Full, Full);
const X: Arg = Reg(V, Bytes(16));

/// An xmm register or memory of `bytes`.
const fn xm(bytes: u16) -> Arg {
    RegMem(V, Bytes(16), Bytes(bytes))
}

const fn gpr(bytes: u16) -> Arg {
    Reg(Gpr, Bytes(bytes))
}

/// The general-purpose operand sizes (bytes) this encoding comes in.
#[must_use]
pub fn sizes(sem: Sem, enc: &Enc) -> &'static [u16] {
    let vex = enc.space == Space::Vex;

    match sem {
        Sem::Core(op) => match op {
            Op::Setcc(_) => &[1],
            Op::Movzx | Op::Movsx if enc.op == 0x63 => &[8],
            Op::Movzx | Op::Movsx if enc.op & 1 == 1 => &[4, 8],
            Op::Movzx | Op::Movsx | Op::Lea | Op::Movbe | Op::Cmovcc(_) => &[2, 4, 8],
            Op::Bsf | Op::Bsr | Op::Popcnt | Op::Tzcnt | Op::Lzcnt => &[2, 4, 8],
            Op::Bt(_) | Op::Rdrand | Op::Rdseed => &[2, 4, 8],
            Op::Mov if enc.layout == Layout::O => &[8],
            Op::Mov if enc.op == 0xc3 => &[4, 8],
            Op::Bswap | Op::Blsr | Op::Blsi | Op::Blsmsk => &[4, 8],
            Op::Imul if enc.op != 0xf7 => &[2, 4, 8],
            Op::Alu(_) if enc.op == 0x83 => &[2, 4, 8],
            Op::Nop
            | Op::Int3
            | Op::Fence(_)
            | Op::Pause
            | Op::SetCarry(_)
            | Op::Rdtsc
            | Op::Rdtscp
            | Op::Cpuid
            | Op::Syscall => &[4],
            _ => &[1, 2, 4, 8],
        },
        Sem::Scalar(op) => match op {
            XOp::Div(_) | XOp::RotateCarry(_) | XOp::Crc32 => &[1, 2, 4, 8],
            XOp::DoubleShift(_) => &[2, 4, 8],
            XOp::CmpxchgPair(ty) => {
                if ty == Ty::I64 {
                    &[16]
                } else {
                    &[8]
                }
            }
            XOp::Mulx
            | XOp::AddCarry(_)
            | XOp::Andn
            | XOp::Bextr
            | XOp::Bzhi
            | XOp::Pdep
            | XOp::Pext
            | XOp::ShiftX(_)
            | XOp::Rorx => &[4, 8],
            XOp::Rdpid => &[8],
            XOp::Str(..) => &[1, 2, 4, 8],
            _ => &[4],
        },
        Sem::Mask(..) => &[4],
        Sem::Vector(op) => match op {
            VOp::MovScalarInt(n) => {
                if n == 8 {
                    &[8]
                } else {
                    &[4]
                }
            }
            VOp::Cvt(Conv::GprToScalar(..) | Conv::ScalarToGpr(..)) => &[4, 8],
            VOp::Broadcast(8) if !vex && enc.op == 0x7c => &[8],
            VOp::Pinsr(Ty::I64) | VOp::Pextr(Ty::I64) => &[8],
            _ => &[4],
        },
    }
}

/// The vector lengths (bytes) this encoding comes in; 8 is the MMX form.
#[must_use]
pub fn lengths(sem: Sem, enc: &Enc) -> &'static [u16] {
    let Sem::Vector(op) = sem else {
        return &[16];
    };
    let space = enc.space;
    let all: &[u16] = match space {
        Space::Legacy => &[16],
        Space::Vex => &[16, 32],
        Space::Evex => &[16, 32, 64],
    };

    match op {
        VOp::MovScalarInt(_)
        | VOp::MovScalarFloat(_)
        | VOp::Lanes(.., true)
        | VOp::Sqrt(_, true)
        | VOp::Unary(.., true)
        | VOp::Round(_, true)
        | VOp::Fma(.., true)
        | VOp::FCmp(_, true)
        | VOp::Comis(_)
        | VOp::Pinsr(_)
        | VOp::Pextr(_)
        | VOp::Insertps
        | VOp::Extractps
        | VOp::MovHalf(_)
        | VOp::Movhlps
        | VOp::Movlhps
        | VOp::Phminposuw
        | VOp::Pcmpstr(..)
        | VOp::Sha(_)
        | VOp::Aes(super::sem::AesOp::Imc | super::sem::AesOp::KeygenAssist)
        | VOp::Dp(Ty::F64)
        | VOp::Cvt(Conv::ScalarFloat(..) | Conv::GprToScalar(..) | Conv::ScalarToGpr(..)) => &[16],
        VOp::Nop => &[16],
        VOp::Perm2x128 => &[32],
        // `vbroadcastsd`, `vbroadcastf128` and the like fill at least twice their source.
        VOp::Broadcast(8) if enc.op == 0x19 && enc.space == Space::Vex => &[32],
        VOp::Broadcast(8) if enc.op == 0x19 => &[32, 64],
        VOp::Broadcast(16) if space == Space::Vex => &[32],
        VOp::Broadcast(16) => &[32, 64],
        VOp::Broadcast(32) => &[64],
        VOp::Insert(16, _) | VOp::Extract(16, _) => {
            if space == Space::Vex {
                &[32]
            } else {
                &[32, 64]
            }
        }
        VOp::Insert(..) | VOp::Extract(..) => &[64],
        VOp::Shuf128(_) => &[32, 64],
        VOp::Perm(Ty::I32 | Ty::I64) if space == Space::Vex => &[32],
        VOp::Perm(Ty::I32 | Ty::I64) => &[32, 64],
        _ => all,
    }
}

/// The operands of one encoding, at vector length `length`.
#[must_use]
pub fn operands(sem: Sem, enc: &Enc) -> Vec<Arg> {
    match sem {
        Sem::Core(op) => core(op, enc),
        Sem::Scalar(op) => scalar(op, enc),
        Sem::Mask(op, ty) => mask(op, ty, enc),
        Sem::Vector(op) => vector(op, enc),
    }
}

/// `r/m, r` or `r, r/m` by the layout.
fn pair(enc: &Enc) -> Vec<Arg> {
    if enc.layout == Layout::Mr {
        vec![RM, R]
    } else {
        vec![R, RM]
    }
}

/// An immediate as wide as the operand, at most 4 bytes.
const IMM_Z: Arg = Imm(0);
const IMM8: Arg = Imm(1);

/// The three forms of a shift count.
fn count(enc: &Enc) -> Vec<Arg> {
    match enc.op {
        0xd1 => vec![RM, One],
        0xd3 => vec![RM, Cl],
        _ => vec![RM, IMM8],
    }
}

fn core(op: Op, enc: &Enc) -> Vec<Arg> {
    match op {
        Op::Mov => match enc.op {
            0x89 => vec![RM, R],
            0x8b => vec![R, RM],
            0xc7 => vec![RM, IMM_Z],
            0xc3 => vec![Mem(Size), R],
            _ => vec![R, Imm(8)],
        },
        Op::Movbe => {
            if enc.op == 0xf0 {
                vec![R, Mem(Size)]
            } else {
                vec![Mem(Size), R]
            }
        }
        Op::Movzx | Op::Movsx => {
            let source = match enc.op {
                0x63 => 4,
                other if other & 1 == 1 => 2,
                _ => 1,
            };
            vec![R, RegMem(Gpr, Bytes(source), Bytes(source))]
        }
        Op::Lea => vec![R, Mem(Size)],
        Op::Xchg | Op::Xadd | Op::Cmpxchg => vec![RM, R],
        Op::Alu(Alu::Test) if enc.op == 0x85 => vec![RM, R],
        Op::Alu(_) => match enc.op {
            0x83 => vec![RM, IMM8],
            0x81 | 0xf7 => vec![RM, IMM_Z],
            _ => pair(enc),
        },
        Op::Inc | Op::Dec | Op::Neg | Op::Not | Op::Mul => vec![RM],
        Op::Imul => match enc.op {
            0xf7 => vec![RM],
            0x6b => vec![R, RM, IMM8],
            0x69 => vec![R, RM, IMM_Z],
            _ => vec![R, RM],
        },
        Op::Shift(_) => count(enc),
        Op::Bt(_) => {
            if enc.op == 0xba {
                vec![RM, IMM8]
            } else {
                vec![RM, R]
            }
        }
        Op::Bsf | Op::Bsr | Op::Popcnt | Op::Tzcnt | Op::Lzcnt | Op::Cmovcc(_) => vec![R, RM],
        Op::Blsr | Op::Blsi | Op::Blsmsk => vec![R, RM],
        Op::Bswap | Op::Rdrand | Op::Rdseed => vec![R],
        Op::Setcc(_) => vec![RM],
        Op::Nop
        | Op::Int3
        | Op::Fence(_)
        | Op::Pause
        | Op::SetCarry(_)
        | Op::Rdtsc
        | Op::Rdtscp
        | Op::Cpuid
        | Op::Syscall => vec![],
    }
}

fn scalar(op: XOp, enc: &Enc) -> Vec<Arg> {
    match op {
        XOp::Div(_) => vec![RM],
        XOp::DoubleShift(_) => {
            if enc.imm == 1 {
                vec![RM, R, IMM8]
            } else {
                vec![RM, R, Cl]
            }
        }
        XOp::RotateCarry(_) => count(enc),
        XOp::Mulx | XOp::Andn | XOp::Pdep | XOp::Pext => vec![R, R, RM],
        XOp::Bextr | XOp::Bzhi | XOp::ShiftX(_) => vec![R, RM, R],
        XOp::AddCarry(_) => vec![R, RM],
        XOp::Rorx => vec![R, RM, IMM8],
        XOp::Crc32 => vec![R32, RM],
        XOp::Hint => vec![Mem(Bytes(1))],
        XOp::CmpxchgPair(_) => vec![Mem(Size)],
        XOp::Int => vec![IMM8],
        XOp::Stmxcsr | XOp::Ldmxcsr => vec![Mem(Bytes(4))],
        XOp::Rdpid => vec![gpr(8)],
        XOp::WidenA(_)
        | XOp::SignFill(_)
        | XOp::Lahf
        | XOp::Sahf
        | XOp::Xlat
        | XOp::Direction(_)
        | XOp::Str(..)
        | XOp::Xgetbv => vec![],
    }
}

/// `ty`'s size is the number of mask bytes.
fn mask(op: KOp, ty: Ty, enc: &Enc) -> Vec<Arg> {
    let gpr_width = if enc.w == super::row::W::W1 && enc.pp == super::row::Pp::F2 {
        8
    } else {
        4
    };

    match op {
        KOp::Mov => match enc.op {
            0x90 => vec![K, RegMem(Mask, Bytes(8), Bytes(element(ty)))],
            0x91 => vec![Mem(Bytes(element(ty))), K],
            0x92 => vec![K, gpr(gpr_width)],
            _ => vec![gpr(gpr_width), K],
        },
        KOp::Not | KOp::OrTest | KOp::Test => vec![K, K],
        KOp::ShiftLeft | KOp::ShiftRight => vec![K, K, IMM8],
        KOp::Bin(_) | KOp::AndNot | KOp::Xnor | KOp::Add | KOp::Unpack => vec![K, K, K],
    }
}

/// `dst, src` for the legacy form, `dst, a, b` for VEX and EVEX.
fn two_sources(enc: &Enc, dst: Arg, last: Arg) -> Vec<Arg> {
    if enc.space == Space::Legacy {
        vec![dst, last]
    } else {
        // A compare into a mask takes its first source like its second.
        let first = match (dst, last) {
            (Reg(Mask, _), RegMem(class, width, _)) => Reg(class, width),
            _ => dst,
        };
        vec![dst, first, last]
    }
}

fn with_imm(mut args: Vec<Arg>) -> Vec<Arg> {
    args.push(IMM8);
    args
}

/// Swaps a load form into the store form of the same operands.
fn stored(enc: &Enc, load: Vec<Arg>) -> Vec<Arg> {
    let mut args = load;

    if enc.layout == Layout::Mr {
        args.reverse();
    }

    args
}

fn element(ty: Ty) -> u16 {
    u16::try_from(ty.numeric_size()).unwrap_or(8)
}

/// The scalar or packed memory operand of a float instruction.
fn float(ty: Ty, scalar: bool) -> Arg {
    if scalar {
        xm(element(ty))
    } else {
        VM
    }
}

/// The part of a vector `narrow` elements of `wide` ones make.
fn fraction(narrow: Ty, wide: Ty) -> Width {
    match wide.numeric_size() / narrow.numeric_size() {
        2 => Half,
        4 => Quarter,
        _ => Eighth,
    }
}

/// A vector of `fraction` of the length, held in an xmm register at least.
fn part(fraction: Width, mem: Width) -> Arg {
    RegMem(V, fraction, mem)
}

fn vector(op: VOp, enc: &Enc) -> Vec<Arg> {
    let legacy = enc.space == Space::Legacy;
    let evex = enc.space == Space::Evex;

    match op {
        VOp::Move => match enc.op {
            // `movnt*` store only; `lddqu` and `movntdqa` load only.
            0xe7 | 0x2b => vec![Mem(Full), VV],
            0xf0 | 0x2a => vec![VV, Mem(Full)],
            _ => stored(enc, vec![VV, VM]),
        },
        VOp::MovScalarInt(n) => {
            let bytes = u16::try_from(n).unwrap_or(8);

            match (enc.op, enc.pp) {
                (0x6e, _) => vec![X, RegMem(Gpr, Bytes(bytes), Bytes(bytes))],
                (0x7e, super::row::Pp::F3) => vec![X, xm(8)],
                (0x7e, _) => vec![RegMem(Gpr, Bytes(bytes), Bytes(bytes)), X],
                _ => vec![xm(8), X],
            }
        }
        VOp::MovScalarFloat(ty) => {
            // Between registers these merge, so `v` takes three; with memory, two.
            stored(enc, vec![X, Mem(Bytes(element(ty)))])
        }
        VOp::Broadcast(n) => {
            let bytes = u16::try_from(n).unwrap_or(32);

            match enc.op {
                0x7a..=0x7c => vec![VV, gpr(bytes.max(4))],
                // Chunk broadcasts take memory only for the 128 and 256-bit sources of VEX.
                _ if bytes >= 16 => vec![VV, Mem(Bytes(bytes))],
                _ => vec![VV, xm(bytes)],
            }
        }
        VOp::Lanes(_, ty, scalar) => {
            let compares = matches!(
                op,
                VOp::Lanes(super::sem::Lane::CmpEq | super::sem::Lane::CmpGt, ..)
            );
            let dst = if compares && evex {
                K
            } else {
                VV
            };

            two_sources(enc, dst, float(ty, scalar))
        }
        VOp::Sqrt(ty, scalar) => {
            if scalar {
                two_sources(enc, X, xm(element(ty)))
            } else {
                vec![VV, VM]
            }
        }
        VOp::Abs(_) | VOp::CvtDq(_) | VOp::Phminposuw | VOp::Ptest | VOp::Dup(_) => {
            if matches!(op, VOp::Dup(super::sem::DupKind::Low64)) {
                vec![VV, RegMem(V, Full, FullPast16)]
            } else {
                vec![VV, VM]
            }
        }
        VOp::Shift(..) => {
            if enc.imm == 1 {
                if legacy {
                    vec![VV, IMM8]
                } else {
                    let source = if evex {
                        VM
                    } else {
                        VV
                    };
                    vec![VV, source, IMM8]
                }
            } else {
                two_sources(enc, VV, xm(16))
            }
        }
        VOp::Pshufd | VOp::ShufHalf(_) | VOp::PermilImm(_) if enc.imm == 1 => {
            vec![VV, VM, IMM8]
        }
        VOp::Perm(_) if enc.imm == 1 => vec![VV, VM, IMM8],
        VOp::Shufps | VOp::Shufpd => with_imm(two_sources(enc, VV, VM)),
        VOp::Palignr | VOp::Mpsadbw | VOp::Dp(_) | VOp::BlendImm(_) | VOp::Pclmul(_) => {
            with_imm(two_sources(enc, VV, VM))
        }
        VOp::Valign(_) | VOp::Shuf128(_) | VOp::Ternlog(_) | VOp::Perm2x128 => {
            with_imm(vec![VV, VV, VM])
        }
        VOp::Movmsk(_) => vec![gpr(4), VV],
        VOp::Gather(index, size) => gather(enc, index, size),
        VOp::Scatter(index, size) => {
            let size = u16::try_from(size).unwrap_or(8);
            let (data, indices) = gather_widths(index, u64::from(size));

            vec![Vsib(indices, size), Reg(V, data)]
        }
        VOp::Nop => vec![],
        VOp::RotImm(..) => vec![VV, VM, IMM8],
        VOp::Unary(u, ty, scalar) => match u {
            U1::Popcnt | U1::Lzcnt | U1::Conflict => vec![VV, VM],
            U1::Rcp | U1::Rsqrt => {
                if scalar {
                    two_sources(enc, X, xm(element(ty)))
                } else {
                    vec![VV, VM]
                }
            }
        },
        VOp::Round(ty, scalar) => {
            if scalar {
                with_imm(two_sources(enc, X, xm(element(ty))))
            } else {
                vec![VV, VM, IMM8]
            }
        }
        VOp::Fma(_, _, ty, scalar) => vec![VV, VV, float(ty, scalar)],
        VOp::Bin(B2::Rolv | B2::Rorv, _) => vec![VV, VV, VM],
        VOp::Bin(..)
        | VOp::Horizontal(..)
        | VOp::AddSub(_)
        | VOp::Pmaddwd
        | VOp::Pmaddubsw
        | VOp::Psadbw
        | VOp::MulEven(_)
        | VOp::Unpack(..)
        | VOp::Pshufb
        | VOp::Pack(..)
        | VOp::Madd52(_)
        | VOp::DotAcc(_)
        | VOp::Aes(
            super::sem::AesOp::Enc
            | super::sem::AesOp::EncLast
            | super::sem::AesOp::Dec
            | super::sem::AesOp::DecLast,
        ) => two_sources(enc, VV, VM),
        VOp::Aes(super::sem::AesOp::Imc) => vec![X, xm(16)],
        VOp::Aes(super::sem::AesOp::KeygenAssist) => vec![X, xm(16), IMM8],
        VOp::ByteShift(_) => {
            if legacy {
                vec![VV, IMM8]
            } else {
                let source = if evex {
                    VM
                } else {
                    VV
                };
                vec![VV, source, IMM8]
            }
        }
        // The legacy blend's selector is `xmm0`, unwritten.
        VOp::BlendVar(_) => {
            if legacy {
                vec![VV, VM]
            } else {
                vec![VV, VV, VM, VV]
            }
        }
        VOp::BlendMask(_) => vec![VV, VV, VM],
        VOp::Perm(_) | VOp::PermTwo(..) | VOp::PermilImm(_) => vec![VV, VV, VM],
        VOp::Pshufd | VOp::ShufHalf(_) => vec![VV, VM, IMM8],
        VOp::Insert(chunk, _) => {
            let chunk = u16::try_from(chunk).unwrap_or(32);
            vec![VV, VV, RegMem(V, Bytes(chunk), Bytes(chunk)), IMM8]
        }
        VOp::Extract(chunk, _) => {
            let chunk = u16::try_from(chunk).unwrap_or(32);
            vec![RegMem(V, Bytes(chunk), Bytes(chunk)), VV, IMM8]
        }
        VOp::Pinsr(ty) => {
            let source = RegMem(Gpr, Bytes(element(ty).max(4)), Bytes(element(ty)));
            with_imm(two_sources_keeping(enc, X, source))
        }
        VOp::Pextr(ty) => {
            let width = element(ty).max(4);

            // The old `pextrw` (`0F C5`) takes registers only.
            if enc.op == 0xc5 {
                vec![gpr(width), X, IMM8]
            } else {
                vec![RegMem(Gpr, Bytes(width), Bytes(element(ty))), X, IMM8]
            }
        }
        VOp::Insertps => with_imm(two_sources(enc, X, xm(4))),
        VOp::Extractps => vec![RegMem(Gpr, Bytes(4), Bytes(4)), X, IMM8],
        VOp::MovHalf(_) => {
            if enc.layout == Layout::Mr {
                vec![Mem(Bytes(8)), X]
            } else {
                two_sources(enc, X, Mem(Bytes(8)))
            }
        }
        VOp::Movhlps | VOp::Movlhps => two_sources(enc, X, X),
        VOp::Extend(from, to, _) => vec![VV, part(fraction(from, to), fraction(from, to))],
        VOp::Narrow(from, to, _) => vec![part(fraction(to, from), fraction(to, from)), VV],
        VOp::Cvt(conv) => convert(enc, conv),
        VOp::Comis(ty) => vec![X, xm(element(ty))],
        VOp::FCmp(ty, scalar) => {
            let dst = if evex {
                K
            } else {
                VV
            };

            if scalar {
                with_imm(two_sources(enc, dst, xm(element(ty))))
            } else {
                with_imm(two_sources(enc, dst, VM))
            }
        }
        VOp::IntCmp(..) => vec![K, VV, VM, IMM8],
        VOp::Testm(..) => vec![K, VV, VM],
        VOp::MaskToVec(_) => vec![VV, K],
        VOp::VecToMask(_) => vec![K, VV],
        VOp::BroadcastMask(_) => vec![VV, K],
        VOp::Compress(_) => vec![VM, VV],
        VOp::Expand(_) => vec![VV, VM],
        VOp::Pcmpstr(..) => vec![X, xm(16), IMM8],
        VOp::Half(to_half) => {
            if to_half {
                vec![part(Half, Half), VV, IMM8]
            } else {
                vec![VV, part(Half, Half)]
            }
        }
        VOp::Sha(sha) => {
            if sha == super::sem::ShaOp::Sha1Rnds4 {
                vec![X, xm(16), IMM8]
            } else {
                vec![X, xm(16)]
            }
        }
        VOp::Gf(gf) => {
            if gf == super::sem::GfOp::Mul {
                two_sources(enc, VV, VM)
            } else {
                with_imm(two_sources(enc, VV, VM))
            }
        }
        VOp::MaskMov(_) => stored(enc, vec![VV, VV, Mem(Full)]),
    }
}

/// Like [`two_sources`] where the last source is not of the destination's class.
fn two_sources_keeping(enc: &Enc, dst: Arg, last: Arg) -> Vec<Arg> {
    if enc.space == Space::Legacy {
        vec![dst, last]
    } else {
        vec![dst, dst, last]
    }
}

/// Data and index widths of a gather or scatter.
fn gather_widths(index: u64, size: u64) -> (Width, Width) {
    match (index, size) {
        (4, 8) => (Full, Half),
        (8, 4) => (Half, Full),
        _ => (Full, Full),
    }
}

fn gather(enc: &Enc, index: u64, size: u64) -> Vec<Arg> {
    let (data, indices) = gather_widths(index, size);
    let size = u16::try_from(size).unwrap_or(8);

    if enc.space == Space::Evex {
        vec![Reg(V, data), Vsib(indices, size)]
    } else {
        vec![Reg(V, data), Vsib(indices, size), Reg(V, data)]
    }
}

fn convert(enc: &Enc, conv: Conv) -> Vec<Arg> {
    match conv {
        Conv::IntToFloat(from, to, _) | Conv::FloatToInt(from, to, ..) => resized(from, to),
        Conv::FloatToFloat(from, to) => resized(from, to),
        Conv::ScalarFloat(from, _) => two_sources(enc, X, xm(element(from))),
        Conv::GprToScalar(..) => two_sources_keeping(enc, X, RegMem(Gpr, Size, Size)),
        Conv::ScalarToGpr(from, ..) => vec![R, xm(element(from))],
    }
}

/// `dst, src` of a lane-by-lane conversion: the narrower side uses half the length.
fn resized(from: Ty, to: Ty) -> Vec<Arg> {
    match from.numeric_size().cmp(&to.numeric_size()) {
        std::cmp::Ordering::Less => vec![VV, part(Half, Half)],
        std::cmp::Ordering::Equal => vec![VV, VM],
        std::cmp::Ordering::Greater => vec![Reg(V, Half), VM],
    }
}

/// What a write mask may do to an instruction's result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Masking {
    None,
    /// Lanes with a clear bit keep what was there.
    Merge,
    /// Those, or `{z}` makes them zero.
    Zero,
}

/// The write mask an encoding takes.
#[must_use]
pub fn masking(sem: Sem, enc: &Enc) -> Masking {
    let Sem::Vector(op) = sem else {
        return Masking::None;
    };

    // Only the `EVEX` prefix has the three bits that name the mask.
    if enc.space != Space::Evex {
        return Masking::None;
    }

    match op {
        VOp::FCmp(..)
        | VOp::IntCmp(..)
        | VOp::Testm(..)
        | VOp::Lanes(Lane::CmpEq | Lane::CmpGt, ..)
        | VOp::Gather(..)
        | VOp::Scatter(..) => Masking::Merge,
        // The streaming loads and stores move the whole line.
        VOp::Move if matches!(enc.op, 0xe7 | 0x2a | 0x2b) => Masking::None,
        VOp::Aes(_)
        | VOp::Comis(_)
        | VOp::Cvt(Conv::GprToScalar(..) | Conv::ScalarToGpr(..))
        | VOp::MovScalarInt(_)
        | VOp::MovHalf(_)
        | VOp::Insertps
        | VOp::Extractps
        | VOp::Pinsr(_)
        | VOp::Pextr(_)
        | VOp::Psadbw
        | VOp::ByteShift(_)
        | VOp::Pclmul(_)
        | VOp::Movhlps
        | VOp::Movlhps
        | VOp::BroadcastMask(_)
        | VOp::MaskToVec(_)
        | VOp::VecToMask(_) => Masking::None,
        _ => Masking::Zero,
    }
}

/// The bytes of the element an encoding can broadcast from memory, or 0.
#[must_use]
pub fn broadcast_element(sem: Sem, enc: &Enc) -> u16 {
    let Sem::Vector(op) = sem else {
        return 0;
    };

    if enc.space != Space::Evex {
        return 0;
    }

    let wide = |ty: Ty| ty.numeric_size() >= 4;
    let broadcasts = match op {
        VOp::Lanes(_, ty, scalar) | VOp::Unary(_, ty, scalar) => !scalar && wide(ty),
        VOp::FCmp(_, scalar) | VOp::Sqrt(_, scalar) | VOp::Round(_, scalar) => !scalar,
        VOp::Fma(.., scalar) => !scalar,
        // The count of a shift by a register is a whole `xmm`.
        VOp::Shift(_, ty) => enc.imm == 1 && wide(ty),
        VOp::Abs(ty)
        | VOp::Bin(_, ty)
        | VOp::IntCmp(ty, ..)
        | VOp::Testm(ty, _)
        | VOp::Perm(ty)
        | VOp::PermTwo(ty, _)
        | VOp::Unpack(_, ty)
        | VOp::Pack(ty, _)
        | VOp::Ternlog(ty)
        | VOp::BlendMask(ty) => wide(ty),
        VOp::Cvt(Conv::IntToFloat(..) | Conv::FloatToInt(..) | Conv::FloatToFloat(..))
        | VOp::CvtDq(_)
        | VOp::Pshufd
        | VOp::Shufps
        | VOp::Shufpd
        | VOp::PermilImm(_)
        | VOp::Valign(_)
        | VOp::Shuf128(_)
        | VOp::RotImm(..)
        | VOp::Madd52(_)
        | VOp::DotAcc(_)
        | VOp::MulEven(_)
        | VOp::Gf(GfOp::Affine(_)) => true,
        _ => false,
    };

    match (broadcasts, enc.w) {
        (false, _) => 0,
        (true, W::W1) => 8,
        (true, _) => 4,
    }
}

/// The alignment the processor demands of the memory operand, or 0.
#[must_use]
pub fn alignment(sem: Sem, enc: &Enc, length: u16) -> u16 {
    if let Sem::Scalar(XOp::CmpxchgPair(Ty::I64)) = sem {
        return 16;
    }

    let Sem::Vector(op) = sem else {
        return 0;
    };
    // The moves that say "aligned" demand it under every prefix.
    let aligned_move = matches!(op, VOp::Move)
        && match enc.op {
            0x28 | 0x29 | 0x2a | 0x2b | 0xe7 => true,
            0x6f | 0x7f => enc.pp == Pp::P66,
            _ => false,
        };

    if aligned_move {
        return length;
    }

    // A legacy instruction's 16-byte operand must be aligned, the unaligned moves and the
    // string compares apart. The `VEX` and `EVEX` forms take any address.
    let unaligned = matches!(op, VOp::Move | VOp::Pcmpstr(..));
    let whole = operands(sem, enc)
        .iter()
        .any(|arg| matches!(arg, Arg::Mem(w) | Arg::RegMem(_, _, w) if w.bytes(4, length) == 16));

    if enc.space == Space::Legacy && length == 16 && whole && !unaligned {
        16
    } else {
        0
    }
}

/// The bytes of one element of the memory operand, when a write mask keeps the processor from
/// touching the unselected ones; 0 when the operand is read whole.
#[must_use]
pub fn memory_element(sem: Sem, enc: &Enc) -> u16 {
    let Sem::Vector(op) = sem else {
        return 0;
    };

    match op {
        VOp::Move => match (enc.op, enc.pp) {
            (0x6f | 0x7f, Pp::F2) => {
                if enc.w == W::W1 {
                    2
                } else {
                    1
                }
            }
            _ => {
                if enc.w == W::W1 {
                    8
                } else {
                    4
                }
            }
        },
        // The logic operations take their lane from the prefix, not from their type.
        VOp::Lanes(Lane::And | Lane::Or | Lane::Xor | Lane::AndNot, ..) | VOp::Ternlog(_) => {
            if enc.w == W::W1 {
                8
            } else {
                4
            }
        }
        VOp::Broadcast(n) => {
            let widest = if enc.w == W::W1 {
                8
            } else {
                4
            };
            u16::try_from(n).map_or(widest, |n| n.min(widest))
        }
        // A shift count in memory is one value for every lane, and the conflict test reads
        // across lanes.
        VOp::Shift(..) if enc.imm == 0 => 0,
        VOp::Unary(U1::Conflict, ..) => 0,
        VOp::CvtDq(_) | VOp::DotAcc(_) => 4,
        VOp::MulEven(_) | VOp::Madd52(_) => 8,
        VOp::Gf(GfOp::Mul) => 1,
        VOp::RotImm(..) => {
            if enc.w == W::W1 {
                8
            } else {
                4
            }
        }
        VOp::Lanes(_, ty, _)
        | VOp::Sqrt(ty, _)
        | VOp::Abs(ty)
        | VOp::Shift(_, ty)
        | VOp::Bin(_, ty)
        | VOp::Unary(_, ty, _)
        | VOp::Round(ty, _)
        | VOp::Fma(_, _, ty, _)
        | VOp::FCmp(ty, _)
        | VOp::IntCmp(ty, ..)
        | VOp::Testm(ty, _)
        | VOp::BlendMask(ty)
        | VOp::MovScalarFloat(ty)
        | VOp::Expand(ty)
        | VOp::Compress(ty)
        | VOp::Extend(ty, ..)
        | VOp::Narrow(_, ty, _) => element(ty),
        VOp::Cvt(Conv::IntToFloat(from, ..) | Conv::FloatToInt(from, ..)) => element(from),
        VOp::Cvt(Conv::FloatToFloat(from, _) | Conv::ScalarFloat(from, _)) => element(from),
        VOp::Half(_) => 2,
        // Shuffles, permutes, packs and the like read the whole operand whatever the mask.
        _ => 0,
    }
}
