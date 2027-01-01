//! The intrinsics wasm has an answer for.
use jaic::ir::{AtomicOp, CheckReason, Inst, Intrinsic, IntrinsicInst, MathOp, Ty, Val};
use jaic_object::WasmTy;

use super::{Lower, int_ops, narrow, width_mask};
use crate::wasm::emit::{Emit, Mem, Op};

/// The `math.h` functions a module imports for itself, in the order of
/// [`libm`](super::Extra::libm).
#[derive(Clone, Copy)]
pub(super) enum Libm {
    Sin,
    Cos,
    Fma,
}

/// How a float math function is done.
#[derive(Clone, Copy)]
pub(super) enum Math {
    /// One instruction: of `f32`, and of `f64`.
    Instruction(Op, Op),
    /// A sequence: `nearest` rounds halfway cases to even.
    RoundAway,
    /// A library call.
    Call(Libm),
}

pub(super) const fn math(op: MathOp) -> Math {
    match op {
        MathOp::Sqrt => Math::Instruction(Op::F32Sqrt, Op::F64Sqrt),
        MathOp::Abs => Math::Instruction(Op::F32Abs, Op::F64Abs),
        MathOp::Floor => Math::Instruction(Op::F32Floor, Op::F64Floor),
        MathOp::Ceil => Math::Instruction(Op::F32Ceil, Op::F64Ceil),
        MathOp::Trunc => Math::Instruction(Op::F32Trunc, Op::F64Trunc),
        MathOp::RoundEven => Math::Instruction(Op::F32Nearest, Op::F64Nearest),
        MathOp::RoundAway => Math::RoundAway,
        MathOp::Sin => Math::Call(Libm::Sin),
        MathOp::Cos => Math::Call(Libm::Cos),
        MathOp::Fma => Math::Call(Libm::Fma),
    }
}

impl<E: Emit> Lower<'_, '_, E> {
    pub(super) fn result(&mut self, call: &IntrinsicInst, i: usize) {
        match call.results.get(i) {
            Some(&r) => self.define(r),
            None => self.e.op(Op::Drop),
        }
    }

