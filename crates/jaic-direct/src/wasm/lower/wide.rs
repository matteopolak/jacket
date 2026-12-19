//! The `s128` and `u128` operations `ir::legalize_func` leaves (`Intrinsic::WideInt`), on
//! values in memory, low half first: multiplication and shifts, written inline as LLVM's wasm
//! path does. Division, remainder and float conversions would call compiler-rt routines a WASI
//! module does not have; `wasm::scan` refuses them.
use jaic::ir::{Val, WideIntArith as Arith, WideIntOp};
use jaic_object::WasmTy;

use super::Lower;
use crate::wasm::emit::{Emit, Mem, Op};

/// Whether the wasm lowering writes `op` (or the legalizer splits it into 64-bit halves).
pub fn wide_int_inline(op: WideIntOp) -> bool {
    !matches!(
        op,
        WideIntOp::Arith(Arith::Div | Arith::Rem)
            | WideIntOp::Overflows(Arith::Mul)
            | WideIntOp::FromF64
            | WideIntOp::FromF32
            | WideIntOp::ToF64
            | WideIntOp::ToF32
    )
}

impl<E: Emit> Lower<'_, '_, E> {
    /// Loads the halves of the 128-bit value at `v` into two new `i64` temporaries.
    fn halves(&mut self, v: Val) -> (u32, u32) {
        let p = self.in_local(v);
        let (lo, hi) = (self.temp(WasmTy::I64), self.temp(WasmTy::I64));

        for (t, off) in [(lo, 0), (hi, 8)] {
            self.e.local_get(p);
            self.e.mem(Mem::I64Load, off);
            self.e.local_set(t);
        }

        (lo, hi)
    }

    /// Stores the `i64` locals `lo` and `hi` as the 128-bit value at `dst`.
    fn store_halves(&mut self, dst: Val, lo: u32, hi: u32) {
        let p = self.in_local(dst);

        for (t, off) in [(lo, 0), (hi, 8)] {
            self.e.local_get(p);
            self.e.local_get(t);
            self.e.mem(Mem::I64Store, off);
        }
    }

    pub(super) fn wide_int(&mut self, op: WideIntOp, signed: bool, args: &[Val]) {
        match op {
            WideIntOp::Arith(Arith::Mul) => self.wide_mul(args),
            WideIntOp::Shl | WideIntOp::Shr => self.wide_shift(op == WideIntOp::Shl, signed, args),
            other => unreachable!("WideInt({other:?}) is legalized or refused on wasm"),
        }
    }

    /// `(dst, a, b)`: the low 128 bits of `a * b`.
    fn wide_mul(&mut self, args: &[Val]) {
        let (al, ah) = self.halves(args[1]);
        let (bl, bh) = self.halves(args[2]);
        let (lo, hi) = (self.temp(WasmTy::I64), self.temp(WasmTy::I64));

        // hi = mulhi(al, bl) + al * bh + ah * bl; lo = al * bl
        self.mul_high(al, bl);
        self.e.local_get(al);
        self.e.local_get(bh);
        self.e.op(Op::I64Mul);
        self.e.op(Op::I64Add);
        self.e.local_get(ah);
        self.e.local_get(bl);
        self.e.op(Op::I64Mul);
        self.e.op(Op::I64Add);
        self.e.local_set(hi);
        self.e.local_get(al);
        self.e.local_get(bl);
        self.e.op(Op::I64Mul);
        self.e.local_set(lo);
        self.store_halves(args[0], lo, hi);
    }

    /// `(dst, a, I64 amount)`: a shift by 128 or more gives 0, or the sign for a signed right
    /// shift.
    fn wide_shift(&mut self, left: bool, signed: bool, args: &[Val]) {
        let (al, ah) = self.halves(args[1]);
        let n = self.temp(WasmTy::I64);
        let (lo, hi) = (self.temp(WasmTy::I64), self.temp(WasmTy::I64));
        let fill = self.temp(WasmTy::I64);

        self.push_i64(args[2]);
        self.e.local_set(n);

        // What shifted-out bits become: the sign for a signed right shift, else 0.
        if signed && !left {
            self.e.local_get(ah);
            self.e.i64_const(63);
            self.e.op(Op::I64ShrS);
        } else {
            self.e.i64_const(0);
        }

        self.e.local_set(fill);

        let right = if signed {
            Op::I64ShrS
        } else {
            Op::I64ShrU
        };
        let set = |l: &mut Self, dst: u32, f: &dyn Fn(&mut Self)| {
            f(l);
            l.e.local_set(dst);
        };

        // n >= 128
        self.e.local_get(n);
        self.e.i64_const(128);
        self.e.op(Op::I64GeU);
        self.e.if_(None);
        set(self, lo, &|l| l.e.local_get(fill));
        set(self, hi, &|l| l.e.local_get(fill));
        self.e.else_();
        // n >= 64
        self.e.local_get(n);
        self.e.i64_const(64);
        self.e.op(Op::I64GeU);
        self.e.if_(None);

        if left {
            set(self, lo, &|l| l.e.i64_const(0));
            set(self, hi, &|l| {
                l.e.local_get(al);
                l.e.local_get(n);
                l.e.op(Op::I64Shl);
            });
        } else {
            set(self, lo, &|l| {
                l.e.local_get(ah);
                l.e.local_get(n);
                l.e.op(right);
            });
            set(self, hi, &|l| l.e.local_get(fill));
        }

        self.e.else_();
        // n == 0
        self.e.local_get(n);
        self.e.op(Op::I64Eqz);
        self.e.if_(None);
        set(self, lo, &|l| l.e.local_get(al));
        set(self, hi, &|l| l.e.local_get(ah));
        self.e.else_();

        // 0 < n < 64: wasm shifts take the amount modulo 64, so 64 - n is in range.
        let spill = |l: &mut Self, from: u32, op: Op| {
            l.e.local_get(from);
            l.e.i64_const(64);
            l.e.local_get(n);
            l.e.op(Op::I64Sub);
            l.e.op(op);
        };

        if left {
            set(self, hi, &|l| {
                l.e.local_get(ah);
                l.e.local_get(n);
                l.e.op(Op::I64Shl);
                spill(l, al, Op::I64ShrU);
                l.e.op(Op::I64Or);
            });
            set(self, lo, &|l| {
                l.e.local_get(al);
                l.e.local_get(n);
                l.e.op(Op::I64Shl);
            });
        } else {
            set(self, lo, &|l| {
                l.e.local_get(al);
                l.e.local_get(n);
                l.e.op(Op::I64ShrU);
                spill(l, ah, Op::I64Shl);
                l.e.op(Op::I64Or);
            });
            set(self, hi, &|l| {
                l.e.local_get(ah);
                l.e.local_get(n);
                l.e.op(right);
            });
        }

        self.e.end();
        self.e.end();
        self.e.end();
        self.store_halves(args[0], lo, hi);
    }
}
