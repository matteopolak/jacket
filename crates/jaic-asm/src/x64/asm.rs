//! The binary encoder: `impl Emit for Asm`, checked against `llvm-mc` fixtures
//! (`tests/fixtures/x64.txt`). Integer instructions take their bytes from the rows of
//! `jaic_isa::x64`; the rest is written here from the Intel and AMD manuals.
//!
//! Every method writes one instruction in its shortest form: an 8-bit immediate or displacement
//! when the value fits, `mov r32, imm32` for a value that zero-extends, the accumulator forms
//! (`add eax, imm32`), and no REX prefix unless a bit of it is needed. Jumps to labels are always
//! the 32-bit form: a forward jump cannot shrink once written.
use jaic_isa::x64::{self as isa, Enc, Map, NO_EXT, Pp, W};
use jaic_object::{RelocKind, SymId};

use super::{
    Alu, Base, Cond, Emit, ExtOp, FArith, Fence, Gpr, Mem, Packed, PackedImm, PackedShift,
    Prefetch, Shift, Size, UnaryOp, Xmm,
};
use crate::{AsmError, Code, CodeBuf, FixupKind, Label, Prec, Product};

mod modrm;
mod vex;

use modrm::{modrm_mem, put_short};

/// The x86-64 encoder: writes machine code into its [`CodeBuf`].
#[derive(Default)]
pub struct Asm {
    pub buf: CodeBuf,
}

/// The `r/m` operand of an instruction: a register or a memory reference.
#[derive(Clone, Copy)]
enum Rm<'a> {
    Reg(u8),
    Mem(&'a Mem),
}

/// Whether byte register `r` needs a REX prefix to be `spl`..`dil` and not `ah`..`bh`.
fn rex8(size: Size, r: Gpr) -> bool {
    size == Size::B1 && (4..8).contains(&r.0)
}

/// The opcode of the byte form (`even`) or of the wide form (`even | 1`).
fn pick(size: Size, even: u8) -> u8 {
    if size == Size::B1 {
        even
    } else {
        even | 1
    }
}

/// The opcode of a row for `size`: the byte form is one below the row's.
#[inline(always)]
fn opcode(enc: Enc, size: Size) -> u8 {
    if size == Size::B1 && enc.byte {
        enc.op - 1
    } else {
        enc.op
    }
}

/// The immediate bytes of a row for `size`: a full immediate is as wide as the operand, up to 4.
#[inline(always)]
fn imm_len(enc: Enc, size: Size) -> usize {
    if enc.imm == 4 {
        size.bytes().min(4) as usize
    } else {
        enc.imm as usize
    }
}

/// The mandatory prefix of a scalar float instruction.
fn sp(p: Prec) -> u8 {
    match p {
        Prec::F32 => 0xf3,
        Prec::F64 => 0xf2,
    }
}

impl Asm {
    /// A new encoder with an empty buffer.
    pub fn new() -> Asm {
        Asm::default()
    }

    /// The bytes [`Asm::raw`] makes, then `imm` (its first `imm_len` bytes), for the common
    /// forms only: at most one prefix `pre` (0 for none), a one- or two-byte opcode `op`, REX.W
    /// when `w` and no forced REX, and as `rm` a register or a base register and displacement
    /// (no index, no `rsp`/`r12` base, which take a SIB byte, and not `rip`-relative). `false`,
    /// with nothing written, for any other operand: the caller takes the general path.
    #[inline(always)]
    #[expect(clippy::too_many_arguments, reason = "the parts of one instruction")]
    fn quick(
        &mut self,
        pre: u8,
        w: bool,
        op: &[u8],
        reg: u8,
        rm: Rm<'_>,
        imm: i32,
        imm_len: usize,
    ) -> bool {
        let (b, tail, mode, disp_len, disp) = match rm {
            Rm::Reg(r) => (r, r & 7, 3u8, 0, 0),
            Rm::Mem(&Mem {
                base: Base::Reg(base),
                index: None,
                disp,
            }) if base.0 & 7 != 4 => {
                let low = base.0 & 7;
                // `rbp` and `r13` as a base mean "no base" at mod 0, so they take a displacement.
                let (mode, len) = if disp == 0 && low != 5 {
                    (0, 0)
                } else if i8::try_from(disp).is_ok() {
                    (1, 1)
                } else {
                    (2, 4)
                };

                (base.0, low, mode, len, disp)
            }
            Rm::Mem(_) => return false,
        };
        let rex = 0x40 | (u8::from(w) << 3) | ((reg >> 3) << 2) | (b >> 3);
        let mut out = [0u8; 16];
        let mut n = 0;

        if pre != 0 {
            out[0] = pre;
            n = 1;
        }

        if rex != 0x40 {
            out[n & 15] = rex;
            n += 1;
        }

        out[n & 15] = op[0];
        n += 1;

        if let [_, second] = *op {
            out[n & 15] = second;
            n += 1;
        }

        out[n & 15] = (mode << 6) | ((reg & 7) << 3) | tail;
        n += 1;

        for (k, byte) in disp.to_le_bytes().into_iter().enumerate() {
            out[(n + k) & 15] = byte;
        }

        n += disp_len;

        for (k, byte) in imm.to_le_bytes().into_iter().enumerate() {
            out[(n + k) & 15] = byte;
        }

        self.buf.put_first(&out, n + imm_len);
        true
    }

