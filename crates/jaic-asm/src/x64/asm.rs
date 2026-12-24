//! The binary encoder: `impl Emit for Asm`, written from the Intel and AMD manuals and checked
//! against `llvm-mc` fixtures (`tests/fixtures/x64.txt`).
//!
//! Every method writes one instruction in its shortest form: an 8-bit immediate or displacement
//! when the value fits, `mov r32, imm32` for a value that zero-extends, the accumulator forms
//! (`add eax, imm32`), and no REX prefix unless a bit of it is needed. Jumps to labels are always
//! the 32-bit form: a forward jump cannot shrink once written.
use jaic_object::{RelocKind, SymId};

use super::{
    Alu, Base, Cond, Emit, ExtOp, FArith, Fence, Gpr, Mem, Packed, PackedImm, PackedShift,
    Prefetch, ShaOp, Shift, Size, Xmm,
};
use crate::{AsmError, Code, CodeBuf, FixupKind, Label, Prec, Product};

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

    /// The prefixes of an accumulator form (no `ModRM`), then its opcode.
    fn acc(&mut self, size: Size, op: u8) {
        if size == Size::B2 {
            self.buf.put_u8(0x66);
        }

        if size == Size::B8 {
            self.buf.put_u8(0x48);
        }

        self.buf.put_u8(op);
    }

    /// An immediate of `size` bytes (`B8` takes a 32-bit field).
    fn imm(&mut self, size: Size, v: i32) {
        match size {
            Size::B1 => self.buf.put_u8(v as u8),
            Size::B2 => self.buf.put_u16(v as u16),
            Size::B4 | Size::B8 => self.buf.put_u32(v as u32),
        }
    }

    /// The group-1 operation `op` with an immediate on `rm`.
    fn alu_imm(&mut self, op: Alu, size: Size, rm: Rm<'_>, imm: i32, force: bool) {
        let d = op as u8;
        let acc = matches!(rm, Rm::Reg(0));
        let narrow = match size {
            Size::B1 => false,
            Size::B2 => i8::try_from(imm as i16).is_ok(),
            _ => i8::try_from(imm).is_ok(),
        };

        if let Size::B4 | Size::B8 = size
            && !force
            && (narrow || !acc)
        {
            let (op, len) = if narrow {
                (0x83, 1)
            } else {
                (0x81, 4)
            };

            if self.quick(0, size == Size::B8, &[op], d, rm, imm, len) {
                return;
            }
        }

        if size == Size::B1 && acc {
            self.buf.put_u8((d << 3) | 4);
            self.buf.put_u8(imm as u8);
        } else if size == Size::B1 {
            self.sized(false, size, &[0x80], d, rm, 1, force);
            self.buf.put_u8(imm as u8);
        } else if narrow {
            self.sized(false, size, &[0x83], d, rm, 1, force);
            self.buf.put_u8(imm as u8);
        } else if acc {
            self.acc(size, (d << 3) | 5);
            self.imm(size, imm);
        } else {
            let len = if size == Size::B2 {
                2
            } else {
                4
            };

            self.sized(false, size, &[0x81], d, rm, len, force);
            self.imm(size, imm);
        }
    }

    /// A group-3 (`F6`/`F7`) operation on a register.
    fn group3(&mut self, digit: u8, size: Size, r: Gpr) {
        self.sized(
            false,
            size,
            &[pick(size, 0xf6)],
            digit,
            Rm::Reg(r.0),
            0,
            rex8(size, r),
        );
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

    fn alu_op_rm(&mut self, lock: bool, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        self.sized(
            lock,
            size,
            &[pick(size, (op as u8) << 3)],
            src.0,
            Rm::Mem(dst),
            0,
            rex8(size, src),
        );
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
        if let Size::B4 | Size::B8 = size
            && self.quick(0, size == Size::B8, &[0x89], src.0, Rm::Reg(dst.0), 0, 0)
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, 0x88)],
            src.0,
            Rm::Reg(dst.0),
            0,
            rex8(size, dst) || rex8(size, src),
        );
    }

    fn mov_ri(&mut self, size: Size, dst: Gpr, imm: i64) {
        match size {
            Size::B8 if (0..=i64::from(u32::MAX)).contains(&imm) => {
                self.plus_r(&[], false, 0xb8, dst.0, false);
                self.buf.put_u32(imm as u32);
            }
            Size::B8 if super::imm32_ok(imm) => {
                self.sized(false, size, &[0xc7], 0, Rm::Reg(dst.0), 4, false);
                self.buf.put_u32(imm as u32);
            }
            Size::B8 => {
                self.plus_r(&[], true, 0xb8, dst.0, false);
                self.buf.put_u64(imm as u64);
            }
            Size::B4 => {
                self.plus_r(&[], false, 0xb8, dst.0, false);
                self.buf.put_u32(imm as u32);
            }
            Size::B2 => {
                self.plus_r(&[0x66], false, 0xb8, dst.0, false);
                self.buf.put_u16(imm as u16);
            }
            Size::B1 => {
                self.plus_r(&[], false, 0xb0, dst.0, rex8(size, dst));
                self.buf.put_u8(imm as u8);
            }
        }
    }

    fn mov_rm(&mut self, size: Size, dst: Gpr, src: &Mem) {
        if let Size::B4 | Size::B8 = size
            && self.quick(0, size == Size::B8, &[0x8b], dst.0, Rm::Mem(src), 0, 0)
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, 0x8a)],
            dst.0,
            Rm::Mem(src),
            0,
            rex8(size, dst),
        );
    }

    fn mov_mr(&mut self, size: Size, dst: &Mem, src: Gpr) {
        if let Size::B4 | Size::B8 = size
            && self.quick(0, size == Size::B8, &[0x89], src.0, Rm::Mem(dst), 0, 0)
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, 0x88)],
            src.0,
            Rm::Mem(dst),
            0,
            rex8(size, src),
        );
    }

    fn mov_mi(&mut self, size: Size, dst: &Mem, imm: i32) {
        if let Size::B4 | Size::B8 = size
            && self.quick(0, size == Size::B8, &[0xc7], 0, Rm::Mem(dst), imm, 4)
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, 0xc6)],
            0,
            Rm::Mem(dst),
            size.bytes().min(4),
            false,
        );
        self.imm(size, imm);
    }

    fn movzx_rr(&mut self, from: Size, dst: Gpr, src: Gpr) {
        match from {
            Size::B1 => self.raw(
                &[],
                false,
                &[0x0f, 0xb6],
                dst.0,
                Rm::Reg(src.0),
                0,
                rex8(from, src),
            ),
            Size::B2 => self.raw(&[], false, &[0x0f, 0xb7], dst.0, Rm::Reg(src.0), 0, false),
            _ => self.mov_rr(Size::B4, dst, src),
        }
    }

    fn movzx_rm(&mut self, from: Size, dst: Gpr, src: &Mem) {
        let op = if from == Size::B1 {
            0xb6
        } else {
            0xb7
        };

        if let Size::B1 | Size::B2 = from
            && self.quick(0, false, &[0x0f, op], dst.0, Rm::Mem(src), 0, 0)
        {
            return;
        }

        match from {
            Size::B1 => self.raw(&[], false, &[0x0f, 0xb6], dst.0, Rm::Mem(src), 0, false),
            Size::B2 => self.raw(&[], false, &[0x0f, 0xb7], dst.0, Rm::Mem(src), 0, false),
            _ => self.mov_rm(Size::B4, dst, src),
        }
    }

    fn movsx_rr(&mut self, from: Size, to: Size, dst: Gpr, src: Gpr) {
        let op: &[u8] = match from {
            Size::B1 => &[0x0f, 0xbe],
            Size::B2 => &[0x0f, 0xbf],
            _ => &[0x63],
        };

        self.sized(false, to, op, dst.0, Rm::Reg(src.0), 0, rex8(from, src));
    }

    fn movsx_rm(&mut self, from: Size, to: Size, dst: Gpr, src: &Mem) {
        let op: &[u8] = match from {
            Size::B1 => &[0x0f, 0xbe],
            Size::B2 => &[0x0f, 0xbf],
            _ => &[0x63],
        };

        self.sized(false, to, op, dst.0, Rm::Mem(src), 0, false);
    }

    fn lea(&mut self, dst: Gpr, src: &Mem) {
        if self.quick(0, true, &[0x8d], dst.0, Rm::Mem(src), 0, 0) {
            return;
        }

        self.raw(&[], true, &[0x8d], dst.0, Rm::Mem(src), 0, false);
    }

    fn alu_rr(&mut self, op: Alu, size: Size, dst: Gpr, src: Gpr) {
        if let Size::B4 | Size::B8 = size
            && self.quick(
                0,
                size == Size::B8,
                &[((op as u8) << 3) | 1],
                src.0,
                Rm::Reg(dst.0),
                0,
                0,
            )
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, (op as u8) << 3)],
            src.0,
            Rm::Reg(dst.0),
            0,
            rex8(size, dst) || rex8(size, src),
        );
    }

    fn alu_ri(&mut self, op: Alu, size: Size, dst: Gpr, imm: i32) {
        self.alu_imm(op, size, Rm::Reg(dst.0), imm, rex8(size, dst));
    }

    fn alu_rm(&mut self, op: Alu, size: Size, dst: Gpr, src: &Mem) {
        if let Size::B4 | Size::B8 = size
            && self.quick(
                0,
                size == Size::B8,
                &[((op as u8) << 3) | 3],
                dst.0,
                Rm::Mem(src),
                0,
                0,
            )
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, ((op as u8) << 3) | 2)],
            dst.0,
            Rm::Mem(src),
            0,
            rex8(size, dst),
        );
    }

    fn alu_mr(&mut self, op: Alu, size: Size, dst: &Mem, src: Gpr) {
        self.alu_op_rm(false, op, size, dst, src);
    }

    fn alu_mi(&mut self, op: Alu, size: Size, dst: &Mem, imm: i32) {
        self.alu_imm(op, size, Rm::Mem(dst), imm, false);
    }

    fn test_rr(&mut self, size: Size, a: Gpr, b: Gpr) {
        if let Size::B4 | Size::B8 = size
            && self.quick(0, size == Size::B8, &[0x85], b.0, Rm::Reg(a.0), 0, 0)
        {
            return;
        }

        self.sized(
            false,
            size,
            &[pick(size, 0x84)],
            b.0,
            Rm::Reg(a.0),
            0,
            rex8(size, a) || rex8(size, b),
        );
    }

    fn test_ri(&mut self, size: Size, a: Gpr, imm: i32) {
        if a == Gpr::RAX {
            self.acc(size, pick(size, 0xa8));
        } else {
            let len = size.bytes().min(4);

            self.sized(
                false,
                size,
                &[pick(size, 0xf6)],
                0,
                Rm::Reg(a.0),
                len,
                rex8(size, a),
            );
        }

        self.imm(size, imm);
    }

    fn imul_rr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        debug_assert_ne!(size, Size::B1);

        if let Size::B4 | Size::B8 = size
            && self.quick(
                0,
                size == Size::B8,
                &[0x0f, 0xaf],
                dst.0,
                Rm::Reg(src.0),
                0,
                0,
            )
        {
            return;
        }

        self.sized(false, size, &[0x0f, 0xaf], dst.0, Rm::Reg(src.0), 0, false);
    }

    fn imul_rri(&mut self, size: Size, dst: Gpr, src: Gpr, imm: i32) {
        debug_assert_ne!(size, Size::B1);

        let narrow = match size {
            Size::B2 => i8::try_from(imm as i16).is_ok(),
            _ => i8::try_from(imm).is_ok(),
        };

        if narrow {
            self.sized(false, size, &[0x6b], dst.0, Rm::Reg(src.0), 1, false);
            self.buf.put_u8(imm as u8);
        } else {
            let len = if size == Size::B2 {
                2
            } else {
                4
            };

            self.sized(false, size, &[0x69], dst.0, Rm::Reg(src.0), len, false);
            self.imm(size, imm);
        }
    }

    fn mul_r(&mut self, size: Size, src: Gpr) {
        self.group3(4, size, src);
    }

    fn imul_r(&mut self, size: Size, src: Gpr) {
        self.group3(5, size, src);
    }

    fn div_r(&mut self, size: Size, src: Gpr) {
        self.group3(6, size, src);
    }

    fn idiv_r(&mut self, size: Size, src: Gpr) {
        self.group3(7, size, src);
    }

    fn sign_extend_acc(&mut self, size: Size) {
        match size {
            Size::B1 => self.buf.put(&[0x66, 0x98]),
            Size::B2 => self.buf.put(&[0x66, 0x99]),
            Size::B4 => self.buf.put_u8(0x99),
            Size::B8 => self.buf.put(&[0x48, 0x99]),
        }
    }

    fn neg_r(&mut self, size: Size, r: Gpr) {
        self.group3(3, size, r);
    }

    fn not_r(&mut self, size: Size, r: Gpr) {
        self.group3(2, size, r);
    }

    fn shift_ri(&mut self, op: Shift, size: Size, r: Gpr, count: u8) {
        let digit = op as u8;
        let force = rex8(size, r);

        if count == 1 {
            self.sized(
                false,
                size,
                &[pick(size, 0xd0)],
                digit,
                Rm::Reg(r.0),
                0,
                force,
            );
        } else {
            self.sized(
                false,
                size,
                &[pick(size, 0xc0)],
                digit,
                Rm::Reg(r.0),
                1,
                force,
            );
            self.buf.put_u8(count);
        }
    }

    fn shift_cl(&mut self, op: Shift, size: Size, r: Gpr) {
        self.sized(
            false,
            size,
            &[pick(size, 0xd2)],
            op as u8,
            Rm::Reg(r.0),
            0,
            rex8(size, r),
        );
    }

    fn bswap(&mut self, size: Size, r: Gpr) {
        debug_assert!(matches!(size, Size::B4 | Size::B8));
        let rex = 0x40 | (u8::from(size == Size::B8) << 3) | (r.0 >> 3);

        if rex != 0x40 {
            self.buf.put_u8(rex);
        }

        self.buf.put(&[0x0f, 0xc8 + (r.0 & 7)]);
    }

    fn bsf(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.sized(false, size, &[0x0f, 0xbc], dst.0, Rm::Reg(src.0), 0, false);
    }

    fn bsr(&mut self, size: Size, dst: Gpr, src: Gpr) {
        self.sized(false, size, &[0x0f, 0xbd], dst.0, Rm::Reg(src.0), 0, false);
    }

    fn setcc(&mut self, cond: Cond, dst: Gpr) {
        self.raw(
            &[],
            false,
            &[0x0f, 0x90 | cond as u8],
            0,
            Rm::Reg(dst.0),
            0,
            rex8(Size::B1, dst),
        );
    }

    fn cmovcc(&mut self, cond: Cond, size: Size, dst: Gpr, src: Gpr) {
        self.sized(
            false,
            size,
            &[0x0f, 0x40 | cond as u8],
            dst.0,
            Rm::Reg(src.0),
            0,
            false,
        );
    }

    fn jmp(&mut self, to: Label) {
        self.buf.put_u8(0xe9);

        let at = self.buf.pos();

        self.buf.fixup(at, to, FixupKind::Rel32);
        self.buf.put_u32(0);
    }

    fn jcc(&mut self, cond: Cond, to: Label) {
        self.buf.put(&[0x0f, 0x80 | cond as u8]);

        let at = self.buf.pos();

        self.buf.fixup(at, to, FixupKind::Rel32);
        self.buf.put_u32(0);
    }

    fn jmp_r(&mut self, r: Gpr) {
        self.raw(&[], false, &[0xff], 4, Rm::Reg(r.0), 0, false);
    }

    fn jmp_m(&mut self, m: &Mem) {
        self.raw(&[], false, &[0xff], 4, Rm::Mem(m), 0, false);
    }

    fn call_sym(&mut self, sym: SymId, kind: RelocKind) {
        debug_assert!(matches!(kind, RelocKind::X64Pc32 | RelocKind::X64Plt32));
        self.buf.put_u8(0xe8);

        let at = self.buf.pos();

        self.buf.reloc(at, kind, sym, -4);
        self.buf.put_u32(0);
    }

    fn call_r(&mut self, r: Gpr) {
        self.raw(&[], false, &[0xff], 2, Rm::Reg(r.0), 0, false);
    }

    fn call_m(&mut self, m: &Mem) {
        self.raw(&[], false, &[0xff], 2, Rm::Mem(m), 0, false);
    }

    fn ret(&mut self) {
        self.buf.put_u8(0xc3);
    }

    fn push(&mut self, r: Gpr) {
        self.plus_r(&[], false, 0x50, r.0, false);
    }

    fn pop(&mut self, r: Gpr) {
        self.plus_r(&[], false, 0x58, r.0, false);
    }

    fn verbatim(&mut self, bytes: &[u8]) {
        self.buf.put(bytes);
    }

    fn ud2(&mut self) {
        self.buf.put(&[0x0f, 0x0b]);
    }

    fn int3(&mut self) {
        self.buf.put_u8(0xcc);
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
        self.buf.put(&[0x48, 0x81, 0xec]);

        let at = self.buf.pos();

        self.buf.put_u32(0);
        at
    }

    fn lea_sym(&mut self, dst: Gpr, sym: SymId, addend: i32) {
        self.lea(dst, &Mem::rip(sym, addend));
    }

    fn mov_got(&mut self, dst: Gpr, sym: SymId) {
        self.buf.put_u8(0x48 | (dst.0 >> 3) << 2);
        self.buf.put(&[0x8b, 0x05 | ((dst.0 & 7) << 3)]);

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
        self.alu_op_rm(true, op, size, dst, src);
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

    fn sha(&mut self, op: ShaOp, dst: Xmm, src: Xmm) {
        let (code, imm): (&[u8], Option<u8>) = match op {
            ShaOp::Sha1Rnds4(n) => (&[0x0f, 0x3a, 0xcc], Some(n & 3)),
            ShaOp::Sha1Nexte => (&[0x0f, 0x38, 0xc8], None),
            ShaOp::Sha1Msg1 => (&[0x0f, 0x38, 0xc9], None),
            ShaOp::Sha1Msg2 => (&[0x0f, 0x38, 0xca], None),
            ShaOp::Sha256Rnds2 => (&[0x0f, 0x38, 0xcb], None),
            ShaOp::Sha256Msg1 => (&[0x0f, 0x38, 0xcc], None),
            ShaOp::Sha256Msg2 => (&[0x0f, 0x38, 0xcd], None),
        };

        self.raw(&[], false, code, dst.0, Rm::Reg(src.0), 0, false);

        if let Some(n) = imm {
            self.buf.put_u8(n);
        }
    }
}