    pub(super) fn intrinsic(&mut self, call: &IntrinsicInst) {
        let args = &call.args;
        let rty = call.results.first().map(|&r| self.ty(r));

        match call.op {
            Intrinsic::Memcpy | Intrinsic::Memset => {
                self.push(args[0]);
                self.push_byte_or_src(call);
                self.push_as_ptr(args[2]);

                if call.op == Intrinsic::Memcpy {
                    self.e.memory_copy();
                } else {
                    self.e.memory_fill();
                }
            }
            Intrinsic::Memcmp => self.memcmp(call),
            Intrinsic::CompareAndSwap | Intrinsic::AtomicCas(..) => {
                // One thread: a plain load, compare and store.
                // A float is compared, and kept, as its bits.
                let ty = bits_ty(self.ty(args[1]));
                let p = self.in_local(args[0]);
                let old = self.temp(self.sh.wty(ty));

                self.e.local_get(p);
                self.e.mem(self.load_kind(ty), 0);
                self.e.local_set(old);

                let ok = self.temp(WasmTy::I32);

                self.e.local_get(old);
                self.cmp_with(ty, args[1]);
                self.e.local_tee(ok);
                self.e.if_(None);
                self.e.local_get(p);
                self.push_as_bits(args[2]);
                self.e.mem(self.store_kind(ty), 0);
                self.e.end();
                self.e.local_get(ok);
                self.result(call, 0);
                self.e.local_get(old);
                self.bits_as(self.ty(args[1]));
                self.result(call, 1);
            }
            Intrinsic::AtomicLoad(_) | Intrinsic::VolatileLoad => {
                let ty = rty.expect("a load has a result");
                let off = self.addr(args[0]);

                self.e.mem(self.load_kind(ty), off);
                self.result(call, 0);
            }
            Intrinsic::AtomicStore(_) | Intrinsic::VolatileStore => {
                let ty = self.ty(args[1]);
                let off = self.addr(args[0]);

                self.push(args[1]);
                self.e.mem(self.store_kind(ty), off);
            }
            Intrinsic::AtomicRmw(op, _) => {
                let ty = bits_ty(self.ty(args[1]));
                let w = self.sh.wty(ty);
                let ops = int_ops(w);
                let p = self.in_local(args[0]);
                let old = self.temp(w);

                self.e.local_get(p);
                self.e.mem(self.load_kind(ty), 0);
                self.e.local_set(old);
                self.e.local_get(p);

                if op != AtomicOp::Xchg {
                    self.e.local_get(old);
                }

                self.push_as_bits(args[1]);

                match op {
                    AtomicOp::Xchg => {}
                    AtomicOp::Add => self.e.op(ops.add),
                    AtomicOp::Sub => self.e.op(ops.sub),
                    AtomicOp::And => self.e.op(ops.and),
                    AtomicOp::Or => self.e.op(ops.or),
                    AtomicOp::Xor => self.e.op(ops.xor),
                }

                self.e.mem(self.store_kind(ty), 0);
                self.e.local_get(old);
                self.bits_as(self.ty(args[1]));
                self.result(call, 0);
            }
            Intrinsic::DebugBreak => self.e.op(Op::Unreachable),
            Intrinsic::Trap => {
                if let Some(&reason) = args.first()
                    && let Some(&Inst::IConst {
                        value, ..
                    }) = self.def_inst(reason)
                {
                    self.report(value, &|l| l.e.i64_const(0), &|l| l.e.i64_const(0), Some(1));
                }

                self.e.op(Op::Unreachable);
            }
            Intrinsic::BoundsCheck => {
                let (i, n) = (self.in_local_i64(args[0]), self.in_local_i64(args[1]));

                self.e.local_get(i);
                self.e.local_get(n);
                // Signed `0 <= index < count`: unsigned says that unless the count is negative.
                self.e.op(Op::I64GeU);
                self.e.local_get(n);
                self.e.i64_const(0);
                self.e.op(Op::I64LtS);
                self.e.op(Op::I32Or);
                self.e.if_(None);
                self.report(
                    CheckReason::Bounds as u64,
                    &|l| l.e.local_get(i),
                    &|l| l.e.local_get(n),
                    Some(1),
                );
                self.e.op(Op::Unreachable);
                self.e.end();
            }
            Intrinsic::CheckFailed => {
                let constant = |l: &Self, v: Val| match l.def_inst(v) {
                    Some(&Inst::IConst {
                        value, ..
                    }) => Some(value),
                    _ => None,
                };
                let reason = constant(self, args[0]).unwrap_or(0);
                let fatal = constant(self, args[3]);
                let (a, b) = (self.in_local_i64(args[1]), self.in_local_i64(args[2]));

                self.report(
                    reason,
                    &|l| l.e.local_get(a),
                    &|l| l.e.local_get(b),
                    Some(fatal.map_or(1, |f| i64::from(f != 0))),
                );

                if fatal.is_none_or(|f| f != 0) {
                    self.e.op(Op::Unreachable);
                }
            }
            Intrinsic::CompilerWrite => {
                self.push_i64(args[1]);
                self.push(args[0]);
                self.push_zext(args[2]);
                self.e.call(self.sh.extra.write_string);
            }
            Intrinsic::Math(op) => {
                self.math(math(op), args, rty == Some(Ty::F32));
                self.result(call, 0);
            }
            Intrinsic::ReturnAddress => {
                self.ptr_const(0);
                self.result(call, 0);
            }
            Intrinsic::Pause | Intrinsic::BlackBoxMemory => {}
            Intrinsic::BlackBox => {
                self.push(args[0]);
                self.result(call, 0);
            }
            Intrinsic::IsCompileTime => {
                self.e.i32_const(0);
                self.result(call, 0);
            }
            Intrinsic::DynamicSpecialize(_) => {
                // Only compile-time code runs it (`Compiler::check_dynamic_specialize`): a program
                // that gets here traps, as on the native targets. The result is a zero no one
                // reads, so that the code after it still validates.
                self.e.op(Op::Unreachable);

                if let Some(&r) = call.results.first() {
                    match self.wty(r) {
                        WasmTy::F32 => self.e.f32_const(0),
                        WasmTy::F64 => self.e.f64_const(0),
                        w => self.int_const(w, 0),
                    }

                    self.define(r);
                }
            }
            Intrinsic::Popcount | Intrinsic::Ctlz | Intrinsic::Cttz => self.bit_count(call),
            Intrinsic::Bswap => self.bswap(call),
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => self.overflow(call),
            Intrinsic::MulWide => self.mul_wide(call),
            Intrinsic::WideInt(op, signed) => self.wide_int(op, signed, args),
            Intrinsic::ByteLookup(width) => self.byte_lookup(call, width),
            Intrinsic::SignMask(width) => self.sign_mask(call, width),
            other => unreachable!("`check::scan` refuses Intrinsic({other:?}) on wasm"),
        }
    }

