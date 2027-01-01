//! `Inst::Vector` with Advanced SIMD, which every arm64 processor has: 16 bytes a piece. A vector
//! of 4 or 8 bytes is loaded into the low end of a register, worked on whole and stored from it.
//!
//! The IR's rules are the lane loop's: integers wrap, floats are IEEE, `min` is `a < b ? a : b`,
//! and a comparison gives lanes of all ones or zeros, where only `!=` holds for a NaN. Every
//! operand is read before the result is written: the results of all pieces wait in registers.

use jaic::ir::{LaneKind, LaneOp, LaneSpec, Val};
use jaic_asm::a64::{BitmaskOp, Emit, Fpr, Gpr, LogicOp, Neon, ShiftOp, Size, Width};

use super::lower::{A64Lower, S0, S1, fpr, gpr};
use crate::func::cx::{Addr, AddrBase, FuncCx};
use crate::reg::RegClass;

/// The registers one piece is worked in.
#[derive(Clone, Copy)]
struct Regs {
    /// The first operand, and the result.
    x: Fpr,
    /// The second operand, which no operation changes.
    y: Fpr,
    t: Fpr,
}

fn at(base: Gpr, offset: usize) -> Addr {
    Addr {
        base: AddrBase::Reg(crate::reg::PReg::int(base.0)),
        index: None,
        disp: offset as i32,
    }
}

fn width_of(bytes: usize) -> Width {
    match bytes {
        4 => Width::B4,
        8 => Width::B8,
        _ => Width::B16,
    }
}

