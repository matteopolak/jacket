//! The VEX-encoded (AVX and AVX2) instructions of [`super::Asm`].

use jaic_isa::x64::{self as isa, Enc, Map};
use jaic_object::RelocKind;

use super::modrm::{modrm_mem, put_short};
use super::{Asm, Rm, prefix};
use crate::x64::{Base, Gpr, Mem, Packed, PackedImm, PackedShift, Size, Xmm};

impl Asm {
    /// A VEX instruction: opcode `op` of `map` (1: `0F`, 2: `0F 38`) with the implied prefix
    /// `pre` (0 for none, `66` or `F3`), `L` set for `wide`, and `vvvv` the other source (0 when
    /// there is none). The two-byte form is used where it says the same.
    #[expect(clippy::too_many_arguments, reason = "the parts of one instruction")]
    fn vex(
        &mut self,
        map: u8,
        pre: u8,
        w: bool,
        wide: bool,
        op: u8,
        reg: u8,
        vvvv: u8,
        rm: Rm<'_>,
    ) {
        let pp = match pre {
            0x66 => 1,
            0xf3 => 2,
            0xf2 => 3,
            _ => 0,
        };
        let (x, b) = match rm {
            Rm::Reg(r) => (0, r >> 3),
            Rm::Mem(m) => match m.base {
                Base::Reg(base) => (m.index.map_or(0, |(i, _)| i.0 >> 3), base.0 >> 3),
                Base::Rip(_) => (0, 0),
            },
        };
        // `R`, `X`, `B` and `vvvv` are stored inverted.
        let r = u8::from(reg < 8) << 7;
        let last = ((!vvvv & 15) << 3) | (u8::from(wide) << 2) | pp;
        let mut out = [0u8; 16];
        let mut n = if map == 1 && !w && x == 0 && b == 0 {
            put_short(&mut out, 0, &[0xc5, r | last])
        } else {
            let first = r | (u8::from(x == 0) << 6) | (u8::from(b == 0) << 5) | map;

            put_short(&mut out, 0, &[0xc4, first, (u8::from(w) << 7) | last])
        };

        out[n & 15] = op;
        n += 1;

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
                        i64::from(m.disp) - 4,
                    );
                    n += 4;
                } else {
                    n = modrm_mem(&mut out, n, reg & 7, m);
                }
            }
        }

        self.buf.put_first(&out, n);
    }

    /// The 256-bit VEX form of a row; `vvvv` is the other source, 0 when there is none.
    fn vex_row(&mut self, enc: Enc, reg: u8, vvvv: u8, rm: Rm<'_>) {
        let map = match enc.map {
            Map::M38 => 2,
            _ => 1,
        };

        self.vex(map, prefix(enc), false, true, enc.op, reg, vvvv, rm);
    }

    pub(super) fn vex_ypacked(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        if op == Packed::Movdqa {
            // As `llvm-mc` does: the store opcode puts a high source in `R`, which the two-byte
            // prefix holds.
            if src.0 >= 8 && dst.0 < 8 {
                let mut store = op.enc();

                store.op = 0x7f;
                self.vex_row(store, src.0, 0, Rm::Reg(dst.0));
            } else {
                self.vex_row(op.enc(), dst.0, 0, Rm::Reg(src.0));
            }

            return;
        }

        // A commutative operation swaps its sources for the two-byte prefix, as `llvm-mc` does.
        let (first, second) = if op.commutes() && src.0 >= 8 && dst.0 < 8 {
            (src.0, dst.0)
        } else {
            (dst.0, src.0)
        };

        self.vex_row(op.enc(), dst.0, first, Rm::Reg(second));
    }

    pub(super) fn vex_ypacked_imm(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        let first = match op {
            PackedImm::Pshufd => 0,
            PackedImm::Cmpps | PackedImm::Cmppd => dst.0,
        };

        // `==` and `!=` (and their ordered counterparts) give the same lanes either way round.
        let (first, second) =
            if op != PackedImm::Pshufd && matches!(imm, 0 | 3 | 4 | 7) && src.0 >= 8 && dst.0 < 8 {
                (src.0, dst.0)
            } else {
                (first, src.0)
            };

        self.vex_row(op.enc(), dst.0, first, Rm::Reg(second));
        self.buf.put_u8(imm);
    }

    pub(super) fn vex_ypacked_shift(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        let enc = op.enc();

        self.vex_row(enc, enc.ext, dst.0, Rm::Reg(dst.0));
        self.buf.put_u8(count);
    }

    pub(super) fn vex_ymovdqu_rm(&mut self, dst: Xmm, src: &Mem) {
        self.vex_row(isa::MOVDQU_RM, dst.0, 0, Rm::Mem(src));
    }

    pub(super) fn vex_ymovdqu_mr(&mut self, dst: &Mem, src: Xmm) {
        self.vex_row(isa::MOVDQU_MR, src.0, 0, Rm::Mem(dst));
    }

    pub(super) fn vex_ybroadcast(&mut self, size: Size, dst: Xmm, src: Xmm) {
        let lane = match size {
            Size::B1 => 1,
            Size::B2 => 2,
            Size::B4 => 4,
            Size::B8 => 8,
        };

        self.vex_row(isa::broadcast(lane), dst.0, 0, Rm::Reg(src.0));
    }

    pub(super) fn vex_ybroadcast16(&mut self, dst: Xmm, src: &Mem) {
        self.vex_row(isa::VEX_BROADCASTI128, dst.0, 0, Rm::Mem(src));
    }

    pub(super) fn vex_yshufb(&mut self, dst: Xmm, order: Xmm) {
        self.vex_row(isa::VEX_PSHUFB, dst.0, dst.0, Rm::Reg(order.0));
    }

    pub(super) fn vex_ypmovmskb(&mut self, dst: Gpr, src: Xmm) {
        self.vex_row(isa::PMOVMSKB, dst.0, 0, Rm::Reg(src.0));
    }

    pub(super) fn vex_vmov_from_gpr(&mut self, size: Size, dst: Xmm, src: Gpr) {
        let enc = isa::MOVD_FROM_GPR;
        let w = size == Size::B8;

        self.vex(1, prefix(enc), w, false, enc.op, dst.0, 0, Rm::Reg(src.0));
    }

    pub(super) fn vex_vzeroupper(&mut self) {
        self.buf.put(&[0xc5, 0xf8, 0x77]);
    }
}