    /// One instruction: `pre` (legacy prefixes), REX when needed or `force`d, `op`, `ModRM`, `SIB` and
    /// displacement. `imm` is the number of immediate bytes the caller writes next, which a
    /// `rip`-relative relocation must account for.
    #[expect(clippy::too_many_arguments, reason = "the parts of one instruction")]
    fn raw(&mut self, pre: &[u8], w: bool, op: &[u8], reg: u8, rm: Rm<'_>, imm: u32, force: bool) {
        debug_assert!(reg < 16);

        let (x, b) = match rm {
            Rm::Reg(r) => {
                debug_assert!(r < 16);
                (0, r >> 3)
            }
            Rm::Mem(m) => match m.base {
                Base::Reg(base) => {
                    debug_assert!(base.0 < 16);
                    (m.index.map_or(0, |(i, _)| i.0 >> 3), base.0 >> 3)
                }
                Base::Rip(_) => (0, 0),
            },
        };
        let rex = 0x40 | (u8::from(w) << 3) | ((reg >> 3) << 2) | (x << 1) | b;
        // At most 15 bytes: written at fixed places of one array and put at once.
        let mut out = [0u8; 16];
        let mut n = 0;

        n = put_short(&mut out, n, pre);

        if rex != 0x40 || force {
            out[n & 15] = rex;
            n += 1;
        }

        n = put_short(&mut out, n, op);

        match rm {
            Rm::Reg(r) => {
                out[n & 15] = 0xc0 | ((reg & 7) << 3) | (r & 7);
                n += 1;
            }
            Rm::Mem(m) => {
                if let Base::Rip(sym) = m.base {
                    out[n & 15] = ((reg & 7) << 3) | 5;
                    n += 1;
                    self.buf.reloc(
                        self.buf.pos() + n as u32,
                        RelocKind::X64Pc32,
                        sym,
                        i64::from(m.disp) - 4 - i64::from(imm),
                    );
                    n += 4;
                } else {
                    n = modrm_mem(&mut out, n, reg & 7, m);
                }
            }
        }

        self.buf.put_first(&out, n);
    }

    /// An instruction on an operand size: `66` for `B2`, `lock` when asked, `REX.W` for `B8`.
    #[expect(clippy::too_many_arguments, reason = "the parts of one instruction")]
    fn sized(
        &mut self,
        lock: bool,
        size: Size,
        op: &[u8],
        reg: u8,
        rm: Rm<'_>,
        imm: u32,
        force: bool,
    ) {
        let mut pre = [0u8; 2];
        let mut n = 0;

        if size == Size::B2 {
            pre[n] = 0x66;
            n += 1;
        }

        if lock {
            pre[n] = 0xf0;
            n += 1;
        }

        self.raw(&pre[..n], size == Size::B8, op, reg, rm, imm, force);
    }

    /// An instruction with the register in the opcode's low three bits (`push`, `mov r, imm`).
    fn plus_r(&mut self, pre: &[u8], w: bool, op: u8, r: u8, force: bool) {
        debug_assert!(r < 16);

        let rex = 0x40 | (u8::from(w) << 3) | (r >> 3);

        self.buf.put(pre);

        if rex != 0x40 || force {
            self.buf.put_u8(rex);
        }

        self.buf.put_u8(op + (r & 7));
    }

    /// The instruction of a row with a `ModRM` operand: `reg` is the register of `ModRM.reg`
    /// (the row's `/digit` if it has one), `imm` the immediate if the row takes one.
    #[inline(always)]
    fn put(&mut self, lock: bool, enc: Enc, size: Size, reg: u8, rm: Rm<'_>, imm: i32) {
        debug_assert_eq!(enc.pp, Pp::Np);
        debug_assert!(matches!(enc.map, Map::One | Map::M0F));

        // At 32 and 64 bits the opcode is the row's and a full immediate four bytes: nothing is
        // worked out before the common path.
        if let Size::B4 | Size::B8 = size
            && !lock
        {
            let (w, len) = (size == Size::B8, usize::from(enc.imm));
            let done = match enc.map {
                Map::One => self.quick(0, w, &[enc.op], reg, rm, imm, len),
                _ => self.quick(0, w, &[0x0f, enc.op], reg, rm, imm, len),
            };

            if done {
                return;
            }
        }

        // Any byte register of `spl`..`dil` needs a REX prefix. A `/digit` is no register.
        let force = (enc.ext == NO_EXT && rex8(size, Gpr(reg)))
            || matches!(rm, Rm::Reg(r) if rex8(size, Gpr(r)));

        self.put_general(lock, enc, size, reg, rm, imm, force);
    }