    /// Memset's byte or Memcpy's source.
    pub(super) fn push_byte_or_src(&mut self, call: &IntrinsicInst) {
        let v = call.args[1];

        if call.op == Intrinsic::Memset {
            match self.wty(v) {
                WasmTy::I64 => {
                    self.push(v);
                    self.e.op(Op::I32WrapI64);
                }
                _ => self.push(v),
            }
        } else {
            self.push(v);
        }
    }

    /// Compares the value on the stack with `b`, of type `ty`, for equality.
    pub(super) fn cmp_with(&mut self, ty: Ty, b: Val) {
        let ops = int_ops(self.sh.wty(ty));

        if narrow(ty) {
            self.e.i32_const(width_mask(ty));
            self.e.op(Op::I32And);
            self.push_zext(b);
        } else {
            self.push_as_bits(b);
        }

        self.e.op(ops.eq);
    }

    /// `v`, a float as the integer of its bits.
    fn push_as_bits(&mut self, v: Val) {
        self.push(v);

        match self.ty(v) {
            Ty::F32 => self.e.op(Op::I32ReinterpretF32),
            Ty::F64 => self.e.op(Op::I64ReinterpretF64),
            _ => {}
        }
    }

    /// The integer bits on the stack as a value of type `ty`.
    fn bits_as(&mut self, ty: Ty) {
        match ty {
            Ty::F32 => self.e.op(Op::F32ReinterpretI32),
            Ty::F64 => self.e.op(Op::F64ReinterpretI64),
            _ => {}
        }
    }

    pub(super) fn push_i64(&mut self, v: Val) {
        match self.wty(v) {
            WasmTy::I32 => {
                self.push_zext(v);
                self.e.op(Op::I64ExtendI32U);
            }
            _ => self.push(v),
        }
    }

    pub(super) fn in_local_i64(&mut self, v: Val) -> u32 {
        if self.wty(v) == WasmTy::I64 {
            return self.in_local(v);
        }

        let t = self.temp(WasmTy::I64);

        self.push_sext(v);
        self.e.op(Op::I64ExtendI32S);
        self.e.local_set(t);
        t
    }

    /// A float math function of `args`, left on the stack.
    pub(super) fn math(&mut self, how: Math, args: &[Val], f32: bool) {
        match how {
            Math::Instruction(single, double) => {
                self.push(args[0]);
                self.e.op(if f32 {
                    single
                } else {
                    double
                });
            }
            Math::RoundAway => self.round_away(args[0], f32),
            Math::Call(which) => {
                for &a in args {
                    self.push(a);
                }

                // The `f32` functions follow the `f64` ones.
                let which = which as usize
                    + if f32 {
                        3
                    } else {
                        0
                    };

                self.e.call(self.sh.extra.libm[which]);
            }
        }
    }

