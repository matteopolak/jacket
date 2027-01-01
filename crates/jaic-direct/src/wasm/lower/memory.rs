//! Null checks, the reports of failed checks, and copies and fills of memory.
use jaic::ir::{CheckReason, Inst, Val};
use jaic_object::WasmTy;

use super::{INLINE_COPY, Kind, Lower};
use crate::wasm::emit::{Emit, Mem, Op};
use crate::wasm::select::int_ops;

impl<E: Emit> Lower<'_, '_, E> {
    /// Pushes the address of an access through `v`, null-checked when it must be; returns the
    /// offset for the access.
    pub(super) fn checked_addr(&mut self, v: Val, kind: u64) -> u64 {
        if !self.checks.check(v) {
            return self.addr(v);
        }

        self.checked_addr_after_check(v, kind);
        0
    }

    /// Calls `Runtime_Support`'s check handler with `reason`, `a`, `b` (pushed as `i64`) and
    /// `fatal` (1 when `None`), at the current line. Nothing when the program has no handler.
    pub(super) fn report(
        &mut self,
        reason: u64,
        a: &dyn Fn(&mut Self),
        b: &dyn Fn(&mut Self),
        fatal: Option<i64>,
    ) {
        let Some(handler) = self.sh.program.check_failed else {
            return;
        };
        let Some(sig) = self.sh.program.func_sig(handler) else {
            return;
        };
        let params: Vec<WasmTy> = sig.params.iter().map(|&t| self.sh.wty(t)).collect();

        if params.len() != 6 {
            return;
        }

        let fit = |l: &mut Self, want: WasmTy| {
            if want == WasmTy::I32 {
                l.e.op(Op::I32WrapI64);
            }
        };

        self.e.i64_const(reason as i64);
        fit(self, params[0]);
        a(self);
        fit(self, params[1]);
        b(self);
        fit(self, params[2]);
        self.int_const(params[3], fatal.unwrap_or(1));
        self.int_const(params[4], i64::from(self.loc.1));

        match &self.sh.extra.check_files {
            Some((sym, offsets)) => {
                let at = offsets.get(self.loc.0 as usize).copied().unwrap_or(0);

                self.e.mem_addr(*sym, i64::from(at));
            }
            None => self.ptr_const(0),
        }

        self.e.call(self.sh.symbols.func(handler));
    }

    /// `Copy` (with `src`) or `Zero` (without) of `size` bytes at `dst`.
    pub(super) fn copy(&mut self, dst: Val, src: Option<Val>, size: u64) {
        if size == 0 {
            return;
        }

        let kind = if src.is_some() {
            jaic::ir::NULL_COPY
        } else {
            jaic::ir::NULL_FILL
        };
        let checked_dst = self.checks.check(dst);
        let checked_src = src.is_some_and(|s| self.checks.check(s));

        // Bases in locals (or the frame pointer) with constant offsets.
        let (dl, doff) = self.base(dst, checked_dst, kind);
        let sb = src.map(|s| self.base(s, checked_src, kind));

        if size <= INLINE_COPY {
            let mut at = 0u64;

            while at < size {
                let left = size - at;
                let (n, load, store, w) = match left {
                    8.. => (8, Mem::I64Load, Mem::I64Store, WasmTy::I64),
                    4..=7 => (4, Mem::I32Load, Mem::I32Store, WasmTy::I32),
                    2..=3 => (2, Mem::I32Load16U, Mem::I32Store16, WasmTy::I32),
                    _ => (1, Mem::I32Load8U, Mem::I32Store8, WasmTy::I32),
                };

                self.e.local_get(dl);

                match sb {
                    Some((sl, soff)) => {
                        self.e.local_get(sl);
                        self.e.mem(load, soff + at);
                    }
                    None => self.int_const(w, 0),
                }

                self.e.mem(store, doff + at);
                at += n;
            }

            return;
        }

        self.e.local_get(dl);
        self.offset_add(doff);

        if let Some((sl, soff)) = sb {
            self.e.local_get(sl);
            self.offset_add(soff);
            self.ptr_const(size as i64);
            self.e.memory_copy();
        } else {
            self.e.i32_const(0);
            self.ptr_const(size as i64);
            self.e.memory_fill();
        }
    }

    pub(super) fn offset_add(&mut self, off: u64) {
        if off != 0 {
            self.ptr_const(off as i64);
            self.e.op(int_ops(self.ptr).add);
        }
    }

    /// A local holding a base of `v`'s address, and the offset from it; null-checked when
    /// `checked`.
    pub(super) fn base(&mut self, v: Val, checked: bool, kind: u64) -> (u32, u64) {
        if checked {
            self.checked_addr_after_check(v, kind);

            let t = self.temp(self.ptr);

            self.e.local_set(t);

            return (t, 0);
        }

        if let Some(&Inst::SlotAddr {
            slot, ..
        }) = self.def_inst(v)
            && self.s.info[v.0 as usize].kind == Kind::Remat
        {
            return (self.fp, self.s.slot_off[slot.0 as usize]);
        }

        let off = self.addr(v);
        let t = self.temp(self.ptr);

        self.e.local_set(t);
        (t, off)
    }

    /// The check of [`Lower::checked_addr`], for an access whose need of it was asked already.
    pub(super) fn checked_addr_after_check(&mut self, v: Val, kind: u64) {
        let t = self.temp(self.ptr);

        self.push(v);
        self.e.local_tee(t);
        self.ptr_const(4096);
        self.e.op(int_ops(self.ptr).lt_u);
        self.e.if_(None);
        self.report(
            CheckReason::NullPointer as u64,
            &|l| l.e.i64_const(kind as i64),
            &|l| {
                l.e.local_get(t);

                if l.ptr == WasmTy::I32 {
                    l.e.op(Op::I64ExtendI32U);
                }
            },
            Some(1),
        );
        self.e.op(Op::Unreachable);
        self.e.end();
        self.e.local_get(t);
    }
}