    /// [`Self::put`] for the forms `quick` does not write; `force` asks for a REX prefix.
    #[inline(always)]
    #[expect(clippy::too_many_arguments, reason = "the parts of one instruction")]
    fn put_general(
        &mut self,
        lock: bool,
        enc: Enc,
        size: Size,
        reg: u8,
        rm: Rm<'_>,
        imm: i32,
        force: bool,
    ) {
        let (op, len) = (opcode(enc, size), imm_len(enc, size));

        match enc.map {
            Map::One => self.sized(lock, size, &[op], reg, rm, len as u32, force),
            _ => self.sized(lock, size, &[0x0f, op], reg, rm, len as u32, force),
        }

        // The common rows take none, and a copy of no bytes still checks for room.
        if len != 0 {
            self.buf.put(&imm.to_le_bytes()[..len]);
        }
    }

    /// The accumulator form of a row (no `ModRM`) and its immediate.
    #[inline(always)]
    fn put_acc(&mut self, enc: Enc, size: Size, imm: i32) {
        if size == Size::B2 {
            self.buf.put_u8(0x66);
        }

        if size == Size::B8 {
            self.buf.put_u8(0x48);
        }

        self.buf.put_u8(opcode(enc, size));
        self.buf.put(&imm.to_le_bytes()[..imm_len(enc, size)]);
    }

    /// A row without operands.
    #[inline(always)]
    fn put_fixed(&mut self, enc: Enc) {
        if enc.pp == Pp::P66 {
            self.buf.put_u8(0x66);
        }

        if enc.w == W::W1 {
            self.buf.put_u8(0x48);
        }

        self.buf.put_u8(enc.op);
    }

    /// A `/digit` instruction on a 64-bit `rm`: an indirect call or jump.
    #[inline(always)]
    fn group_rm(&mut self, enc: Enc, rm: Rm<'_>) {
        self.raw(&[], false, &[enc.op], enc.ext, rm, 0, false);
    }

    /// The operation `op` with an immediate on `rm`.
    fn alu_imm(&mut self, op: Alu, size: Size, rm: Rm<'_>, imm: i32) {
        let acc = matches!(rm, Rm::Reg(0));
        let narrow = match size {
            Size::B1 => false,
            Size::B2 => i8::try_from(imm as i16).is_ok(),
            _ => i8::try_from(imm).is_ok(),
        };

        if narrow {
            self.put(false, op.imm8(), size, op.digit(), rm, imm);
        } else if acc {
            self.put_acc(op.acc(), size, imm);
        } else {
            self.put(false, op.imm(), size, op.digit(), rm, imm);
        }
    }

    /// A two-byte `0F xx` instruction with a mandatory prefix `pre` (0 for none).
    fn sse(&mut self, pre: u8, w: bool, op: u8, reg: u8, rm: Rm<'_>) {
        let pre: &[u8] = if pre == 0 {
            &[]
        } else {
            &[pre]
        };

        self.raw(pre, w, &[0x0f, op], reg, rm, 0, false);
    }
}

impl Code for Asm {
    fn pos(&self) -> u32 {
        self.buf.pos()
    }

    fn label(&mut self) -> Label {
        self.buf.label()
    }

    fn bind(&mut self, label: Label) {
        self.buf.bind(label);
    }

    fn patch_frame(&mut self, token: u32, size: u32) {
        self.buf.patch_u32(token, size);
    }

    fn resolve(&mut self) -> Result<(), AsmError> {
        self.buf.resolve(0)
    }

    fn clear(&mut self) {
        self.buf.clear();
    }

    fn product(&self) -> Product<'_> {
        Product::Bytes {
            bytes: self.buf.bytes(),
            relocs: self.buf.relocs(),
        }
    }
}