    fn round_away(&mut self, x_value: Val, f32: bool) {
        // Half away from zero: t = trunc(x); |x - t| >= 0.5 ? t + copysign(1, x) : t.
        let (ty, trunc, sub, abs, ge, add, copysign) = if f32 {
            (
                WasmTy::F32,
                Op::F32Trunc,
                Op::F32Sub,
                Op::F32Abs,
                Op::F32Ge,
                Op::F32Add,
                Op::F32Copysign,
            )
        } else {
            (
                WasmTy::F64,
                Op::F64Trunc,
                Op::F64Sub,
                Op::F64Abs,
                Op::F64Ge,
                Op::F64Add,
                Op::F64Copysign,
            )
        };
        let half = |l: &mut Self, v: f64| {
            if f32 {
                l.e.f32_const((v as f32).to_bits());
            } else {
                l.e.f64_const(v.to_bits());
            }
        };
        let x = self.temp(ty);
        let t = self.temp(ty);

        self.push(x_value);
        self.e.local_tee(x);
        self.e.op(trunc);
        self.e.local_tee(t);
        half(self, 1.0);
        self.e.local_get(x);
        self.e.op(copysign);
        self.e.op(add);
        self.e.local_get(t);
        self.e.local_get(x);
        self.e.local_get(t);
        self.e.op(sub);
        self.e.op(abs);
        half(self, 0.5);
        self.e.op(ge);
        self.e.select(ty);
    }

    /// `Popcount`, `Ctlz` and `Cttz` of `(x, bits)`.
    pub(super) fn bit_count(&mut self, call: &IntrinsicInst) {
        let x = call.args[0];
        let ty = self.ty(x);
        let ops = int_ops(self.sh.wty(ty));
        let w = ops.ty;

        self.push_zext(x);

        match call.op {
            Intrinsic::Popcount => self.e.op(ops.popcnt),
            Intrinsic::Ctlz => {
                // The count at the register's width, less the bits above the value's.
                self.e.op(ops.clz);
                self.int_const(w, i64::from(ops.bits));
                self.push_bits(call.args[1], w);
                self.e.op(ops.sub);
                self.e.op(ops.sub);
            }
            _ => {
                let t = self.temp(w);

                self.e.op(ops.ctz);
                self.e.local_tee(t);
                self.push_bits(call.args[1], w);
                self.e.local_get(t);
                self.push_bits(call.args[1], w);
                self.e.op(ops.lt_u);
                self.e.select(w);
            }
        }

        if let Some(&r) = call.results.first()
            && self.wty(r) != w
        {
            self.e.op(if w == WasmTy::I64 {
                Op::I32WrapI64
            } else {
                Op::I64ExtendI32U
            });
        }

        self.result(call, 0);
    }

    /// Pushes the `bits` operand as `w`.
    pub(super) fn push_bits(&mut self, v: Val, w: WasmTy) {
        self.push_zext(v);

        match (self.wty(v), w) {
            (WasmTy::I64, WasmTy::I32) => self.e.op(Op::I32WrapI64),
            (WasmTy::I32, WasmTy::I64) => self.e.op(Op::I64ExtendI32U),
            _ => {}
        }
    }

    /// `Bswap(x, bits)`: the bytes of `x` reversed within `bits`.
    pub(super) fn bswap(&mut self, call: &IntrinsicInst) {
        self.byte_swap_of(call.args[0]);
        self.result(call, 0);
    }

    /// Pushes `x` with the bytes of its type reversed.
    pub(super) fn byte_swap_of(&mut self, x: Val) {
        let w = self.wty(x);
        let ops = int_ops(w);
        let bytes = match self.ty(x) {
            Ty::I8 => 1,
            Ty::I16 => 2,
            Ty::I32 => 4,
            _ => ops.bits / 8,
        };
        let t = self.temp(w);

        self.push(x);
        self.e.local_set(t);
        self.int_const(w, 0);

        for i in 0..bytes {
            // byte i moves to byte (bytes - 1 - i).
            self.e.local_get(t);
            self.int_const(w, i64::from(i * 8));
            self.e.op(ops.shr_u);
            self.int_const(w, 0xff);
            self.e.op(ops.and);
            self.int_const(w, i64::from((bytes - 1 - i) * 8));
            self.e.op(ops.shl);
            self.e.op(ops.or);
        }
    }

