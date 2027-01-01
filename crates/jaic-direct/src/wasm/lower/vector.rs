//! `Inst::Vector`, `lookup` and `to_bits`: `v128` instructions in a procedure that may use
//! `simd128`, and one lane at a time in any other.
//!
//! Every operand is read before the result is written: the results of all pieces wait on the
//! operand stack, each above its address, and are stored from the top down.

use jaic::ir::{LaneKind, LaneOp, LaneSpec, Val};
use jaic_object::WasmTy;

use super::super::emit::{Emit, Op};
use super::super::select::{self, int_ops};
use super::super::simd::{Simd, SimdMem};
use super::Lower;

/// The operand addresses, each in a local.
#[derive(Clone, Copy)]
struct Operands {
    a: Option<u32>,
    b: Option<u32>,
    /// The second operand where it is a scalar.
    scalar: Option<Val>,
}

impl<E: Emit> Lower<'_, '_, E> {
    /// A local holding the address `v`, null-checked for an access of `kind`.
    fn checked_local(&mut self, v: Val, kind: u64) -> u32 {
        let offset = self.checked_addr(v, kind);

        if offset != 0 {
            self.ptr_const(offset as i64);
            self.e.op(int_ops(self.ptr).add);
        }

        let t = self.temp(self.ptr);

        self.e.local_set(t);
        t
    }

    pub(super) fn vector(&mut self, spec: LaneSpec, dst: Val, a: Val, b: Val) {
        let (vectors, has_scalar, _) = spec.operands();
        // Reads are checked before writes, as the loop does them.
        let from_a = (vectors > 0).then(|| self.checked_local(a, jaic::ir::NULL_READ));
        let from_b = (vectors > 1).then(|| self.checked_local(b, jaic::ir::NULL_READ));
        let to = self.checked_local(dst, jaic::ir::NULL_WRITE);
        let operands = Operands {
            a: from_a,
            b: from_b,
            scalar: has_scalar.then_some(b),
        };

        if self.simd {
            self.vector_pieces(spec, to, operands);
        } else {
            self.vector_lanes(spec, to, operands);
        }
    }

    // ---- simd128 ----------------------------------------------------------------------------

    fn vector_pieces(&mut self, spec: LaneSpec, to: u32, operands: Operands) {
        let bytes = spec.bytes() as u64;
        let pieces: Vec<(u64, u64)> = (0..bytes)
            .step_by(16)
            .map(|at| (at, (bytes - at).min(16)))
            .collect();

        for &(at, width) in &pieces {
            self.e.local_get(to);
            self.piece(spec, operands, at, width);
        }

        for &(at, width) in pieces.iter().rev() {
            let store = match width {
                4 => SimdMem::Store32,
                8 => SimdMem::Store64,
                _ => SimdMem::Store,
            };

            self.e.simd_mem(store, at);
        }
    }

    fn load_piece(&mut self, from: u32, at: u64, width: u64) {
        let load = match width {
            4 => SimdMem::Load32,
            8 => SimdMem::Load64,
            _ => SimdMem::Load,
        };

        self.e.local_get(from);
        self.e.simd_mem(load, at);
    }

    /// Pushes the first operand's piece.
    fn first(&mut self, operands: Operands, at: u64, width: u64) {
        self.load_piece(operands.a.expect("a vector operand"), at, width);
    }

    /// Pushes the second operand's piece, the scalar in every lane where it is one.
    fn second(&mut self, spec: LaneSpec, operands: Operands, at: u64, width: u64) {
        let Some(scalar) = operands.scalar else {
            return self.load_piece(operands.b.expect("a second vector"), at, width);
        };
        let splat = if spec.kind == LaneKind::Float {
            select::float(spec, Simd::SplatF32, Simd::SplatF64)
        } else {
            select::sized(
                spec,
                [
                    Simd::SplatI8,
                    Simd::SplatI16,
                    Simd::SplatI32,
                    Simd::SplatI64,
                ],
            )
        };

        self.push(scalar);
        self.e.simd(splat);
    }

    /// Both operands, as they are or with the top bit of every 64-bit lane flipped, which orders
    /// unsigned ones as signed: there is no unsigned 64-bit comparison.
    fn both(&mut self, spec: LaneSpec, operands: Operands, at: u64, width: u64) {
        let flip = spec.size == 8 && spec.kind == LaneKind::Unsigned;

        for second in [false, true] {
            if second {
                self.second(spec, operands, at, width);
            } else {
                self.first(operands, at, width);
            }

            if flip {
                self.e.i64_const(i64::MIN);
                self.e.simd(Simd::SplatI64);
                self.e.simd(Simd::Xor);
            }
        }
    }

