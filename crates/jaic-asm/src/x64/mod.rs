//! x86-64: operand types, the [`Emit`] trait, the binary encoder's [`Asm`] and the assembly
//! printer [`Text`].
use jaic_object::{RelocKind, SymId};

use crate::{Label, Prec};

mod asm;
mod text;

pub mod block;
pub mod table;
pub use asm::Asm;
pub use text::Text;

/// A general register by hardware number: 0 `rax`, 1 `rcx`, 2 `rdx`, 3 `rbx`, 4 `rsp`, 5 `rbp`,
/// 6 `rsi`, 7 `rdi`, 8 to 15 `r8` to `r15`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Gpr(pub u8);

impl Gpr {
    pub const R10: Gpr = Gpr(10);
    pub const R11: Gpr = Gpr(11);
    pub const R12: Gpr = Gpr(12);
    pub const R13: Gpr = Gpr(13);
    pub const R14: Gpr = Gpr(14);
    pub const R15: Gpr = Gpr(15);
    pub const R8: Gpr = Gpr(8);
    pub const R9: Gpr = Gpr(9);
    pub const RAX: Gpr = Gpr(0);
    pub const RBP: Gpr = Gpr(5);
    pub const RBX: Gpr = Gpr(3);
    pub const RCX: Gpr = Gpr(1);
    pub const RDI: Gpr = Gpr(7);
    pub const RDX: Gpr = Gpr(2);
    pub const RSI: Gpr = Gpr(6);
    pub const RSP: Gpr = Gpr(4);
}

/// An SSE register by hardware number, `xmm0` to `xmm15`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Xmm(pub u8);

/// An operand width in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Size {
    B1,
    B2,
    B4,
    B8,
}

impl Size {
    /// The width in bytes.
    pub fn bytes(self) -> u32 {
        match self {
            Size::B1 => 1,
            Size::B2 => 2,
            Size::B4 => 4,
            Size::B8 => 8,
        }
    }
}

/// The multiplier of an index register.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scale {
    S1,
    S2,
    S4,
    S8,
}

impl Scale {
    /// The multiplier.
    pub fn factor(self) -> u32 {
        1 << (self as u32)
    }
}

/// A condition code, in hardware order (the low nibble of `jcc`).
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
    /// The condition that holds when this one does not.
    #[must_use]
    pub fn negate(self) -> Cond {
        const ALL: [Cond; 16] = [
            Cond::O,
            Cond::No,
            Cond::B,
            Cond::Ae,
            Cond::E,
            Cond::Ne,
            Cond::Be,
            Cond::A,
            Cond::S,
            Cond::Ns,
            Cond::P,
            Cond::Np,
            Cond::L,
            Cond::Ge,
            Cond::Le,
            Cond::G,
        ];

        ALL[(self as usize) ^ 1]
    }
}

/// What a memory operand is relative to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Base {
    Reg(Gpr),
    /// `[rip + sym + disp]`: the emitter records the relocation.
    Rip(SymId),
}

/// `[base + index * scale + disp]`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Mem {
    pub base: Base,
    pub index: Option<(Gpr, Scale)>,
    pub disp: i32,
}

impl Mem {
    /// `[base + disp]`.
    pub fn base(base: Gpr, disp: i32) -> Mem {
        Mem {
            base: Base::Reg(base),
            index: None,
            disp,
        }
    }

    /// `[rip + sym + disp]`.
    pub fn rip(sym: SymId, disp: i32) -> Mem {
        Mem {
            base: Base::Rip(sym),
            index: None,
            disp,
        }
    }
}

/// The two-operand integer operations that share one encoding family, in hardware order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Alu {
    Add,
    Or,
    Adc,
    Sbb,
    And,
    Sub,
    Xor,
    Cmp,
}

/// Shifts and rotates, with the `/digit` of their opcode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shift {
    Rol = 0,
    Ror = 1,
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