    /// Pushes `x` with the bits of its type reversed: swaps of ever larger groups at the
    /// register's width, then a shift down to the type's.
    pub(super) fn bit_reverse_of(&mut self, x: Val) {
        let w = self.wty(x);
        let ops = int_ops(w);
        let bits = match self.ty(x) {
            Ty::I8 => 8,
            Ty::I16 => 16,
            Ty::I32 => 32,
            _ => ops.bits,
        };
        let t = self.temp(w);
        let mut group = 1;

        self.push(x);
        self.e.local_set(t);

        while group < ops.bits {
            let mut mask = 0u64;
            let mut at = 0;

            while at < ops.bits {
                mask |= ((1u64 << group) - 1) << at;
                at += 2 * group;
            }

            // t = ((t >> group) & mask) | ((t & mask) << group)
            self.e.local_get(t);
            self.int_const(w, i64::from(group));
            self.e.op(ops.shr_u);
            self.int_const(w, mask as i64);
            self.e.op(ops.and);
            self.e.local_get(t);
            self.int_const(w, mask as i64);
            self.e.op(ops.and);
            self.int_const(w, i64::from(group));
            self.e.op(ops.shl);
            self.e.op(ops.or);
            self.e.local_set(t);
            group *= 2;
        }

        self.e.local_get(t);

        if bits < ops.bits {
            self.int_const(w, i64::from(ops.bits - bits));
            self.e.op(ops.shr_u);
        }
    }

    /// The overflow checks of `(a, b, width_bytes)`.
    pub(super) fn overflow(&mut self, call: &IntrinsicInst) {
        let width = match self.def_inst(call.args[2]) {
            Some(&Inst::IConst {
                value, ..
            }) => value.min(8) as u32,
            _ => 8,
        };
        let signed = matches!(
            call.op,
            Intrinsic::SAddOverflow | Intrinsic::SSubOverflow | Intrinsic::SMulOverflow
        );
        let a = self.temp(WasmTy::I64);
        let b = self.temp(WasmTy::I64);
        let r = self.temp(WasmTy::I64);
        let bits = width * 8;

        // Both operands as i64 of the width, sign- or zero-extended.
        for (v, t) in [(call.args[0], a), (call.args[1], b)] {
            self.push_i64(v);

            if bits < 64 {
                if signed {
                    self.e.i64_const(i64::from(64 - bits));
                    self.e.op(Op::I64Shl);
                    self.e.i64_const(i64::from(64 - bits));
                    self.e.op(Op::I64ShrS);
                } else {
                    self.e.i64_const(((1u64 << bits) - 1) as i64);
                    self.e.op(Op::I64And);
                }
            }

            self.e.local_set(t);
        }

        let op = match call.op {
            Intrinsic::SAddOverflow | Intrinsic::UAddOverflow => Op::I64Add,
            Intrinsic::SSubOverflow | Intrinsic::USubOverflow => Op::I64Sub,
            _ => Op::I64Mul,
        };

        self.e.local_get(a);
        self.e.local_get(b);
        self.e.op(op);
        self.e.local_set(r);

        if bits < 64 {
            // Exact in 64 bits: the result must be the value of the width.
            self.e.local_get(r);

            if signed {
                self.e.i64_const(i64::from(64 - bits));
                self.e.op(Op::I64Shl);
                self.e.i64_const(i64::from(64 - bits));
                self.e.op(Op::I64ShrS);
            } else {
                self.e.i64_const(((1u64 << bits) - 1) as i64);
                self.e.op(Op::I64And);
            }

            self.e.local_get(r);
            self.e.op(Op::I64Ne);
        } else {
            match (call.op, signed) {
                (Intrinsic::SAddOverflow, _) => {
                    // ((a ^ r) & (b ^ r)) < 0
                    self.e.local_get(a);
                    self.e.local_get(r);
                    self.e.op(Op::I64Xor);
                    self.e.local_get(b);
                    self.e.local_get(r);
                    self.e.op(Op::I64Xor);
                    self.e.op(Op::I64And);
                    self.e.i64_const(0);
                    self.e.op(Op::I64LtS);
                }
                (Intrinsic::SSubOverflow, _) => {
                    // ((a ^ b) & (a ^ r)) < 0
                    self.e.local_get(a);
                    self.e.local_get(b);
                    self.e.op(Op::I64Xor);
                    self.e.local_get(a);
                    self.e.local_get(r);
                    self.e.op(Op::I64Xor);
                    self.e.op(Op::I64And);
                    self.e.i64_const(0);
                    self.e.op(Op::I64LtS);
                }
                (Intrinsic::UAddOverflow, _) => {
                    self.e.local_get(r);
                    self.e.local_get(a);
                    self.e.op(Op::I64LtU);
                }
                (Intrinsic::USubOverflow, _) => {
                    self.e.local_get(a);
                    self.e.local_get(b);
                    self.e.op(Op::I64LtU);
                }
                (_, true) => {
                    // a != 0 && (r / a != b || (a == -1 && b == MIN)).
                    self.e.local_get(a);
                    self.e.op(Op::I64Eqz);
                    self.e.if_(Some(WasmTy::I32));
                    self.e.i32_const(0);
                    self.e.else_();
                    self.e.local_get(a);
                    self.e.i64_const(-1);
                    self.e.op(Op::I64Eq);
                    self.e.if_(Some(WasmTy::I32));
                    self.e.local_get(b);
                    self.e.i64_const(i64::MIN);
                    self.e.op(Op::I64Eq);
                    self.e.else_();
                    self.e.local_get(r);
                    self.e.local_get(a);
                    self.e.op(Op::I64DivS);
                    self.e.local_get(b);
                    self.e.op(Op::I64Ne);
                    self.e.end();
                    self.e.end();
                }
                _ => {
                    // a != 0 && r / a != b, unsigned.
                    self.e.local_get(a);
                    self.e.op(Op::I64Eqz);
                    self.e.if_(Some(WasmTy::I32));
                    self.e.i32_const(0);
                    self.e.else_();
                    self.e.local_get(r);
                    self.e.local_get(a);
                    self.e.op(Op::I64DivU);
                    self.e.local_get(b);
                    self.e.op(Op::I64Ne);
                    self.e.end();
                }
            }
        }

        if call
            .results
            .first()
            .is_some_and(|&r| self.wty(r) == WasmTy::I64)
        {
            self.e.op(Op::I64ExtendI32U);
        }

        self.result(call, 0);
    }

