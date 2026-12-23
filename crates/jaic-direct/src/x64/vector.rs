//! `Inst::Vector` with SSE2, which every x86-64 processor has: 16 bytes a piece (8 or 4 for a
//! shorter vector).
//!
//! The IR's rules are the lane loop's: integers wrap, floats are IEEE, `min` is `a < b ? a : b`
//! (`minps` gives its second operand for a NaN or two zeros, as that does), and a comparison
//! gives lanes of all ones or zeros, where only `!=` holds for a NaN. Every operand is read
//! before the result is written: a vector of more than one piece is put together on the stack.
use jaic::ir::{LaneKind, LaneOp, LaneSpec, Val};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Emit, Gpr, Mem, Packed, PackedImm, PackedShift, Size, Xmm};

use super::lower::{X64Lower, plus, xmm};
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

fn pick(spec: LaneSpec, ops: [Packed; 4]) -> Packed {
    ops[spec.size.trailing_zeros() as usize]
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
        let pieces = bytes.div_ceil(16);
        let width = bytes.min(16);
        // More than one piece: the result waits on the stack until every piece is read.
        let staged = pieces > 1;

        if staged {
            self.e.alu_ri(Alu::Sub, Size::B8, Gpr::RSP, bytes as i32);
        }

        for piece in 0..pieces {
            let at = (piece * 16) as i32;
            let first = from_a.map(|m| plus(&m, at));

            match (&first, &from_b) {
                (Some(first), Some(second)) => {
                    self.load_piece(width, regs.x, first);
                    self.load_piece(width, regs.y, &plus(second, at));
                }
                (Some(first), None) => self.load_piece(width, regs.x, first),
                // A splat: the result is the broadcast scalar.
                _ => self.e.packed(Packed::Movdqa, regs.x, regs.y),
            }

            if spec.op != LaneOp::Splat {
                self.lanes(spec, regs, first.as_ref(), width);
            }

            let out = if staged {
                Mem::base(Gpr::RSP, at)
            } else {
                plus(&to, at)
            };

            self.store_piece(width, &out, regs.x);
        }

        if staged {
            for piece in 0..pieces {
                let at = (piece * 16) as i32;

                self.load_piece(16, regs.x, &Mem::base(Gpr::RSP, at));
                self.store_piece(16, &plus(&to, at), regs.x);
            }

            self.e.alu_ri(Alu::Add, Size::B8, Gpr::RSP, bytes as i32);
        }
    }

    fn load_piece(&mut self, width: usize, to: Xmm, from: &Mem) {
        match width {
            4 => self.e.fmov_rm(Prec::F32, to, from),
            8 => self.e.fmov_rm(Prec::F64, to, from),
            _ => self.e.movdqu_rm(to, from),
        }
    }

    fn store_piece(&mut self, width: usize, to: &Mem, from: Xmm) {
        match width {
            4 => self.e.fmov_mr(Prec::F32, to, from),
            8 => self.e.fmov_mr(Prec::F64, to, from),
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

        if spec.kind == LaneKind::Float {
            let from = self.float_use(cx, v, prec);

            self.e.packed(Packed::Movdqa, y, from);
        } else {
            let from = self.int_use(cx, v);

            self.e.fbits_from_gpr(prec, y, from);
        }

        match spec.size {
            1 => {
                self.e.packed(Packed::Punpcklbw, y, y);
                self.e.packed(Packed::Punpcklwd, y, y);
                self.e.packed_imm(PackedImm::Pshufd, y, y, 0);
            }
            2 => {
                self.e.packed(Packed::Punpcklwd, y, y);
                self.e.packed_imm(PackedImm::Pshufd, y, y, 0);
            }
            4 => self.e.packed_imm(PackedImm::Pshufd, y, y, 0),
            _ => self.e.packed(Packed::Punpcklqdq, y, y),
        }
    }

    /// `x` becomes `x op y`. `first` is where `x` was loaded from.
    fn lanes(&mut self, spec: LaneSpec, r: Regs, first: Option<&Mem>, width: usize) {
        let Regs {
            x,
            y,
            t,
            ..
        } = r;

        if spec.kind == LaneKind::Float {
            return self.float_lanes(spec, r);
        }

        match spec.op {
            LaneOp::Add => self.e.packed(
                pick(
                    spec,
                    [Packed::Paddb, Packed::Paddw, Packed::Paddd, Packed::Paddq],
                ),
                x,
                y,
            ),
            LaneOp::Sub => self.e.packed(
                pick(
                    spec,
                    [Packed::Psubb, Packed::Psubw, Packed::Psubd, Packed::Psubq],
                ),
                x,
                y,
            ),
            LaneOp::Mul => self.multiply(spec, r),
            LaneOp::And => self.e.packed(Packed::Pand, x, y),
            LaneOp::Or => self.e.packed(Packed::Por, x, y),
            LaneOp::Xor => self.e.packed(Packed::Pxor, x, y),
            LaneOp::Not => self.not(x, t),
            LaneOp::Eq => self.equal(spec, r),
            LaneOp::Ne => {
                self.equal(spec, r);
                self.not(x, t);
            }
            LaneOp::Gt => self.greater(spec, r, false),
            LaneOp::Lt => self.greater(spec, r, true),
            // `a >= b` is not `b > a`, and `a <= b` is not `a > b`.
            LaneOp::Ge => {
                self.greater(spec, r, true);
                self.not(x, t);
            }
            LaneOp::Le => {
                self.greater(spec, r, false);
                self.not(x, t);
            }
            LaneOp::Min | LaneOp::Max => {
                let min = spec.op == LaneOp::Min;
                let native = match (spec.size, spec.kind) {
                    (1, LaneKind::Unsigned) => Some((Packed::Pminub, Packed::Pmaxub)),
                    (2, LaneKind::Signed) => Some((Packed::Pminsw, Packed::Pmaxsw)),
                    _ => None,
                };

                if let Some((low, high)) = native {
                    let op = if min {
                        low
                    } else {
                        high
                    };

                    return self.e.packed(op, x, y);
                }

                // Where `a` is the one (`a < b` or `a > b`), then `a` there and `b` elsewhere.
                self.greater(spec, r, min);

                if let Some(first) = first {
                    self.load_piece(width, t, first);
                }

                self.e.packed(Packed::Pand, t, x);
                self.e.packed(Packed::Pandn, x, y);
                self.e.packed(Packed::Por, x, t);
            }
            LaneOp::Splat | LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => {
                unreachable!("not an operation of two vectors")
            }
        }
    }

    fn float_lanes(&mut self, spec: LaneSpec, r: Regs) {
        let Regs {
            x,
            y,
            t,
            ..
        } = r;
        let double = spec.size == 8;
        let op = |single, wide| {
            if double {
                wide
            } else {
                single
            }
        };
        let compare = if double {
            PackedImm::Cmppd
        } else {
            PackedImm::Cmpps
        };

        match spec.op {
            LaneOp::Add => self.e.packed(op(Packed::Addps, Packed::Addpd), x, y),
            LaneOp::Sub => self.e.packed(op(Packed::Subps, Packed::Subpd), x, y),
            LaneOp::Mul => self.e.packed(op(Packed::Mulps, Packed::Mulpd), x, y),
            LaneOp::Min => self.e.packed(op(Packed::Minps, Packed::Minpd), x, y),
            LaneOp::Max => self.e.packed(op(Packed::Maxps, Packed::Maxpd), x, y),
            LaneOp::Eq => self.e.packed_imm(compare, x, y, 0),
            LaneOp::Lt => self.e.packed_imm(compare, x, y, 1),
            LaneOp::Le => self.e.packed_imm(compare, x, y, 2),
            LaneOp::Ne => self.e.packed_imm(compare, x, y, 4),
            // Only `<` and `<=` are there: compare the other way round.
            LaneOp::Gt | LaneOp::Ge => {
                let predicate = if spec.op == LaneOp::Gt {
                    1
                } else {
                    2
                };

                self.e.packed(Packed::Movdqa, t, y);
                self.e.packed_imm(compare, t, x, predicate);
                self.e.packed(Packed::Movdqa, x, t);
            }
            _ => unreachable!("not an operation of float lanes"),
        }
    }

    fn not(&mut self, x: Xmm, t: Xmm) {
        self.e.packed(Packed::Pcmpeqd, t, t);
        self.e.packed(Packed::Pxor, x, t);
    }

    fn equal(&mut self, spec: LaneSpec, r: Regs) {
        let Regs {
            x,
            y,
            t,
            ..
        } = r;

        if spec.size < 8 {
            let op = pick(
                spec,
                [
                    Packed::Pcmpeqb,
                    Packed::Pcmpeqw,
                    Packed::Pcmpeqd,
                    Packed::Pcmpeqd,
                ],
            );

            return self.e.packed(op, x, y);
        }

        // Both dwords of a lane equal.
        self.e.packed(Packed::Pcmpeqd, x, y);
        self.e.packed_imm(PackedImm::Pshufd, t, x, 0xb1);
        self.e.packed(Packed::Pand, x, t);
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

        self.e.packed(Packed::Movdqa, s, y);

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
            self.e.fbits_from_gpr(Prec::F64, t, Gpr::R11);
            self.e.packed(Packed::Punpcklqdq, t, t);
            self.e.packed(Packed::Pxor, x, t);
            self.e.packed(Packed::Pxor, s, t);
        }

        let (p, q) = if swapped {
            (s, x)
        } else {
            (x, s)
        };

        if spec.size < 8 {
            let op = pick(
                spec,
                [
                    Packed::Pcmpgtb,
                    Packed::Pcmpgtw,
                    Packed::Pcmpgtd,
                    Packed::Pcmpgtd,
                ],
            );

            self.e.packed(op, p, q);

            if swapped {
                self.e.packed(Packed::Movdqa, x, s);
            }

            return;
        }

        // 64-bit lanes from 32-bit compares: the high halves decide, and where they are equal
        // the borrow of `q - p` does. Each lane's answer is then in its high dword.
        self.e.packed(Packed::Movdqa, t, q);
        self.e.packed(Packed::Psubq, t, p);
        self.e.packed(Packed::Movdqa, u, p);
        self.e.packed(Packed::Pcmpeqd, u, q);
        self.e.packed(Packed::Pand, t, u);
        self.e.packed(Packed::Movdqa, u, p);
        self.e.packed(Packed::Pcmpgtd, u, q);
        self.e.packed(Packed::Por, t, u);
        self.e.packed_imm(PackedImm::Pshufd, x, t, 0xf5);
    }

    fn multiply(&mut self, spec: LaneSpec, r: Regs) {
        let Regs {
            x,
            y,
            t,
            s,
            ..
        } = r;

        match spec.size {
            // The even bytes and the odd ones, each in words.
            1 => {
                self.e.packed(Packed::Movdqa, t, x);
                self.e.packed(Packed::Pmullw, t, y);
                self.e.packed(Packed::Movdqa, s, y);
                self.e.packed_shift(PackedShift::Psrlw, s, 8);
                self.e.packed_shift(PackedShift::Psrlw, x, 8);
                self.e.packed(Packed::Pmullw, x, s);
                self.e.packed_shift(PackedShift::Psllw, x, 8);
                self.e.packed_shift(PackedShift::Psllw, t, 8);
                self.e.packed_shift(PackedShift::Psrlw, t, 8);
                self.e.packed(Packed::Por, x, t);
            }
            2 => self.e.packed(Packed::Pmullw, x, y),
            // `pmuludq` multiplies lanes 0 and 2: again for 1 and 3.
            4 => {
                self.e.packed(Packed::Movdqa, t, x);
                self.e.packed(Packed::Pmuludq, t, y);
                self.e.packed_imm(PackedImm::Pshufd, x, x, 0xf5);
                self.e.packed_imm(PackedImm::Pshufd, s, y, 0xf5);
                self.e.packed(Packed::Pmuludq, x, s);
                self.e.packed_imm(PackedImm::Pshufd, t, t, 0x08);
                self.e.packed_imm(PackedImm::Pshufd, x, x, 0x08);
                self.e.packed(Packed::Punpckldq, t, x);
                self.e.packed(Packed::Movdqa, x, t);
            }
            // The low halves, plus the cross products moved up.
            _ => {
                self.e.packed(Packed::Movdqa, t, x);
                self.e.packed_shift(PackedShift::Psrlq, t, 32);
                self.e.packed(Packed::Pmuludq, t, y);
                self.e.packed(Packed::Movdqa, s, y);
                self.e.packed_shift(PackedShift::Psrlq, s, 32);
                self.e.packed(Packed::Pmuludq, s, x);
                self.e.packed(Packed::Paddq, t, s);
                self.e.packed_shift(PackedShift::Psllq, t, 32);
                self.e.packed(Packed::Pmuludq, x, y);
                self.e.packed(Packed::Paddq, x, t);
            }
        }
    }
}