/// Scalar float arithmetic.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FArith {
    Add,
    Sub,
    Mul,
    Div,
    Sqrt,
}

/// A memory fence.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fence {
    Load,
    Store,
    Full,
}

/// A prefetch hint.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prefetch {
    T0,
    T1,
    T2,
    Nta,
}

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
    pub(crate) fn keeps_order(self) -> bool {
        matches!(self, Self::Addps | Self::Addpd | Self::Mulps | Self::Mulpd)
    }

    /// Whether the two sources can be swapped with the same result, bit for bit. Float `+` and
    /// `*` cannot: of two NaNs the processor gives the first source's.
    pub(crate) fn commutes(self) -> bool {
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

    /// The mandatory prefix (0 for none) and the opcode after `0F`.
    pub(crate) fn encoding(self) -> (u8, u8) {
        match self {
            Self::Movdqa => (0x66, 0x6f),
            Self::Paddb => (0x66, 0xfc),
            Self::Paddw => (0x66, 0xfd),
            Self::Paddd => (0x66, 0xfe),
            Self::Paddq => (0x66, 0xd4),
            Self::Psubb => (0x66, 0xf8),
            Self::Psubw => (0x66, 0xf9),
            Self::Psubd => (0x66, 0xfa),
            Self::Psubq => (0x66, 0xfb),
            Self::Pmullw => (0x66, 0xd5),
            Self::Pmuludq => (0x66, 0xf4),
            Self::Pand => (0x66, 0xdb),
            Self::Pandn => (0x66, 0xdf),
            Self::Por => (0x66, 0xeb),
            Self::Pxor => (0x66, 0xef),
            Self::Pcmpeqb => (0x66, 0x74),
            Self::Pcmpeqw => (0x66, 0x75),
            Self::Pcmpeqd => (0x66, 0x76),
            Self::Pcmpgtb => (0x66, 0x64),
            Self::Pcmpgtw => (0x66, 0x65),
            Self::Pcmpgtd => (0x66, 0x66),
            Self::Pminub => (0x66, 0xda),
            Self::Pmaxub => (0x66, 0xde),
            Self::Pminsw => (0x66, 0xea),
            Self::Pmaxsw => (0x66, 0xee),
            Self::Punpcklbw => (0x66, 0x60),
            Self::Punpcklwd => (0x66, 0x61),
            Self::Punpckldq => (0x66, 0x62),
            Self::Punpcklqdq => (0x66, 0x6c),
            Self::Punpckhbw => (0x66, 0x68),
            Self::Packuswb => (0x66, 0x67),
            Self::Paddusb => (0x66, 0xdc),
            Self::Addps => (0x00, 0x58),
            Self::Addpd => (0x66, 0x58),
            Self::Subps => (0x00, 0x5c),
            Self::Subpd => (0x66, 0x5c),
            Self::Mulps => (0x00, 0x59),
            Self::Mulpd => (0x66, 0x59),
            Self::Minps => (0x00, 0x5d),
            Self::Minpd => (0x66, 0x5d),
            Self::Maxps => (0x00, 0x5f),
            Self::Maxpd => (0x66, 0x5f),
        }
    }

    /// The mnemonic.
    pub(crate) fn name(self) -> &'static str {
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

/// A packed shift by an immediate, for [`Emit::packed_shift`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PackedShift {
    Psllw,
    Psrlw,
    Psllq,
    Psrlq,
}