impl<E: Emit> A64Lower<'_, E> {
    /// The register holding the address `v`, null-checked for an access of `kind`.
    fn vector_address(&mut self, cx: &mut FuncCx<'_>, v: Val, kind: u64) -> Gpr {
        let r = gpr(cx.use_reg(self, v));

        self.null_check(cx, v, r, kind);
        r
    }

    fn load_piece(&mut self, dst: Fpr, base: Gpr, offset: usize, bytes: usize) {
        let width = width_of(bytes);
        let mem = self.mem(&at(base, offset), width);

        self.e.fload(width, dst, &mem);
    }

    fn store_piece(&mut self, src: Fpr, base: Gpr, offset: usize, bytes: usize) {
        let width = width_of(bytes);
        let mem = self.mem(&at(base, offset), width);

        self.e.fstore(width, src, &mem);
    }

    fn vector_temp(&mut self, cx: &mut FuncCx<'_>) -> Fpr {
        fpr(cx.temp(self, RegClass::Float))
    }

    pub(super) fn vector(&mut self, cx: &mut FuncCx<'_>, spec: LaneSpec, dst: Val, a: Val, b: Val) {
        let (vectors, has_scalar, _) = spec.operands();
        let bytes = spec.bytes();
        // Reads are checked before writes, as the loop does them.
        let from_a = (vectors > 0).then(|| self.vector_address(cx, a, jaic::ir::NULL_READ));
        let from_b = (vectors > 1).then(|| self.vector_address(cx, b, jaic::ir::NULL_READ));
        let to = self.vector_address(cx, dst, jaic::ir::NULL_WRITE);
        let y = self.vector_temp(cx);

        if has_scalar {
            if spec.kind == LaneKind::Float {
                let scalar = fpr(cx.use_reg(self, b));

                self.e.neon_dup_lane(spec.size, y, scalar);
            } else {
                let scalar = gpr(cx.use_reg(self, b));

                self.e.neon_dup(spec.size, y, scalar);
            }
        }

        let t = self.vector_temp(cx);
        let mut done = Vec::new();

        for offset in (0..bytes).step_by(16) {
            let width = (bytes - offset).min(16);
            let x = self.vector_temp(cx);

            if let Some(a) = from_a {
                self.load_piece(x, a, offset, width);
            }

            if let Some(b) = from_b {
                self.load_piece(y, b, offset, width);
            }

            if spec.op == LaneOp::Splat {
                self.e.neon(Neon::Orr, 1, x, y, y);
            } else {
                self.lanes(
                    spec,
                    Regs {
                        x,
                        y,
                        t,
                    },
                );
            }

            done.push((x, offset, width));
        }

        for (x, offset, width) in done {
            self.store_piece(x, to, offset, width);
        }
    }

    /// `x = x op y`.
    fn lanes(&mut self, spec: LaneSpec, regs: Regs) {
        let Regs {
            x,
            y,
            t,
        } = regs;
        let lane = spec.size;
        let floating = spec.kind == LaneKind::Float;
        let signed = spec.kind == LaneKind::Signed;
        let pick = |float: Neon, int: Neon| {
            if floating {
                float
            } else {
                int
            }
        };
        // `>` and `>=` for this lane type.
        let gt = if floating {
            Neon::FCmGt
        } else if signed {
            Neon::CmGt
        } else {
            Neon::CmHi
        };
        let ge = if floating {
            Neon::FCmGe
        } else if signed {
            Neon::CmGe
        } else {
            Neon::CmHs
        };

        match spec.op {
            LaneOp::Add => self.e.neon(pick(Neon::FAdd, Neon::Add), lane, x, x, y),
            LaneOp::Sub => self.e.neon(pick(Neon::FSub, Neon::Sub), lane, x, x, y),
            // There is no 64-bit multiply: each lane in the integer registers.
            LaneOp::Mul if lane == 8 && !floating => {
                for index in 0..2 {
                    self.e.neon_umov_d(S0, x, index);
                    self.e.neon_umov_d(S1, y, index);
                    self.e.madd(Size::X, S0, S0, S1, Gpr::ZR);
                    self.e.neon_ins_d(x, index, S0);
                }
            }
            LaneOp::Mul => self.e.neon(pick(Neon::FMul, Neon::Mul), lane, x, x, y),
            LaneOp::And => self.e.neon(Neon::And, lane, x, x, y),
            LaneOp::Or => self.e.neon(Neon::Orr, lane, x, x, y),
            LaneOp::Xor => self.e.neon(Neon::Eor, lane, x, x, y),
            LaneOp::Not => self.e.neon_not(x, x),
            // `a < b ? a : b` and `a > b ? a : b`: floats and 64-bit integers pick by the
            // comparison.
            LaneOp::Min | LaneOp::Max if floating || lane == 8 => {
                if spec.op == LaneOp::Min {
                    self.e.neon(gt, lane, t, y, x);
                } else {
                    self.e.neon(gt, lane, t, x, y);
                }

                self.e.neon(Neon::Bsl, lane, t, x, y);
                self.e.neon(Neon::Orr, 1, x, t, t);
            }
            LaneOp::Min => {
                let op = if signed {
                    Neon::SMin
                } else {
                    Neon::UMin
                };

                self.e.neon(op, lane, x, x, y);
            }
            LaneOp::Max => {
                let op = if signed {
                    Neon::SMax
                } else {
                    Neon::UMax
                };

                self.e.neon(op, lane, x, x, y);
            }
            LaneOp::Eq => self.e.neon(pick(Neon::FCmEq, Neon::CmEq), lane, x, x, y),
            LaneOp::Ne => {
                self.e.neon(pick(Neon::FCmEq, Neon::CmEq), lane, x, x, y);
                self.e.neon_not(x, x);
            }
            LaneOp::Lt => self.e.neon(gt, lane, x, y, x),
            LaneOp::Gt => self.e.neon(gt, lane, x, x, y),
            LaneOp::Le => self.e.neon(ge, lane, x, y, x),
            LaneOp::Ge => self.e.neon(ge, lane, x, x, y),
            LaneOp::Splat | LaneOp::ToBits | LaneOp::ReduceOr | LaneOp::ReduceAnd => {
                unreachable!("not an element-wise operation")
            }
        }
    }

    /// `(dst, table, indices)` over `width` bytes: `dst[i] = idx[i] < 16 ? table[idx[i]] : 0`,
    /// which is what `tbl` gives.
    pub(super) fn byte_lookup(&mut self, cx: &mut FuncCx<'_>, args: &[Val], width: u8) {
        let d = gpr(cx.use_reg(self, args[0]));
        let t = gpr(cx.use_reg(self, args[1]));
        let x = gpr(cx.use_reg(self, args[2]));
        let table = self.vector_temp(cx);
        let mut done = Vec::new();

        self.load_piece(table, t, 0, 16);

        for offset in (0..usize::from(width)).step_by(16) {
            let out = self.vector_temp(cx);

            self.load_piece(out, x, offset, 16);
            self.e.neon_tbl(out, table, out);
            done.push((out, offset));
        }

        for (out, offset) in done {
            self.store_piece(out, d, offset, 16);
        }
    }

    /// `(src) -> I64` over `width` bytes: bit `i` is the top bit of byte `i`.
    pub(super) fn sign_mask(&mut self, cx: &mut FuncCx<'_>, args: &[Val], result: Val, width: u8) {
        let s = gpr(cx.use_reg(self, args[0]));
        let acc = gpr(cx.temp(self, RegClass::Int));
        let x = self.vector_temp(cx);
        let weights = self.vector_temp(cx);

        // Byte i of each half weighs 1 << i.
        self.e.mov_imm(Size::X, S0, 0x8040_2010_0804_0201);
        self.e.neon_dup(8, weights, S0);
        self.e.mov_imm(Size::X, acc, 0);

        for offset in (0..usize::from(width)).step_by(16) {
            self.load_piece(x, s, offset, 16);
            self.e.neon_sign_bytes(x, x);
            self.e.neon(Neon::And, 1, x, x, weights);

            // Three rounds of pairwise sums leave each half's eight weights in one byte.
            for _ in 0..3 {
                self.e.neon(Neon::Addp, 1, x, x, x);
            }

            self.e.neon_umov_d(S0, x, 0);
            self.e.logic_ri(BitmaskOp::And, Size::X, S0, S0, 0xffff);

            if offset > 0 {
                self.e.shift_ri(ShiftOp::Lsl, Size::X, S0, S0, offset as u8);
            }

            self.e.logic_rr(LogicOp::Orr, Size::X, acc, acc, S0);
        }

        let d = gpr(cx.def_reg(self, result));

        self.e.mov_rr(Size::X, d, acc);
    }
}
