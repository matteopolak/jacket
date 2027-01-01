//! `Inst::Vector` with SSE2, which every x86-64 processor has: 16 bytes a piece (8 or 4 for a
//! shorter vector). In a function that may use AVX2, 32 bytes are one `ymm` piece; the same
//! instruction sequence serves, as AVX2 works on each half of the register as SSE does on an
//! `xmm` one.
//!
//! `ymm` code never outlives its IR instruction: `vzeroupper` ends each one that used it, so
//! every call, return, trap and SSE instruction elsewhere finds the upper halves clear.
//! Only those 32-byte pieces are VEX instructions. `xmm6` to `xmm15`, whose low halves are
//! callee-saved on Windows, are not among that convention's registers here.
//!
//! The IR's rules are the lane loop's: integers wrap, floats are IEEE, `min` is `a < b ? a : b`
//! (`minps` gives its second operand for a NaN or two zeros, as that does), and a comparison
//! gives lanes of all ones or zeros, where only `!=` holds for a NaN. Every operand is read
//! before the result is written: a vector of more than one piece is put together on the stack.
use jaic::ir::{LaneKind, LaneSpec, Val};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Emit, Gpr, Mem, Packed, PackedImm, PackedShift, Size, Xmm};

use super::lower::{X64Lower, plus, xmm};
use super::select::{self, Lanes};
use crate::func::cx::FuncCx;
use crate::func::lower::TargetLower;
use crate::reg::RegClass;

/// The registers one piece is worked in.
#[derive(Clone, Copy)]
struct Regs {
    /// The first operand, and the result.
    x: Xmm,
    /// The second operand, which no operation changes.
    y: Xmm,
    /// Two the operations may use, and the scratch register.
    t: Xmm,
    s: Xmm,
    u: Xmm,
}