/// An extension instruction with register operands, for [`Emit::ext`]. Next to each is what its
/// `dst`, `a` and `b` are; `size` is the operand size (of the data for `Crc32`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExtOp {
    /// `dst = op(a)`; `B2`, `B4` or `B8`, as `Lzcnt` and `Tzcnt`.
    Popcnt,
    Lzcnt,
    Tzcnt,
    /// `dst = op(a)`; `B4` or `B8`, as every operation below up to `Adox`.
    Blsr,
    Blsi,
    Blsmsk,
    /// `dst = !a & b`.
    Andn,
    /// `dst = op(a, b)`: the source, then the control word, index, mask or count.
    Bextr,
    Bzhi,
    Pdep,
    Pext,
    Shlx,
    Shrx,
    Sarx,
    /// `dst = a` rotated right by the immediate.
    Rorx(u8),
    /// `dst:a = rdx * b`, the high half in `dst`.
    Mulx,
    /// `dst` (32 bits, or 64 with `B8` data) accumulates the CRC-32C of `a`, of any size.
    Crc32,
    /// `dst = dst + a + CF` (`Adcx`) or `+ OF` (`Adox`).
    Adcx,
    Adox,
    /// `dst` = the bytes reversed of the memory at the address in `a`; `B2`, `B4` or `B8`.
    MovbeLoad,
    /// The memory at the address in `a` = `dst` with its bytes reversed.
    MovbeStore,
    /// The rest are on `xmm` registers, `size` unused: `dst = op(dst, a)`, one AES round.
    Aesenc,
    Aesenclast,
    Aesdec,
    Aesdeclast,
    /// `dst = op(a)`.
    Aesimc,
    Aeskeygenassist(u8),
    /// `dst` times `a`, the quadwords the immediate picks, without carries.
    Pclmulqdq(u8),
}

/// Whether `value` fits a sign-extended 32-bit immediate, which is what most instructions take.
///
/// ```
/// assert!(jaic_asm::x64::imm32_ok(-1));
/// assert!(!jaic_asm::x64::imm32_ok(1 << 31));
/// ```
pub fn imm32_ok(value: i64) -> bool {
    i32::try_from(value).is_ok()
}