    /// `MulWide(a, b) -> (high, low)`: the 128-bit product.
    pub(super) fn mul_wide(&mut self, call: &IntrinsicInst) {
        let a = self.in_local(call.args[0]);
        let b = self.in_local(call.args[1]);

        self.mul_high(a, b);
        self.result(call, 0);
        // low = a * b
        self.e.local_get(a);
        self.e.local_get(b);
        self.e.op(Op::I64Mul);
        self.result(call, 1);
    }

    /// Pushes the high 64 bits of the unsigned product of the `i64` locals `a` and `b`, from
    /// 32-bit halves.
    pub(super) fn mul_high(&mut self, a: u32, b: u32) {
        let [al, ah, bl, bh, ll, lh, hl, mid] = [0; 8].map(|_| self.temp(WasmTy::I64));
        let lo32 = |l: &mut Self, src: u32, dst: u32| {
            l.e.local_get(src);
            l.e.i64_const(0xffff_ffff);
            l.e.op(Op::I64And);
            l.e.local_set(dst);
        };
        let hi32 = |l: &mut Self, src: u32, dst: u32| {
            l.e.local_get(src);
            l.e.i64_const(32);
            l.e.op(Op::I64ShrU);
            l.e.local_set(dst);
        };
        let mul = |l: &mut Self, x: u32, y: u32, dst: u32| {
            l.e.local_get(x);
            l.e.local_get(y);
            l.e.op(Op::I64Mul);
            l.e.local_set(dst);
        };

        lo32(self, a, al);
        hi32(self, a, ah);
        lo32(self, b, bl);
        hi32(self, b, bh);
        mul(self, al, bl, ll);
        mul(self, ah, bl, hl);
        mul(self, al, bh, lh);
        // mid = (ll >> 32) + (hl & mask) + (lh & mask): the carries into the high word.
        self.e.local_get(ll);
        self.e.i64_const(32);
        self.e.op(Op::I64ShrU);
        self.e.local_get(hl);
        self.e.i64_const(0xffff_ffff);
        self.e.op(Op::I64And);
        self.e.op(Op::I64Add);
        self.e.local_get(lh);
        self.e.i64_const(0xffff_ffff);
        self.e.op(Op::I64And);
        self.e.op(Op::I64Add);
        self.e.local_set(mid);
        // high = ah * bh + (hl >> 32) + (lh >> 32) + (mid >> 32)
        self.e.local_get(ah);
        self.e.local_get(bh);
        self.e.op(Op::I64Mul);
        self.e.local_get(hl);
        self.e.i64_const(32);
        self.e.op(Op::I64ShrU);
        self.e.op(Op::I64Add);
        self.e.local_get(lh);
        self.e.i64_const(32);
        self.e.op(Op::I64ShrU);
        self.e.op(Op::I64Add);
        self.e.local_get(mid);
        self.e.i64_const(32);
        self.e.op(Op::I64ShrU);
        self.e.op(Op::I64Add);
    }