impl<E: Emit> X64Lower<'_, E> {
    pub(super) fn vector(&mut self, cx: &mut FuncCx<'_>, spec: LaneSpec, dst: Val, a: Val, b: Val) {
        let (vectors, has_scalar, _) = spec.operands();
        let bytes = spec.bytes();
        // Reads are checked before writes, as the loop does them.
        let from_a = (vectors > 0).then(|| self.access(cx, a, jaic::ir::NULL_READ));
        let from_b = (vectors > 1).then(|| self.access(cx, b, jaic::ir::NULL_READ));
        let to = self.access(cx, dst, jaic::ir::NULL_WRITE);
        let y = xmm(cx.temp(self, RegClass::Float));

        if has_scalar {
            self.broadcast(cx, spec, y, b);
        }

        let regs = Regs {
            x: xmm(cx.temp(self, RegClass::Float)),
            y,
            t: xmm(cx.temp(self, RegClass::Float)),
            s: xmm(cx.temp(self, RegClass::Float)),
            u: xmm(self.reg_info().scratch[1]),
        };
        let pieces = self.pieces(bytes);
        // More than one piece: the result waits on the stack until every piece is read.
        let staged = pieces.len() > 1;

        if staged {
            self.e.alu_ri(Alu::Sub, Size::B8, Gpr::RSP, bytes as i32);
        }

        for &(offset, width) in &pieces {
            let at = offset as i32;

            self.wide = width == 32;

            let first = from_a.map(|m| plus(&m, at));

            match (&first, &from_b) {
                (Some(first), Some(second)) => {
                    self.load_piece(width, regs.x, first);
                    self.load_piece(width, regs.y, &plus(second, at));
                }
                (Some(first), None) => self.load_piece(width, regs.x, first),
                // A splat: the result is the broadcast scalar.
                _ => self.p(Packed::Movdqa, regs.x, regs.y),
            }

            self.lanes(spec, regs, first.as_ref(), width);

            let out = if staged {
                Mem::base(Gpr::RSP, at)
            } else {
                plus(&to, at)
            };

            self.store_piece(width, &out, regs.x);
        }

        if staged {
            for &(offset, width) in &pieces {
                let at = offset as i32;

                self.load_piece(width, regs.x, &Mem::base(Gpr::RSP, at));
                self.store_piece(width, &plus(&to, at), regs.x);
            }

            self.e.alu_ri(Alu::Add, Size::B8, Gpr::RSP, bytes as i32);
        }

        self.wide = false;

        if pieces.iter().any(|&(_, width)| width == 32) {
            self.e.vzeroupper();
        }
    }

    /// The `(offset, width)` of each register-sized piece of a vector of `bytes`.
    fn pieces(&self, bytes: usize) -> Vec<(usize, usize)> {
        let mut pieces = Vec::new();
        let mut at = 0;

        while at < bytes {
            let left = bytes - at;
            let width = if self.avx2 && left >= 32 {
                32
            } else {
                left.min(16)
            };

            pieces.push((at, width));
            at += width;
        }

        pieces
    }

    /// `dst op= src`, on the `ymm` registers while a 32-byte piece is worked.
    fn p(&mut self, op: Packed, dst: Xmm, src: Xmm) {
        if self.wide {
            self.e.ypacked(op, dst, src);
        } else {
            self.e.packed(op, dst, src);
        }
    }

    fn pi(&mut self, op: PackedImm, dst: Xmm, src: Xmm, imm: u8) {
        if self.wide {
            self.e.ypacked_imm(op, dst, src, imm);
        } else {
            self.e.packed_imm(op, dst, src, imm);
        }
    }

    fn ps(&mut self, op: PackedShift, dst: Xmm, count: u8) {
        if self.wide {
            self.e.ypacked_shift(op, dst, count);
        } else {
            self.e.packed_shift(op, dst, count);
        }
    }

    fn load_piece(&mut self, width: usize, to: Xmm, from: &Mem) {
        match width {
            4 => self.e.fmov_rm(Prec::F32, to, from),
            8 => self.e.fmov_rm(Prec::F64, to, from),
            32 => self.e.ymovdqu_rm(to, from),
            _ => self.e.movdqu_rm(to, from),
        }
    }

    fn store_piece(&mut self, width: usize, to: &Mem, from: Xmm) {
        match width {
            4 => self.e.fmov_mr(Prec::F32, to, from),
            8 => self.e.fmov_mr(Prec::F64, to, from),
            32 => self.e.ymovdqu_mr(to, from),
            _ => self.e.movdqu_mr(to, from),
        }
    }

    /// Every lane of `y` the scalar `v`.
    fn broadcast(&mut self, cx: &mut FuncCx<'_>, spec: LaneSpec, y: Xmm, v: Val) {
        let prec = if spec.size == 8 {
            Prec::F64
        } else {
            Prec::F32
        };

        // A vector of 32 bytes or more starts with a `ymm` piece where there is one. The whole
        // register is filled with no SSE instruction, and the lower half serves a 16-byte one.
        if self.avx2 && spec.bytes() >= 32 {
            let lane = match spec.size {
                1 => Size::B1,
                2 => Size::B2,
                4 => Size::B4,
                _ => Size::B8,
            };
            let from = if spec.kind == LaneKind::Float {
                self.float_use(cx, v, prec)
            } else {
                let from = self.int_use(cx, v);
                let size = if spec.size == 8 {
                    Size::B8
                } else {
                    Size::B4
                };

                self.e.vmov_from_gpr(size, y, from);

                y
            };

            self.e.ybroadcast(lane, y, from);

            return;
        }

        if spec.kind == LaneKind::Float {
            let from = self.float_use(cx, v, prec);

            self.p(Packed::Movdqa, y, from);
        } else {
            let from = self.int_use(cx, v);

            self.e.fbits_from_gpr(prec, y, from);
        }

        match spec.size {
            1 => {
                self.p(Packed::Punpcklbw, y, y);
                self.p(Packed::Punpcklwd, y, y);
                self.pi(PackedImm::Pshufd, y, y, 0);
            }
            2 => {
                self.p(Packed::Punpcklwd, y, y);
                self.pi(PackedImm::Pshufd, y, y, 0);
            }
            4 => self.pi(PackedImm::Pshufd, y, y, 0),
            _ => self.p(Packed::Punpcklqdq, y, y),
        }
    }

    /// `x` becomes `x op y`, as [`select::lanes`] says. `first` is where `x` was loaded from.
    fn lanes(&mut self, spec: LaneSpec, r: Regs, first: Option<&Mem>, width: usize) {
        let Regs {
            x,
            y,
            t,
            ..
        } = r;

        match select::lanes(spec) {
            Lanes::Splat => {}
            Lanes::Packed(op) => self.p(op, x, y),
            Lanes::FloatCompare(op, predicate) => self.pi(op, x, y, predicate),
            Lanes::FloatCompareSwapped(op, predicate) => {
                self.p(Packed::Movdqa, t, y);
                self.pi(op, t, x, predicate);
                self.p(Packed::Movdqa, x, t);
            }
            Lanes::Not => self.not(x, t),
            Lanes::NotEqual(equal) => {
                self.p(equal, x, y);
                self.not(x, t);
            }
            Lanes::EqualQwords {
                negate,
            } => {
                self.equal_qwords(r);

                if negate {
                    self.not(x, t);
                }
            }
            Lanes::Greater {
                swapped,
                negate,
            } => {
                self.greater(spec, r, swapped);

                if negate {
                    self.not(x, t);
                }
            }
            Lanes::Pick {
                min,
            } => {
                // Where `a` is the one (`a < b` or `a > b`), then `a` there and `b` elsewhere.
                self.greater(spec, r, min);

                if let Some(first) = first {
                    self.load_piece(width, t, first);
                }

                self.p(Packed::Pand, t, x);
                self.p(Packed::Pandn, x, y);
                self.p(Packed::Por, x, t);
            }
            Lanes::MultiplyBytes => self.multiply_bytes(r),
            Lanes::MultiplyDwords => self.multiply_dwords(r),
            Lanes::MultiplyQwords => self.multiply_qwords(r),
            Lanes::NotElementwise => unreachable!("not an element-wise operation"),
        }
    }

    fn not(&mut self, x: Xmm, t: Xmm) {
        self.p(Packed::Pcmpeqd, t, t);
        self.p(Packed::Pxor, x, t);
    }

    /// Both dwords of a lane equal.
    fn equal_qwords(&mut self, r: Regs) {
        let Regs {
            x,
            y,
            t,
            ..
        } = r;

        self.p(Packed::Pcmpeqd, x, y);
        self.pi(PackedImm::Pshufd, t, x, 0xb1);
        self.p(Packed::Pand, x, t);
    }

    /// `x` becomes the mask of `x > y`, or with `swapped` of `y > x`.
    fn greater(&mut self, spec: LaneSpec, r: Regs, swapped: bool) {
        let Regs {
            x,
            y,
            t,
            s,
            u,
        } = r;

        self.p(Packed::Movdqa, s, y);

        // SSE2 compares signed lanes only: unsigned ones are ordered as signed ones are once
        // their top bits are flipped.
        if spec.kind == LaneKind::Unsigned {
            let tops: u64 = match spec.size {
                1 => 0x8080_8080_8080_8080,
                2 => 0x8000_8000_8000_8000,
                4 => 0x8000_0000_8000_0000,
                _ => 0x8000_0000_0000_0000,
            };

            self.e.mov_ri(Size::B8, Gpr::R11, tops as i64);

            if self.wide {
                self.e.vmov_from_gpr(Size::B8, t, Gpr::R11);
                self.e.ybroadcast(Size::B8, t, t);
            } else {
                self.e.fbits_from_gpr(Prec::F64, t, Gpr::R11);
                self.p(Packed::Punpcklqdq, t, t);
            }

            self.p(Packed::Pxor, x, t);
            self.p(Packed::Pxor, s, t);
        }

        let (p, q) = if swapped {
            (s, x)
        } else {
            (x, s)
        };

        if spec.size < 8 {
            let op = select::greater_than(spec.size);

            self.p(op, p, q);

            if swapped {
                self.p(Packed::Movdqa, x, s);
            }

            return;
        }

        // 64-bit lanes from 32-bit compares: the high halves decide, and where they are equal
        // the borrow of `q - p` does. Each lane's answer is then in its high dword.
        self.p(Packed::Movdqa, t, q);
        self.p(Packed::Psubq, t, p);
        self.p(Packed::Movdqa, u, p);
        self.p(Packed::Pcmpeqd, u, q);
        self.p(Packed::Pand, t, u);
        self.p(Packed::Movdqa, u, p);
        self.p(Packed::Pcmpgtd, u, q);
        self.p(Packed::Por, t, u);
        self.pi(PackedImm::Pshufd, x, t, 0xf5);
    }

    /// The even bytes and the odd ones, each in words.
    fn multiply_bytes(&mut self, r: Regs) {
        let Regs {
            x,
            y,
            t,
            s,
            ..
        } = r;

        self.p(Packed::Movdqa, t, x);
        self.p(Packed::Pmullw, t, y);
        self.p(Packed::Movdqa, s, y);
        self.ps(PackedShift::Psrlw, s, 8);
        self.ps(PackedShift::Psrlw, x, 8);
        self.p(Packed::Pmullw, x, s);
        self.ps(PackedShift::Psllw, x, 8);
        self.ps(PackedShift::Psllw, t, 8);
        self.ps(PackedShift::Psrlw, t, 8);
        self.p(Packed::Por, x, t);
    }

    /// `pmuludq` multiplies lanes 0 and 2: again for 1 and 3.
    fn multiply_dwords(&mut self, r: Regs) {
        let Regs {
            x,
            y,
            t,
            s,
            ..
        } = r;

        self.p(Packed::Movdqa, t, x);
        self.p(Packed::Pmuludq, t, y);
        self.pi(PackedImm::Pshufd, x, x, 0xf5);
        self.pi(PackedImm::Pshufd, s, y, 0xf5);
        self.p(Packed::Pmuludq, x, s);
        self.pi(PackedImm::Pshufd, t, t, 0x08);
        self.pi(PackedImm::Pshufd, x, x, 0x08);
        self.p(Packed::Punpckldq, t, x);
        self.p(Packed::Movdqa, x, t);
    }

    /// The low halves, plus the cross products moved up.
    fn multiply_qwords(&mut self, r: Regs) {
        let Regs {
            x,
            y,
            t,
            s,
            ..
        } = r;

        self.p(Packed::Movdqa, t, x);
        self.ps(PackedShift::Psrlq, t, 32);
        self.p(Packed::Pmuludq, t, y);
        self.p(Packed::Movdqa, s, y);
        self.ps(PackedShift::Psrlq, s, 32);
        self.p(Packed::Pmuludq, s, x);
        self.p(Packed::Paddq, t, s);
        self.ps(PackedShift::Psllq, t, 32);
        self.p(Packed::Pmuludq, x, y);
        self.p(Packed::Paddq, x, t);
    }
}