/// What an x86-64 emitter is asked to do. Every method emits exactly one instruction, in the
/// order called, and never fails; an operand the form cannot encode is a precondition violation
/// checked by `debug_assert!`. Sizes: `B1` operands of `Gpr` 4 to 7 mean `spl`..`dil` (a REX
/// prefix is used), never `ah`..`bh`.
pub trait Emit: crate::Code {
    // moves
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr);

    /// The shortest form: `mov r32, imm32` for a non-negative value that fits (it zero-extends),
    /// else the sign-extended or 64-bit immediate. `xor` for 0 is the caller's choice.
    fn mov_ri(&mut self, size: Size, dst: Gpr, imm: i64);

    fn mov_rm(&mut self, size: Size, dst: Gpr, src: &Mem);
    fn mov_mr(&mut self, size: Size, dst: &Mem, src: Gpr);

    /// A store of an immediate; for `B8` the immediate is sign-extended.
    fn mov_mi(&mut self, size: Size, dst: &Mem, imm: i32);

    /// Zero-extends `from` (`B1`, `B2` or `B4`) into the whole of `dst`.
    fn movzx_rr(&mut self, from: Size, dst: Gpr, src: Gpr);

    fn movzx_rm(&mut self, from: Size, dst: Gpr, src: &Mem);

    /// Sign-extends `from` into `to` (`B4` or `B8`, or `B2` from `B1`).
    fn movsx_rr(&mut self, from: Size, to: Size, dst: Gpr, src: Gpr);

    fn movsx_rm(&mut self, from: Size, to: Size, dst: Gpr, src: &Mem);
    fn lea(&mut self, dst: Gpr, src: &Mem);
    // integer
    fn alu_rr(&mut self, op: Alu, size: Size, dst: Gpr, src: Gpr);
    fn alu_ri(&mut self, op: Alu, size: Size, dst: Gpr, imm: i32);
    fn alu_rm(&mut self, op: Alu, size: Size, dst: Gpr, src: &Mem);
    fn alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr);
    fn alu_mi(&mut self, op: Alu, size: Size, dst: &Mem, imm: i32);
    fn test_rr(&mut self, size: Size, a: Gpr, b: Gpr);
    fn test_ri(&mut self, size: Size, a: Gpr, imm: i32);

    /// `B2`, `B4` or `B8` only.
    fn imul_rr(&mut self, size: Size, dst: Gpr, src: Gpr);

    fn imul_rri(&mut self, size: Size, dst: Gpr, src: Gpr, imm: i32);

    /// `rdx:rax = rax * src` (unsigned, then signed).
    fn mul_r(&mut self, size: Size, src: Gpr);

    fn imul_r(&mut self, size: Size, src: Gpr);

    /// `rax = rdx:rax / src`, `rdx` the remainder.
    fn div_r(&mut self, size: Size, src: Gpr);

    fn idiv_r(&mut self, size: Size, src: Gpr);

    /// `cbw`, `cwd`, `cdq` or `cqo` for `B1`, `B2`, `B4`, `B8`.
    fn sign_extend_acc(&mut self, size: Size);

    fn neg_r(&mut self, size: Size, r: Gpr);
    fn not_r(&mut self, size: Size, r: Gpr);
    fn shift_ri(&mut self, op: Shift, size: Size, r: Gpr, count: u8);

    /// By `cl`.
    fn shift_cl(&mut self, op: Shift, size: Size, r: Gpr);

    /// `B4` or `B8`.
    fn bswap(&mut self, size: Size, r: Gpr);

    fn bsf(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn bsr(&mut self, size: Size, dst: Gpr, src: Gpr);
    fn setcc(&mut self, cond: Cond, dst: Gpr);
    fn cmovcc(&mut self, cond: Cond, size: Size, dst: Gpr, src: Gpr);
    // control
    fn jmp(&mut self, to: Label);
    fn jcc(&mut self, cond: Cond, to: Label);
    fn jmp_r(&mut self, r: Gpr);
    fn jmp_m(&mut self, m: &Mem);

    /// A direct call; `kind` is `X64Pc32` or `X64Plt32`.
    fn call_sym(&mut self, sym: SymId, kind: RelocKind);

    fn call_r(&mut self, r: Gpr);
    fn call_m(&mut self, m: &Mem);
    fn ret(&mut self);
    fn push(&mut self, r: Gpr);
    fn pop(&mut self, r: Gpr);
    fn ud2(&mut self);

    /// Instructions already encoded, placed as they are (an `#asm` block).
    fn verbatim(&mut self, bytes: &[u8]);

    fn int3(&mut self);

    /// `bytes` bytes of padding (one instruction of that length, or the assembler's choice).
    fn nop(&mut self, bytes: u8);

    /// `sub rsp, imm32` with a four-byte immediate; returns the token for [`Code::patch_frame`].
    fn sub_rsp_patchable(&mut self) -> u32;

    // symbols: each records a relocation
    /// `lea dst, [rip + sym + addend]`.
    fn lea_sym(&mut self, dst: Gpr, sym: SymId, addend: i32);

    /// `mov dst, [rip + sym@GOTPCREL]`.
    fn mov_got(&mut self, dst: Gpr, sym: SymId);

    // scalar float
    fn fmov_rr(&mut self, p: Prec, dst: Xmm, src: Xmm);
    fn fmov_rm(&mut self, p: Prec, dst: Xmm, src: &Mem);
    fn fmov_mr(&mut self, p: Prec, dst: &Mem, src: Xmm);

    /// `dst = dst op src`.
    fn farith(&mut self, op: FArith, p: Prec, dst: Xmm, src: Xmm);

    /// `ucomis`: compares `a` with `b`.
    fn fcmp(&mut self, p: Prec, a: Xmm, b: Xmm);

    fn fbits_to_gpr(&mut self, p: Prec, dst: Gpr, src: Xmm);
    fn fbits_from_gpr(&mut self, p: Prec, dst: Xmm, src: Gpr);

    /// `int` is `B4` or `B8`.
    fn cvt_int_to_f(&mut self, int: Size, p: Prec, dst: Xmm, src: Gpr);

    fn cvt_f_to_int_trunc(&mut self, p: Prec, int: Size, dst: Gpr, src: Xmm);

    /// Converts a `from` float to the other precision.
    fn cvt_f_to_f(&mut self, from: Prec, dst: Xmm, src: Xmm);

    fn fxor(&mut self, p: Prec, dst: Xmm, src: Xmm);
    fn fand_m(&mut self, p: Prec, dst: Xmm, mask: &Mem);
    fn fxor_m(&mut self, p: Prec, dst: Xmm, mask: &Mem);
    // 16-byte moves for by-value pieces and SSE2 intrinsics
    fn movdqu_rm(&mut self, dst: Xmm, src: &Mem);
    fn movdqu_mr(&mut self, dst: &Mem, src: Xmm);
    fn pmovmskb(&mut self, dst: Gpr, src: Xmm);
    // packed lanes
    fn packed(&mut self, op: Packed, dst: Xmm, src: Xmm);
    fn packed_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8);
    fn packed_shift(&mut self, op: PackedShift, dst: Xmm, count: u8);
    // The same on all 32 bytes of a `ymm` register (VEX.256: AVX2). `dst` is also the first
    // operand, as in the SSE forms. Whoever emits one emits `vzeroupper` before SSE code, a call
    // or a return.
    fn ypacked(&mut self, op: Packed, dst: Xmm, src: Xmm);
    fn ypacked_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8);
    fn ypacked_shift(&mut self, op: PackedShift, dst: Xmm, count: u8);
    fn ymovdqu_rm(&mut self, dst: Xmm, src: &Mem);
    fn ymovdqu_mr(&mut self, dst: &Mem, src: Xmm);

    /// Every `size` lane of `dst` is the low one of `src`.
    fn ybroadcast(&mut self, size: Size, dst: Xmm, src: Xmm);

    /// Both halves of `dst` are the 16 bytes at `src`.
    fn ybroadcast16(&mut self, dst: Xmm, src: &Mem);

    /// `vpshufb`: each byte of `dst` picked from the same half of it by the byte of `order`.
    fn yshufb(&mut self, dst: Xmm, order: Xmm);

    fn ypmovmskb(&mut self, dst: Gpr, src: Xmm);

    /// `vmovd` or `vmovq` from a general register: SSE's `movd` would mix with `ymm` code.
    fn vmov_from_gpr(&mut self, size: Size, dst: Xmm, src: Gpr);

    fn vzeroupper(&mut self);
    // atomics and string instructions
    fn lock_cmpxchg(&mut self, size: Size, dst: &Mem, src: Gpr);
    fn xchg_mr(&mut self, size: Size, dst: &Mem, src: Gpr);
    fn lock_xadd(&mut self, size: Size, dst: &Mem, src: Gpr);
    fn lock_alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr);
    fn rep_movsb(&mut self);
    fn rep_stosb(&mut self);
    // machine instructions
    fn pause(&mut self);
    fn fence(&mut self, kind: Fence);
    fn prefetch(&mut self, hint: Prefetch, m: &Mem);
    fn cpuid(&mut self);
    fn xgetbv(&mut self);
    fn rdtsc(&mut self);
    fn rdtscp(&mut self);
    fn rdrand(&mut self, size: Size, dst: Gpr);
    fn rdseed(&mut self, size: Size, dst: Gpr);
    fn syscall(&mut self);

    /// The extension instruction `op`; `dst`, `a` and `b` are register numbers (see [`ExtOp`],
    /// which also says which are unused and passed as 0).
    fn ext(&mut self, op: ExtOp, size: Size, dst: u8, a: u8, b: u8);

    // x87, for `long double` results in `st(0)`
    /// `fldt m`: pushes the 80-bit extended float at `m` onto the x87 stack.
    fn fld_m80(&mut self, m: &Mem);

    /// `fstpt m`: stores `st(0)` as an 80-bit extended float at `m` and pops it.
    fn fstp_m80(&mut self, m: &Mem);
}