/// Writes the `ModRM`, `SIB` and displacement of a memory operand with a base register into `out`
/// from `n`, answering where they end.
fn modrm_mem(out: &mut [u8; 16], mut n: usize, reg: u8, m: &Mem) -> usize {
    let Base::Reg(base) = m.base else {
        return n;
    };
    let reg = reg << 3;
    let b = base.0 & 7;
    // `rbp` and `r13` as a base mean "no base" at mod 0, so they take a displacement.
    let mode: u8 = if m.disp == 0 && b != 5 {
        0
    } else if i8::try_from(m.disp).is_ok() {
        1
    } else {
        2
    };

    // `rsp` and `r12` as a base mean "a SIB byte follows".
    if m.index.is_some() || b == 4 {
        let (index, scale) = match m.index {
            Some((i, s)) => {
                debug_assert_ne!(i, Gpr::RSP, "rsp cannot be an index");
                (i.0 & 7, s as u8)
            }
            None => (4, 0),
        };

        out[n & 15] = (mode << 6) | reg | 4;
        out[(n + 1) & 15] = (scale << 6) | (index << 3) | b;
        n += 2;
    } else {
        out[n & 15] = (mode << 6) | reg | b;
        n += 1;
    }

    match mode {
        1 => {
            out[n & 15] = m.disp as u8;
            n + 1
        }
        2 => {
            for (k, d) in m.disp.to_le_bytes().into_iter().enumerate() {
                out[(n + k) & 15] = d;
            }

            n + 4
        }
        _ => n,
    }
}

/// Writes `bytes` (prefixes or an opcode, a few bytes) into `out` from `n`, answering where they
/// end. The short lengths are spelled out, so no copy of a length known only at run time is made.
fn put_short(out: &mut [u8; 16], n: usize, bytes: &[u8]) -> usize {
    match *bytes {
        [] => n,
        [a] => {
            out[n & 15] = a;
            n + 1
        }
        [a, b] => {
            out[n & 15] = a;
            out[(n + 1) & 15] = b;
            n + 2
        }
        [a, b, c] => {
            out[n & 15] = a;
            out[(n + 1) & 15] = b;
            out[(n + 2) & 15] = c;
            n + 3
        }
        _ => {
            for (k, &x) in bytes.iter().enumerate() {
                out[(n + k) & 15] = x;
            }

            n + bytes.len()
        }
    }
}