impl Emit for Asm {
    fn mov_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.put(false, isa::MOV_MR, size, src.0, Rm::Reg(dst.0), 0);
    }

    fn mov_ri(&mut self, size: Size, dst: Gpr, imm: i64) {
        match size {
            Size::B8 if (0..=i64::from(u32::MAX)).contains(&imm) => {
                self.plus_r(&[], false, isa::MOV_OI.op, dst.0, false);
                self.buf.put_u32(imm as u32);
            }
            Size::B8 if super::imm32_ok(imm) => {
                self.put(false, isa::MOV_MI, size, 0, Rm::Reg(dst.0), imm as i32);
            }
            Size::B8 => {
                self.plus_r(&[], true, isa::MOV_OI.op, dst.0, false);
                self.buf.put_u64(imm as u64);
            }
            Size::B4 => {
                self.plus_r(&[], false, isa::MOV_OI.op, dst.0, false);
                self.buf.put_u32(imm as u32);
            }
            Size::B2 => {
                self.plus_r(&[0x66], false, isa::MOV_OI.op, dst.0, false);
                self.buf.put_u16(imm as u16);
            }
            Size::B1 => {
                self.plus_r(&[], false, isa::MOV_OI8.op, dst.0, rex8(size, dst));
                self.buf.put_u8(imm as u8);
            }
        }
    }

    fn mov_rm(&mut self, size: Size, dst: Gpr, src: &Mem) {
        self.put(false, isa::MOV_RM, size, dst.0, Rm::Mem(src), 0);
    }

    fn mov_mr(&mut self, size: Size, dst: &Mem, src: Gpr) {
        self.put(false, isa::MOV_MR, size, src.0, Rm::Mem(dst), 0);
    }

    fn mov_mi(&mut self, size: Size, dst: &Mem, imm: i32) {
        self.put(false, isa::MOV_MI, size, 0, Rm::Mem(dst), imm);
    }

    fn movzx_rr(&mut self, from: Size, dst: Gpr, src: Gpr) {
        let rm = Rm::Reg(src.0);

        match from {
            // The byte source is narrower than the operand size, so ask for its REX prefix.
            Size::B1 => {
                let force = rex8(from, src);

                self.put_general(false, isa::MOVZX8, Size::B4, dst.0, rm, 0, force);
            }
            Size::B2 => self.put(false, isa::MOVZX16, Size::B4, dst.0, rm, 0),
            _ => self.mov_rr(Size::B4, dst, src),
        }
    }

    fn movzx_rm(&mut self, from: Size, dst: Gpr, src: &Mem) {
        let rm = Rm::Mem(src);

        match from {
            Size::B1 => self.put(false, isa::MOVZX8, Size::B4, dst.0, rm, 0),
            Size::B2 => self.put(false, isa::MOVZX16, Size::B4, dst.0, rm, 0),
            _ => self.mov_rm(Size::B4, dst, src),
        }
    }

    fn movsx_rr(&mut self, from: Size, to: Size, dst: Gpr, src: Gpr) {
        let rm = Rm::Reg(src.0);

        match from {
            Size::B1 => {
                let force = rex8(from, src);

                self.put_general(false, isa::MOVSX8, to, dst.0, rm, 0, force);
            }
            Size::B2 => self.put(false, isa::MOVSX16, to, dst.0, rm, 0),
            _ => self.put(false, isa::MOVSXD, to, dst.0, rm, 0),
        }
    }

    fn movsx_rm(&mut self, from: Size, to: Size, dst: Gpr, src: &Mem) {
        let rm = Rm::Mem(src);

        match from {
            Size::B1 => self.put(false, isa::MOVSX8, to, dst.0, rm, 0),
            Size::B2 => self.put(false, isa::MOVSX16, to, dst.0, rm, 0),
            _ => self.put(false, isa::MOVSXD, to, dst.0, rm, 0),
        }
    }

    fn lea(&mut self, dst: Gpr, src: &Mem) {
        self.put(false, isa::LEA, Size::B8, dst.0, Rm::Mem(src), 0);
    }

    fn alu_rr(&mut self, op: Alu, size: Size, dst: Gpr, src: Gpr) {
        self.put(false, op.mr(), size, src.0, Rm::Reg(dst.0), 0);
    }

    fn alu_ri(&mut self, op: Alu, size: Size, dst: Gpr, imm: i32) {
        self.alu_imm(op, size, Rm::Reg(dst.0), imm);
    }

    fn alu_rm(&mut self, op: Alu, size: Size, dst: Gpr, src: &Mem) {
        self.put(false, op.rm(), size, dst.0, Rm::Mem(src), 0);
    }

    fn alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        self.put(false, op.mr(), size, src.0, Rm::Mem(dst), 0);
    }

    fn alu_mi(&mut self, op: Alu, size: Size, dst: &Mem, imm: i32) {
        self.alu_imm(op, size, Rm::Mem(dst), imm);
    }

    fn test_rr(&mut self, size: Size, a: Gpr, b: Gpr) {
        self.put(false, isa::TEST_MR, size, b.0, Rm::Reg(a.0), 0);
    }

    fn test_ri(&mut self, size: Size, a: Gpr, imm: i32) {
        if a == Gpr::RAX {
            self.put_acc(isa::TEST_ACC, size, imm);
        } else {
            self.put(false, isa::TEST_MI, size, 0, Rm::Reg(a.0), imm);
        }
    }

    fn imul_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        debug_assert_ne!(size, Size::B1);
        self.put(false, isa::IMUL_RM, size, dst.0, Rm::Reg(src.0), 0);
    }

    fn imul_rri(&mut self, size: Size, dst: Gpr, src: Gpr, imm: i32) {
        debug_assert_ne!(size, Size::B1);

        let narrow = match size {
            Size::B2 => i8::try_from(imm as i16).is_ok(),
            _ => i8::try_from(imm).is_ok(),
        };
        let rm = Rm::Reg(src.0);

        if narrow {
            self.put(false, isa::IMUL_RMI8, size, dst.0, rm, imm);
        } else {
            self.put(false, isa::IMUL_RMI, size, dst.0, rm, imm);
        }
    }

    fn unary_r(&mut self, op: UnaryOp, size: Size, r: Gpr) {
        self.put(false, op.rm(), size, op as u8, Rm::Reg(r.0), 0);
    }

    fn sign_extend_acc(&mut self, size: Size) {
        self.put_fixed(match size {
            Size::B1 => isa::CBW,
            Size::B2 => isa::CWD,
            Size::B4 => isa::CDQ,
            Size::B8 => isa::CQO,
        });
    }

    fn shift_ri(&mut self, op: Shift, size: Size, r: Gpr, count: u8) {
        let rm = Rm::Reg(r.0);

        if count == 1 {
            self.put(false, op.by_one(), size, op as u8, rm, 0);
        } else {
            self.put(false, op.by_imm(), size, op as u8, rm, i32::from(count));
        }
    }

    fn shift_cl(&mut self, op: Shift, size: Size, r: Gpr) {
        self.put(false, op.by_cl(), size, op as u8, Rm::Reg(r.0), 0);
    }

    fn bswap(&mut self, size: Size, r: Gpr) {
        debug_assert!(matches!(size, Size::B4 | Size::B8));
        let rex = 0x40 | (u8::from(size == Size::B8) << 3) | (r.0 >> 3);

        if rex != 0x40 {
            self.buf.put_u8(rex);
        }

        self.buf.put(&[0x0f, isa::BSWAP.op + (r.0 & 7)]);
    }

    fn bsf(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.put(false, isa::BSF, size, dst.0, Rm::Reg(src.0), 0);
    }

    fn bsr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.put(false, isa::BSR, size, dst.0, Rm::Reg(src.0), 0);
    }

    fn setcc(&mut self, cond: Cond, dst: Gpr) {
        self.put(false, cond.set(), Size::B1, 0, Rm::Reg(dst.0), 0);
    }

    fn cmovcc(&mut self, cond: Cond, size: Size, dst: Gpr, src: Gpr) {
        self.put(false, cond.mov(), size, dst.0, Rm::Reg(src.0), 0);
    }

    fn jmp(&mut self, to: Label) {
        self.buf.put_u8(isa::JMP_REL.op);

        let at = self.buf.pos();

        self.buf.fixup(at, to, FixupKind::Rel32);
        self.buf.put_u32(0);
    }

    fn jcc(&mut self, cond: Cond, to: Label) {
        self.buf.put(&[0x0f, isa::JCC_REL.op | cond as u8]);

        let at = self.buf.pos();

        self.buf.fixup(at, to, FixupKind::Rel32);
        self.buf.put_u32(0);
    }

    fn jmp_r(&mut self, r: Gpr) {
        self.group_rm(isa::JMP_RM, Rm::Reg(r.0));
    }

    fn jmp_m(&mut self, m: &Mem) {
        self.group_rm(isa::JMP_RM, Rm::Mem(m));
    }

    fn call_sym(&mut self, sym: SymId, kind: RelocKind) {
        debug_assert!(matches!(kind, RelocKind::X64Pc32 | RelocKind::X64Plt32));
        self.buf.put_u8(isa::CALL_REL.op);

        let at = self.buf.pos();

        self.buf.reloc(at, kind, sym, -4);
        self.buf.put_u32(0);
    }

    fn call_r(&mut self, r: Gpr) {
        self.group_rm(isa::CALL_RM, Rm::Reg(r.0));
    }

    fn call_m(&mut self, m: &Mem) {
        self.group_rm(isa::CALL_RM, Rm::Mem(m));
    }

    fn ret(&mut self) {
        self.buf.put_u8(isa::RET.op);
    }

    fn push(&mut self, r: Gpr) {
        self.plus_r(&[], false, isa::PUSH.op, r.0, false);
    }

    fn pop(&mut self, r: Gpr) {
        self.plus_r(&[], false, isa::POP.op, r.0, false);
    }

    fn verbatim(&mut self, bytes: &[u8]) {
        self.buf.put(bytes);
    }

    fn ud2(&mut self) {
        self.buf.put(&[0x0f, isa::UD2.op]);
    }

    fn int3(&mut self) {
        self.buf.put_u8(isa::INT3.op);
    }

    fn nop(&mut self, bytes: u8) {
        // The multi-byte forms recommended by the Intel manual: `nop r/m` with `0F 1F`, then
        // `66` prefixes (and `cs`) to make up the length. Past 15 bytes, several instructions.
        let mut left = u32::from(bytes);

        while left > 0 {
            let n = left.min(15);

            left -= n;

            match n {
                1 => self.buf.put_u8(0x90),
                2 => self.buf.put(&[0x66, 0x90]),
                3 => self.buf.put(&[0x0f, 0x1f, 0x00]),
                4 => self.buf.put(&[0x0f, 0x1f, 0x40, 0x00]),
                5 => self.buf.put(&[0x0f, 0x1f, 0x44, 0x00, 0x00]),
                6 => self.buf.put(&[0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00]),
                7 => self.buf.put(&[0x0f, 0x1f, 0x80, 0, 0, 0, 0]),
                8 => self.buf.put(&[0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0]),
                9 => self.buf.put(&[0x66, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0]),
                _ => {
                    for _ in 0..n - 10 {
                        self.buf.put_u8(0x66);
                    }

                    self.buf.put(&[0x66, 0x2e, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0]);
                }
            }
        }
    }

    fn sub_rsp_patchable(&mut self) -> u32 {
        // `sub rsp, imm32`, whatever the size turns out to be.
        let sub = Alu::Sub.imm();

        self.buf
            .put(&[0x48, sub.op, 0xc0 | (Alu::Sub.digit() << 3) | Gpr::RSP.0]);

        let at = self.buf.pos();

        self.buf.put_u32(0);
        at
    }

    fn lea_sym(&mut self, dst: Gpr, sym: SymId, addend: i32) {
        self.lea(dst, &Mem::rip(sym, addend));
    }

    fn mov_got(&mut self, dst: Gpr, sym: SymId) {
        self.buf.put_u8(0x48 | (dst.0 >> 3) << 2);
        self.buf.put(&[isa::MOV_RM.op, 0x05 | ((dst.0 & 7) << 3)]);

        let at = self.buf.pos();

        self.buf.reloc(at, RelocKind::X64GotPcRel, sym, -4);
        self.buf.put_u32(0);
    }

    fn fmov_rr(&mut self, _p: Prec, dst: Xmm, src: Xmm) {
        if self.quick(0, false, &[0x0f, 0x28], dst.0, Rm::Reg(src.0), 0, 0) {
            return;
        }

        self.sse(0, false, 0x28, dst.0, Rm::Reg(src.0));
    }

    fn fmov_rm(&mut self, p: Prec, dst: Xmm, src: &Mem) {
        if self.quick(sp(p), false, &[0x0f, 0x10], dst.0, Rm::Mem(src), 0, 0) {
            return;
        }

        self.sse(sp(p), false, 0x10, dst.0, Rm::Mem(src));
    }

    fn fmov_mr(&mut self, p: Prec, dst: &Mem, src: Xmm) {
        if self.quick(sp(p), false, &[0x0f, 0x11], src.0, Rm::Mem(dst), 0, 0) {
            return;
        }

        self.sse(sp(p), false, 0x11, src.0, Rm::Mem(dst));
    }

    fn farith(&mut self, op: FArith, p: Prec, dst: Xmm, src: Xmm) {
        let code = match op {
            FArith::Add => 0x58,
            FArith::Sub => 0x5c,
            FArith::Mul => 0x59,
            FArith::Div => 0x5e,
            FArith::Sqrt => 0x51,
        };

        self.sse(sp(p), false, code, dst.0, Rm::Reg(src.0));
    }

    fn fcmp(&mut self, p: Prec, a: Xmm, b: Xmm) {
        let pre = if p == Prec::F64 {
            0x66
        } else {
            0
        };

        self.sse(pre, false, 0x2e, a.0, Rm::Reg(b.0));
    }

    fn fbits_to_gpr(&mut self, p: Prec, dst: Gpr, src: Xmm) {
        self.sse(0x66, p == Prec::F64, 0x7e, src.0, Rm::Reg(dst.0));
    }

    fn fbits_from_gpr(&mut self, p: Prec, dst: Xmm, src: Gpr) {
        self.sse(0x66, p == Prec::F64, 0x6e, dst.0, Rm::Reg(src.0));
    }

    fn cvt_int_to_f(&mut self, int: Size, p: Prec, dst: Xmm, src: Gpr) {
        debug_assert!(matches!(int, Size::B4 | Size::B8));
        self.sse(sp(p), int == Size::B8, 0x2a, dst.0, Rm::Reg(src.0));
    }

    fn cvt_f_to_int_trunc(&mut self, p: Prec, int: Size, dst: Gpr, src: Xmm) {
        debug_assert!(matches!(int, Size::B4 | Size::B8));
        self.sse(sp(p), int == Size::B8, 0x2c, dst.0, Rm::Reg(src.0));
    }

    fn cvt_f_to_f(&mut self, from: Prec, dst: Xmm, src: Xmm) {
        self.sse(sp(from), false, 0x5a, dst.0, Rm::Reg(src.0));
    }

    fn fxor(&mut self, p: Prec, dst: Xmm, src: Xmm) {
        let pre = if p == Prec::F64 {
            0x66
        } else {
            0
        };

        self.sse(pre, false, 0x57, dst.0, Rm::Reg(src.0));
    }

    fn fand_m(&mut self, p: Prec, dst: Xmm, mask: &Mem) {
        let pre = if p == Prec::F64 {
            0x66
        } else {
            0
        };

        self.sse(pre, false, 0x54, dst.0, Rm::Mem(mask));
    }

    fn fxor_m(&mut self, p: Prec, dst: Xmm, mask: &Mem) {
        let pre = if p == Prec::F64 {
            0x66
        } else {
            0
        };

        self.sse(pre, false, 0x57, dst.0, Rm::Mem(mask));
    }

    fn movdqu_rm(&mut self, dst: Xmm, src: &Mem) {
        self.sse(0xf3, false, 0x6f, dst.0, Rm::Mem(src));
    }

    fn movdqu_mr(&mut self, dst: &Mem, src: Xmm) {
        self.sse(0xf3, false, 0x7f, src.0, Rm::Mem(dst));
    }

    fn pmovmskb(&mut self, dst: Gpr, src: Xmm) {
        self.sse(0x66, false, 0xd7, dst.0, Rm::Reg(src.0));
    }

    fn ypacked(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        self.vex_ypacked(op, dst, src);
    }

    fn ypacked_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        self.vex_ypacked_imm(op, dst, src, imm);
    }

    fn ypacked_shift(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        self.vex_ypacked_shift(op, dst, count);
    }

    fn ymovdqu_rm(&mut self, dst: Xmm, src: &Mem) {
        self.vex_ymovdqu_rm(dst, src);
    }

    fn ymovdqu_mr(&mut self, dst: &Mem, src: Xmm) {
        self.vex_ymovdqu_mr(dst, src);
    }

    fn ybroadcast(&mut self, size: Size, dst: Xmm, src: Xmm) {
        self.vex_ybroadcast(size, dst, src);
    }

    fn ybroadcast16(&mut self, dst: Xmm, src: &Mem) {
        self.vex_ybroadcast16(dst, src);
    }

    fn yshufb(&mut self, dst: Xmm, order: Xmm) {
        self.vex_yshufb(dst, order);
    }

    fn ypmovmskb(&mut self, dst: Gpr, src: Xmm) {
        self.vex_ypmovmskb(dst, src);
    }

    fn vmov_from_gpr(&mut self, size: Size, dst: Xmm, src: Gpr) {
        self.vex_vmov_from_gpr(size, dst, src);
    }

    fn vzeroupper(&mut self) {
        self.vex_vzeroupper();
    }

    fn packed(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        let (pre, code) = op.encoding();

        self.sse(pre, false, code, dst.0, Rm::Reg(src.0));
    }

    fn packed_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        let (pre, code) = match op {
            PackedImm::Pshufd => (0x66, 0x70),
            PackedImm::Cmpps => (0, 0xc2),
            PackedImm::Cmppd => (0x66, 0xc2),
        };

        self.sse(pre, false, code, dst.0, Rm::Reg(src.0));
        self.buf.put_u8(imm);
    }

    fn packed_shift(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        let (code, digit) = match op {
            PackedShift::Psllw => (0x71, 6),
            PackedShift::Psrlw => (0x71, 2),
            PackedShift::Psllq => (0x73, 6),
            PackedShift::Psrlq => (0x73, 2),
        };

        self.sse(0x66, false, code, digit, Rm::Reg(dst.0));
        self.buf.put_u8(count);
    }

    fn lock_cmpxchg(&mut self, size: Size, dst: &Mem, src: Gpr) {
        self.sized(
            true,
            size,
            &[0x0f, pick(size, 0xb0)],
            src.0,
            Rm::Mem(dst),
            0,
            rex8(size, src),
        );
    }

    fn xchg_mr(&mut self, size: Size, dst: &Mem, src: Gpr) {
        self.sized(
            false,
            size,
            &[pick(size, 0x86)],
            src.0,
            Rm::Mem(dst),
            0,
            rex8(size, src),
        );
    }

    fn lock_xadd(&mut self, size: Size, dst: &Mem, src: Gpr) {
        self.sized(
            true,
            size,
            &[0x0f, pick(size, 0xc0)],
            src.0,
            Rm::Mem(dst),
            0,
            rex8(size, src),
        );
    }

    fn lock_alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        self.put(true, op.mr(), size, src.0, Rm::Mem(dst), 0);
    }

    fn rep_movsb(&mut self) {
        self.buf.put(&[0xf3, 0xa4]);
    }

    fn rep_stosb(&mut self) {
        self.buf.put(&[0xf3, 0xaa]);
    }

    fn pause(&mut self) {
        self.buf.put(&[0xf3, 0x90]);
    }

    fn fence(&mut self, kind: Fence) {
        let modrm = match kind {
            Fence::Load => 0xe8,
            Fence::Store => 0xf8,
            Fence::Full => 0xf0,
        };

        self.buf.put(&[0x0f, 0xae, modrm]);
    }

    fn prefetch(&mut self, hint: Prefetch, m: &Mem) {
        let digit = match hint {
            Prefetch::Nta => 0,
            Prefetch::T0 => 1,
            Prefetch::T1 => 2,
            Prefetch::T2 => 3,
        };

        self.raw(&[], false, &[0x0f, 0x18], digit, Rm::Mem(m), 0, false);
    }

    fn fld_m80(&mut self, m: &Mem) {
        self.raw(&[], false, &[0xdb], 5, Rm::Mem(m), 0, false);
    }

    fn fstp_m80(&mut self, m: &Mem) {
        self.raw(&[], false, &[0xdb], 7, Rm::Mem(m), 0, false);
    }

    fn cpuid(&mut self) {
        self.buf.put(&[0x0f, 0xa2]);
    }

    fn xgetbv(&mut self) {
        self.buf.put(&[0x0f, 0x01, 0xd0]);
    }

    fn rdtsc(&mut self) {
        self.buf.put(&[0x0f, 0x31]);
    }

    fn rdtscp(&mut self) {
        self.buf.put(&[0x0f, 0x01, 0xf9]);
    }

    fn rdrand(&mut self, size: Size, dst: Gpr) {
        debug_assert_ne!(size, Size::B1);
        self.sized(false, size, &[0x0f, 0xc7], 6, Rm::Reg(dst.0), 0, false);
    }

    fn rdseed(&mut self, size: Size, dst: Gpr) {
        debug_assert_ne!(size, Size::B1);
        self.sized(false, size, &[0x0f, 0xc7], 7, Rm::Reg(dst.0), 0, false);
    }

    fn syscall(&mut self) {
        self.buf.put(&[0x0f, 0x05]);
    }

    fn ext(&mut self, op: ExtOp, size: Size, dst: u8, a: u8, b: u8) {
        use ExtOp as E;

        let w = size == Size::B8;
        let wide: &[u8] = if size == Size::B2 {
            &[0x66]
        } else {
            &[]
        };
        // VEX opcode map (2: `0F 38`, 3: `0F 3A`), implied prefix, opcode and the three fields.
        let vex = match op {
            E::Andn => Some((2, 0, 0xf2, dst, a, b)),
            E::Blsr => Some((2, 0, 0xf3, 1, dst, a)),
            E::Blsmsk => Some((2, 0, 0xf3, 2, dst, a)),
            E::Blsi => Some((2, 0, 0xf3, 3, dst, a)),
            E::Bzhi => Some((2, 0, 0xf5, dst, b, a)),
            E::Pext => Some((2, 2, 0xf5, dst, a, b)),
            E::Pdep => Some((2, 3, 0xf5, dst, a, b)),
            E::Mulx => Some((2, 3, 0xf6, dst, a, b)),
            E::Bextr => Some((2, 0, 0xf7, dst, b, a)),
            E::Sarx => Some((2, 2, 0xf7, dst, b, a)),
            E::Shlx => Some((2, 1, 0xf7, dst, b, a)),
            E::Shrx => Some((2, 3, 0xf7, dst, b, a)),
            E::Rorx(_) => Some((3, 3, 0xf0, dst, 0, a)),
            _ => None,
        };

        if let Some((map, pp, code, reg, vvvv, rm)) = vex {
            // `vvvv` and the high register bits are stored inverted.
            let inverted = |high: u8| u8::from(high == 0);
            let second = (inverted(reg >> 3) << 7) | (1 << 6) | (inverted(rm >> 3) << 5) | map;
            let third = (u8::from(w) << 7) | ((!vvvv & 15) << 3) | pp;

            self.buf.put(&[
                0xc4,
                second,
                third,
                code,
                0xc0 | ((reg & 7) << 3) | (rm & 7),
            ]);

            if let E::Rorx(n) = op {
                self.buf.put_u8(n);
            }

            return;
        }

        match op {
            E::Popcnt | E::Lzcnt | E::Tzcnt => {
                let code = match op {
                    E::Popcnt => 0xb8,
                    E::Lzcnt => 0xbd,
                    _ => 0xbc,
                };
                let mut pre = [0x66, 0xf3];
                let pre = if size == Size::B2 {
                    &mut pre[..]
                } else {
                    &mut pre[1..]
                };

                self.raw(pre, w, &[0x0f, code], dst, Rm::Reg(a), 0, false);
            }
            E::Crc32 => {
                let code = if size == Size::B1 {
                    0xf0
                } else {
                    0xf1
                };
                let mut pre = [0x66, 0xf2];
                let pre = if size == Size::B2 {
                    &mut pre[..]
                } else {
                    &mut pre[1..]
                };
                let force = rex8(size, Gpr(a));

                self.raw(pre, w, &[0x0f, 0x38, code], dst, Rm::Reg(a), 0, force);
            }
            E::Adcx | E::Adox => {
                let pre = if op == E::Adcx {
                    0x66
                } else {
                    0xf3
                };

                self.raw(&[pre], w, &[0x0f, 0x38, 0xf6], dst, Rm::Reg(a), 0, false);
            }
            E::MovbeLoad | E::MovbeStore => {
                let code = if op == E::MovbeLoad {
                    0xf0
                } else {
                    0xf1
                };
                let at = Mem::base(Gpr(a), 0);

                self.raw(wide, w, &[0x0f, 0x38, code], dst, Rm::Mem(&at), 0, false);
            }
            _ => {
                let (map, code, imm) = match op {
                    E::Aesenc => (0x38, 0xdc, None),
                    E::Aesenclast => (0x38, 0xdd, None),
                    E::Aesdec => (0x38, 0xde, None),
                    E::Aesdeclast => (0x38, 0xdf, None),
                    E::Aesimc => (0x38, 0xdb, None),
                    E::Aeskeygenassist(n) => (0x3a, 0xdf, Some(n)),
                    E::Pclmulqdq(n) => (0x3a, 0x44, Some(n)),
                    _ => unreachable!("encoded above"),
                };

                self.raw(
                    &[0x66],
                    false,
                    &[0x0f, map, code],
                    dst,
                    Rm::Reg(a),
                    0,
                    false,
                );

                if let Some(n) = imm {
                    self.buf.put_u8(n);
                }
            }
        }
    }
}