    /// Counts `i` from 0 to `n` (a constant) around the code `body` writes; the counter is
    /// a pointer-typed local. Two levels of constructs surround the body.
    pub(super) fn counted_loop(&mut self, n: u64, body: &mut dyn FnMut(&mut Self, u32)) {
        let ptr = self.ptr;
        let ops = int_ops(ptr);
        let i = self.temp(ptr);

        self.ptr_const(0);
        self.e.local_set(i);
        self.e.block(None);
        self.e.loop_();
        self.e.local_get(i);
        self.ptr_const(n as i64);
        self.e.op(ops.ge_u);
        self.e.br_if(1);
        body(self, i);
        self.e.local_get(i);
        self.ptr_const(1);
        self.e.op(ops.add);
        self.e.local_set(i);
        self.e.br(0);
        self.e.end();
        self.e.end();
    }

    /// `Memcmp(a, b, n) -> I16`: -1, 0 or 1 by the first differing byte.
    pub(super) fn memcmp(&mut self, call: &IntrinsicInst) {
        let ptr = self.ptr;
        let ops = int_ops(ptr);
        let a = self.temp(ptr);
        let b = self.temp(ptr);
        let n = self.temp(ptr);
        let i = self.temp(ptr);
        let r = self.temp(WasmTy::I32);
        let (x, y) = (self.temp(WasmTy::I32), self.temp(WasmTy::I32));

        self.push(call.args[0]);
        self.e.local_set(a);
        self.push(call.args[1]);
        self.e.local_set(b);
        self.push_as_ptr(call.args[2]);
        self.e.local_set(n);
        self.e.i32_const(0);
        self.e.local_set(r);
        self.ptr_const(0);
        self.e.local_set(i);
        self.e.block(None);
        self.e.loop_();
        self.e.local_get(i);
        self.e.local_get(n);
        self.e.op(ops.ge_u);
        self.e.br_if(1);

        for (p, t) in [(a, x), (b, y)] {
            self.e.local_get(p);
            self.e.local_get(i);
            self.e.op(ops.add);
            self.e.mem(Mem::I32Load8U, 0);
            self.e.local_set(t);
        }

        self.e.local_get(x);
        self.e.local_get(y);
        self.e.op(Op::I32Ne);
        self.e.if_(None);
        // -1 when x < y, else 1.
        self.e.i32_const(-1);
        self.e.i32_const(1);
        self.e.local_get(x);
        self.e.local_get(y);
        self.e.op(Op::I32LtU);
        self.e.select(WasmTy::I32);
        self.e.local_set(r);
        self.e.br(2);
        self.e.end();
        self.e.local_get(i);
        self.ptr_const(1);
        self.e.op(ops.add);
        self.e.local_set(i);
        self.e.br(0);
        self.e.end();
        self.e.end();
        self.e.local_get(r);
        self.result(call, 0);
    }