    /// Pushes the result of one piece.
    fn piece(&mut self, spec: LaneSpec, operands: Operands, at: u64, width: u64) {
        use LaneOp as L;
        use Simd as S;

        let floating = spec.kind == LaneKind::Float;

        match spec.op {
            L::Splat => self.second(spec, operands, at, width),
            L::Not => {
                self.first(operands, at, width);
                self.e.simd(S::Not);
            }
            // There is no byte multiply: the even bytes and the odd ones, each in words.
            L::Mul if spec.size == 1 && !floating => {
                self.both(spec, operands, at, width);
                self.e.simd(S::MulI16);
                self.e.i32_const(8);
                self.e.simd(S::ShlI16);
                self.e.i32_const(8);
                self.e.simd(S::ShrUI16);
                self.first(operands, at, width);
                self.e.i32_const(8);
                self.e.simd(S::ShrUI16);
                self.second(spec, operands, at, width);
                self.e.i32_const(8);
                self.e.simd(S::ShrUI16);
                self.e.simd(S::MulI16);
                self.e.i32_const(8);
                self.e.simd(S::ShlI16);
                self.e.simd(S::Or);
            }
            // `a < b ? a : b` is `pmin(b, a)`, and `a > b ? a : b` is `pmax(b, a)`.
            L::Min | L::Max if floating => {
                self.second(spec, operands, at, width);
                self.first(operands, at, width);
                self.e.simd(if spec.op == L::Min {
                    select::float(spec, S::PminF32, S::PminF64)
                } else {
                    select::float(spec, S::PmaxF32, S::PmaxF64)
                });
            }
            // No 64-bit `min` or `max`: pick by the comparison.
            L::Min | L::Max if spec.size == 8 => {
                self.first(operands, at, width);
                self.second(spec, operands, at, width);
                self.both(spec, operands, at, width);
                self.e.simd(if spec.op == L::Min {
                    S::LtSI64
                } else {
                    S::GtSI64
                });
                self.e.simd(S::Bitselect);
            }
            _ => {
                let op = select::simd(spec);
                let ordered = matches!(spec.op, L::Lt | L::Le | L::Gt | L::Ge) && !floating;

                if ordered {
                    self.both(spec, operands, at, width);
                } else {
                    self.first(operands, at, width);
                    self.second(spec, operands, at, width);
                }

                self.e.simd(op);
            }
        }
    }

    // ---- one lane at a time -----------------------------------------------------------------

    fn vector_lanes(&mut self, spec: LaneSpec, to: u32, operands: Operands) {
        let size = u64::from(spec.size);
        let lanes = spec.bytes() as u64 / size;
        let store = select::lane_store(spec);

        for lane in 0..lanes {
            self.e.local_get(to);
            self.lane(spec, operands, lane * size);
        }

        for lane in (0..lanes).rev() {
            self.e.mem(store, lane * size);
        }
    }

    /// Pushes a lane of an operand as its type's value: an integer lane narrower than 32 bits is
    /// extended as its kind says.
    fn operand_lane(&mut self, spec: LaneSpec, operands: Operands, second: bool, at: u64) {
        let local = match (second, operands.scalar) {
            (true, Some(scalar)) => {
                return match (spec.kind, spec.size) {
                    (LaneKind::Signed, 1 | 2) => self.push_sext(scalar),
                    (LaneKind::Unsigned, 1 | 2) => self.push_zext(scalar),
                    _ => self.push(scalar),
                };
            }
            (true, None) => operands.b,
            (false, _) => operands.a,
        };
        let load = select::lane_load(spec.kind, spec.size);

        self.e.local_get(local.expect("a vector operand"));
        self.e.mem(load, at);
    }

    /// Pushes the result of the lane at byte `at`.
    fn lane(&mut self, spec: LaneSpec, operands: Operands, at: u64) {
        use LaneOp as L;

        let first = |l: &mut Self| l.operand_lane(spec, operands, false, at);
        let second = |l: &mut Self| l.operand_lane(spec, operands, true, at);
        let floating = spec.kind == LaneKind::Float;
        let wide = spec.size == 8;
        let ty = match (floating, wide) {
            (true, false) => WasmTy::F32,
            (true, true) => WasmTy::F64,
            (false, false) => WasmTy::I32,
            (false, true) => WasmTy::I64,
        };

        match spec.op {
            L::Splat => second(self),
            L::Not => {
                first(self);

                if wide {
                    self.e.i64_const(-1);
                    self.e.op(Op::I64Xor);
                } else {
                    self.e.i32_const(-1);
                    self.e.op(Op::I32Xor);
                }
            }
            L::Min | L::Max => {
                first(self);
                second(self);
                first(self);
                second(self);
                let order = if spec.op == L::Min {
                    L::Lt
                } else {
                    L::Gt
                };

                self.e
                    .op(select::cmp(select::lane_cmp(order, spec.kind), ty));
                self.e.select(ty);
            }
            op if select::compares(op) => {
                let compare = select::cmp(select::lane_cmp(op, spec.kind), ty);

                // 0 minus the comparison's 0 or 1: all ones where it held.
                if wide {
                    self.e.i64_const(0);
                } else {
                    self.e.i32_const(0);
                }

                first(self);
                second(self);
                self.e.op(compare);

                if wide {
                    self.e.op(Op::I64ExtendI32U);
                    self.e.op(Op::I64Sub);
                } else {
                    self.e.op(Op::I32Sub);
                }
            }
            op => {
                first(self);
                second(self);

                self.e.op(select::bin(select::lane_bin(op, spec.kind), ty));
            }
        }
    }

    // ---- lookup and to_bits -----------------------------------------------------------------

    /// `lookup` with `i8x16.swizzle`, which gives 0 for an index of 16 or more as `lookup` does.
    pub(super) fn swizzle_lookup(&mut self, dst: u32, table: u32, indices: u32, width: u8) {
        let pieces = u64::from(width) / 16;

        for piece in 0..pieces {
            self.e.local_get(dst);
            self.load_piece(table, 0, 16);
            self.load_piece(indices, piece * 16, 16);
            self.e.simd(Simd::Swizzle);
        }

        for piece in (0..pieces).rev() {
            self.e.simd_mem(SimdMem::Store, piece * 16);
        }
    }

    /// Pushes the `i64` whose bit i is the top bit of byte i, with `i8x16.bitmask`.
    pub(super) fn bitmask(&mut self, src: u32, width: u8) {
        for piece in 0..u64::from(width) / 16 {
            self.load_piece(src, piece * 16, 16);
            self.e.simd(Simd::BitmaskI8);
            self.e.op(Op::I64ExtendI32U);

            if piece > 0 {
                self.e.i64_const(16 * piece as i64);
                self.e.op(Op::I64Shl);
                self.e.op(Op::I64Or);
            }
        }
    }
}
