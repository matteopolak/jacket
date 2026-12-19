//! `Intrinsic::StringCompare`: the SSE4.2 string compares of `#asm`, as `ir::string_compare`
//! defines them. The control byte is a constant and there are at most 16 elements, so the
//! compare is written out element by element: the elements in locals, then each result bit as
//! an expression over them.
use jaic::ir::{IntrinsicInst, Val};
use jaic_object::WasmTy;

use super::Lower;
use crate::wasm::emit::{Emit, Mem, Op};

impl<E: Emit> Lower<'_, '_, E> {
    /// `(a, b, len_a, len_b) -> (result: I32, b_ends: I8, a_ends: I8)`.
    pub(super) fn string_compare(&mut self, call: &IntrinsicInst, ctl: u8, explicit: bool) {
        let words = ctl & 1 != 0;
        let signed = ctl & 2 != 0;
        let n: u32 = if words {
            8
        } else {
            16
        };
        let a = self.lanes(call.args[0], n, words, signed);
        let b = self.lanes(call.args[1], n, words, signed);
        let la = self.length(&a, explicit.then(|| call.args[2]), n);
        let lb = self.length(&b, explicit.then(|| call.args[3]), n);
        // `valid(j, len)` pushes whether element j is part of the string of length `len`.
        let valid = |l: &mut Self, j: u32, len: u32| {
            l.e.i32_const(j as i32);
            l.e.local_get(len);
            l.e.op(Op::I32LtU);
        };

        self.e.i32_const(0);

        for i in 0..n {
            match (ctl >> 2) & 3 {
                0 => {
                    // Some valid a[j] equals the valid b[i].
                    self.e.i32_const(0);

                    for j in 0..n {
                        valid(self, j, la);
                        self.e.local_get(a[j as usize]);
                        self.e.local_get(b[i as usize]);
                        self.e.op(Op::I32Eq);
                        self.e.op(Op::I32And);
                        self.e.op(Op::I32Or);
                    }

                    valid(self, i, lb);
                    self.e.op(Op::I32And);
                }
                1 => {
                    // The valid b[i] lies in a valid (a[2p], a[2p + 1]) range.
                    self.e.i32_const(0);

                    for p in 0..n / 2 {
                        let (lo, hi) = (a[2 * p as usize], a[2 * p as usize + 1]);

                        valid(self, 2 * p + 1, la);
                        self.e.local_get(lo);
                        self.e.local_get(b[i as usize]);
                        self.e.op(Op::I32LeS);
                        self.e.op(Op::I32And);
                        self.e.local_get(b[i as usize]);
                        self.e.local_get(hi);
                        self.e.op(Op::I32LeS);
                        self.e.op(Op::I32And);
                        self.e.op(Op::I32Or);
                    }

                    valid(self, i, lb);
                    self.e.op(Op::I32And);
                }
                2 => {
                    // Both valid and equal, or both missing.
                    valid(self, i, la);
                    valid(self, i, lb);
                    self.e.op(Op::I32And);
                    self.e.local_get(a[i as usize]);
                    self.e.local_get(b[i as usize]);
                    self.e.op(Op::I32Eq);
                    self.e.op(Op::I32And);
                    valid(self, i, la);
                    valid(self, i, lb);
                    self.e.op(Op::I32Or);
                    self.e.op(Op::I32Eqz);
                    self.e.op(Op::I32Or);
                }
                _ => {
                    // `a` occurs in `b` from here: every valid a[j] (j < n - i) equals a valid
                    // b[i + j].
                    self.e.i32_const(1);

                    for j in 0..n - i {
                        // !va[j] || (vb[i + j] && a[j] == b[i + j])
                        valid(self, j, la);
                        self.e.op(Op::I32Eqz);
                        valid(self, i + j, lb);
                        self.e.local_get(a[j as usize]);
                        self.e.local_get(b[(i + j) as usize]);
                        self.e.op(Op::I32Eq);
                        self.e.op(Op::I32And);
                        self.e.op(Op::I32Or);
                        self.e.op(Op::I32And);
                    }
                }
            }

            // Polarity: negative inverts; masked negative inverts the valid elements of `b`.
            match (ctl >> 4) & 3 {
                1 => {
                    self.e.i32_const(1);
                    self.e.op(Op::I32Xor);
                }
                3 => {
                    valid(self, i, lb);
                    self.e.op(Op::I32Xor);
                }
                _ => {}
            }

            self.e.i32_const(i as i32);
            self.e.op(Op::I32Shl);
            self.e.op(Op::I32Or);
        }

        self.result(call, 0);

        // Each string ends before its last element.
        for len in [lb, la] {
            self.e.local_get(len);
            self.e.i32_const(n as i32);
            self.e.op(Op::I32LtU);
        }

        self.result(call, 2);
        self.result(call, 1);
    }

    /// The `n` elements of the 16 bytes at `v` in locals, extended by their signedness.
    fn lanes(&mut self, v: Val, n: u32, words: bool, signed: bool) -> Vec<u32> {
        let p = self.in_local(v);
        let load = match (words, signed) {
            (false, false) => Mem::I32Load8U,
            (false, true) => Mem::I32Load8S,
            (true, false) => Mem::I32Load16U,
            (true, true) => Mem::I32Load16S,
        };
        let size = if words {
            2
        } else {
            1
        };

        (0..n)
            .map(|i| {
                let t = self.temp(WasmTy::I32);

                self.e.local_get(p);
                self.e.mem(load, u64::from(i * size));
                self.e.local_set(t);
                t
            })
            .collect()
    }

    /// A local holding a string's length: `len`'s absolute value at most `n`, or without one
    /// the index of the first zero element (else `n`).
    fn length(&mut self, lanes: &[u32], len: Option<Val>, n: u32) -> u32 {
        let t = self.temp(WasmTy::I32);

        if let Some(len) = len {
            // |len|, as unsigned, at most n.
            let s = self.temp(WasmTy::I32);

            self.push_sext(len);
            self.e.local_set(s);
            // select(-s, s, s < 0)
            self.e.i32_const(0);
            self.e.local_get(s);
            self.e.op(Op::I32Sub);
            self.e.local_get(s);
            self.e.local_get(s);
            self.e.i32_const(0);
            self.e.op(Op::I32LtS);
            self.e.select(WasmTy::I32);
            self.e.local_set(s);
            self.e.i32_const(n as i32);
            self.e.local_get(s);
            self.e.local_get(s);
            self.e.i32_const(n as i32);
            self.e.op(Op::I32GtU);
            self.e.select(WasmTy::I32);
        } else {
            // From the last element down: the first zero wins.
            self.e.i32_const(n as i32);

            for i in (0..n).rev() {
                self.e.local_set(t);
                self.e.i32_const(i as i32);
                self.e.local_get(t);
                self.e.local_get(lanes[i as usize]);
                self.e.op(Op::I32Eqz);
                self.e.select(WasmTy::I32);
            }
        }

        self.e.local_set(t);
        t
    }
}