    /// `ByteLookup(width)(dst, table, indices)`.
    pub(super) fn byte_lookup(&mut self, call: &IntrinsicInst, width: u8) {
        let dst = self.in_local(call.args[0]);
        let table = self.in_local(call.args[1]);
        let idx = self.in_local(call.args[2]);

        if self.simd {
            return self.swizzle_lookup(dst, table, idx, width);
        }

        // `dst` may overlap either operand: the table is read into two locals first, and each
        // block of indices into two more before the block of results is written.
        let [lo, hi, ilo, ihi] = std::array::from_fn(|_| self.temp(WasmTy::I64));
        let k = self.temp(WasmTy::I32);
        let load_halves = |l: &mut Self, from: u32, at: u64, halves: [u32; 2]| {
            for (half, local) in (0..).zip(halves) {
                l.e.local_get(from);
                l.e.mem(Mem::I64Load, at + 8 * half);
                l.e.local_set(local);
            }
        };

        load_halves(self, table, 0, [lo, hi]);

        for block in (0..u64::from(width)).step_by(16) {
            load_halves(self, idx, block, [ilo, ihi]);

            for j in 0..16u64 {
                // k = indices[j]; dst[j] = k < 16 ? table[k] : 0.
                self.e.local_get(if j < 8 {
                    ilo
                } else {
                    ihi
                });
                self.e.i64_const(8 * (j as i64 % 8));
                self.e.op(Op::I64ShrU);
                self.e.op(Op::I32WrapI64);
                self.e.i32_const(0xff);
                self.e.op(Op::I32And);
                self.e.local_set(k);

                self.e.local_get(dst);
                self.e.local_get(lo);
                self.e.local_get(hi);
                self.e.local_get(k);
                self.e.i32_const(8);
                self.e.op(Op::I32LtU);
                self.e.select(WasmTy::I64);
                self.e.local_get(k);
                self.e.i32_const(7);
                self.e.op(Op::I32And);
                self.e.i32_const(3);
                self.e.op(Op::I32Shl);
                self.e.op(Op::I64ExtendI32U);
                self.e.op(Op::I64ShrU);
                self.e.op(Op::I32WrapI64);
                self.e.i32_const(0xff);
                self.e.op(Op::I32And);
                self.e.i32_const(0);
                self.e.local_get(k);
                self.e.i32_const(16);
                self.e.op(Op::I32LtU);
                self.e.select(WasmTy::I32);
                self.e.mem(Mem::I32Store8, block + j);
            }
        }
    }

    /// `SignMask(width)(src) -> I64`.
    pub(super) fn sign_mask(&mut self, call: &IntrinsicInst, width: u8) {
        let ptr = self.ptr;
        let ops = int_ops(ptr);
        let src = self.in_local(call.args[0]);

        if self.simd {
            self.bitmask(src, width);

            return self.result(call, 0);
        }

        let m = self.temp(WasmTy::I64);

        self.e.i64_const(0);
        self.e.local_set(m);
        self.counted_loop(u64::from(width), &mut |l, i| {
            l.e.local_get(m);
            l.e.local_get(src);
            l.e.local_get(i);
            l.e.op(ops.add);
            l.e.mem(Mem::I64Load8U, 0);
            l.e.i64_const(7);
            l.e.op(Op::I64ShrU);
            l.e.local_get(i);

            if ptr == WasmTy::I32 {
                l.e.op(Op::I64ExtendI32U);
            }

            l.e.op(Op::I64Shl);
            l.e.op(Op::I64Or);
            l.e.local_set(m);
        });
        self.e.local_get(m);
        self.result(call, 0);
    }
}

/// The integer type of the same width as `ty`, when `ty` is a float.
fn bits_ty(ty: Ty) -> Ty {
    match ty {
        Ty::F32 => Ty::I32,
        Ty::F64 => Ty::I64,
        _ => ty,
    }
}
