//! `Intrinsic::StringCompare`: the SSE4.2 string compares of `#asm` (`pcmpistri`, `pcmpestri`,
//! `pcmpistrm`, `pcmpestrm`) on arm64, as `ir::string_compare` defines them (the interpreter runs
//! that function, LLVM's portable lowering agrees with it). The control byte is a constant, so
//! the code is the loops of that definition for one element size, signedness, aggregation and
//! polarity:
//!
//! 1. Each string's valid length: the explicit length (absolute, at most the element count), or
//!    the index of its first zero element.
//! 2. Per element `i` of `b`, the aggregation: equal any, ranges, equal each or equal ordered.
//! 3. The polarity, then bit `i` of the result.
//!
//! Results: the bits, `b` ends before its last element, `a` ends before its last element.
use jaic::ir::Val;
use jaic_asm::Label;
use jaic_asm::a64::{AddSub, Cond, Emit, Extend, Gpr, Logic, Mem, ShiftOp, Size, Width};

use super::lower::{A64Lower, S0, S1, gpr};
use crate::func::cx::FuncCx;
use crate::reg::RegClass;

/// The registers of one compare.
struct Regs {
    a: Gpr,
    b: Gpr,
    la: Gpr,
    lb: Gpr,
    i: Gpr,
    j: Gpr,
    r: Gpr,
    acc: Gpr,
}

impl<E: Emit> A64Lower<'_, E> {
    /// `(a, b, len_a, len_b) -> (result, b_ends, a_ends)` with control byte `ctl`.
    pub(super) fn string_compare(
        &mut self,
        cx: &mut FuncCx<'_>,
        ctl: u8,
        explicit: bool,
        args: &[Val],
        results: &[Val],
    ) {
        let words = ctl & 1 != 0;
        let signed = ctl & 2 != 0;
        let mode = (ctl >> 2) & 3;
        let polarity = (ctl >> 4) & 3;
        let n: u64 = if words {
            8
        } else {
            16
        };
        let a = gpr(cx.use_reg(self, args[0]));
        let b = gpr(cx.use_reg(self, args[1]));
        let lens = explicit.then(|| {
            (
                gpr(cx.use_reg(self, args[2])),
                gpr(cx.use_reg(self, args[3])),
            )
        });
        let mut temp = || gpr(cx.temp(self, RegClass::Int));
        let rg = Regs {
            a,
            b,
            la: temp(),
            lb: temp(),
            i: temp(),
            j: temp(),
            r: temp(),
            acc: temp(),
        };
        let lane = Lane {
            words,
            signed,
        };

        // 1. The valid lengths.
        for (len, base, given) in [(rg.la, a, lens.map(|l| l.0)), (rg.lb, b, lens.map(|l| l.1))] {
            if let Some(l) = given {
                // |len| as a 32-bit integer, at most n.
                self.e.shift_ri(ShiftOp::Lsl, Size::X, len, l, 32);
                self.e.shift_ri(ShiftOp::Asr, Size::X, len, len, 32);
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, len, 0, false);
                self.e
                    .add_sub_rr_lsl(AddSub::Sub, false, Size::X, S0, Gpr::ZR, len, 0);
                self.e.csel(Size::X, Cond::Lt, len, S0, len);
                self.e.mov_imm(Size::X, S0, n);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, len, S0);
                self.e.csel(Size::X, Cond::Hi, len, S0, len);
            } else {
                // The index of the first zero element, or n.
                let (top, done) = (self.e.label(), self.e.label());

                self.e.mov_imm(Size::X, len, 0);
                self.e.bind(top);
                self.cmp_const(Size::X, len, n);
                self.e.b_cond(Cond::Eq, done);
                lane.load(self, S0, base, len);
                self.e.cbz(Size::X, S0, done);
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::X, len, len, 1, false);
                self.e.b(top);
                self.e.bind(done);
            }
        }

        // 2. and 3., per element of `b`.
        let each = self.e.label();

        self.e.mov_imm(Size::X, rg.acc, 0);
        self.e.mov_imm(Size::X, rg.i, 0);
        self.e.bind(each);
        self.aggregate(mode, n, lane, &rg);

        match polarity {
            1 => self.e.logic_ri(Logic::Eor, Size::X, rg.r, rg.r, 1),
            3 => {
                // Inverted where `b`'s element is valid.
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, rg.i, rg.lb);
                self.e.cset(Size::X, Cond::Lo, S0);
                self.e.logic_rr(Logic::Eor, Size::X, rg.r, rg.r, S0);
            }
            _ => {}
        }

        self.e.shift_rr(ShiftOp::Lsl, Size::X, rg.r, rg.r, rg.i);
        self.e.logic_rr(Logic::Orr, Size::X, rg.acc, rg.acc, rg.r);
        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, rg.i, rg.i, 1, false);
        self.cmp_const(Size::X, rg.i, n);
        self.e.b_cond(Cond::Ne, each);

        let d = gpr(cx.def_reg(self, results[0]));

        self.e.mov_rr(Size::X, d, rg.acc);

        for (k, len) in [(1, rg.lb), (2, rg.la)] {
            if let Some(&res) = results.get(k) {
                self.cmp_const(Size::X, len, n);

                let d = gpr(cx.def_reg(self, res));

                self.e.cset(Size::W, Cond::Lo, d);
            }
        }
    }

    /// `r` = the aggregation's answer for element `i` of `b`, 0 or 1.
    fn aggregate(&mut self, mode: u8, n: u64, lane: Lane, rg: &Regs) {
        let Regs {
            a,
            b,
            la,
            lb,
            i,
            j,
            r,
            ..
        } = *rg;
        let done = self.e.label();

        match mode {
            // Equal any: `i < lb` and some `j < la` with `a[j] == b[i]`.
            0 => {
                self.e.mov_imm(Size::X, r, 0);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, i, lb);
                self.e.b_cond(Cond::Hs, done);
                lane.load(self, S1, b, i);
                self.e.mov_imm(Size::X, j, 0);
                self.each_j(j, la, done, |s| {
                    lane.load(s, S0, a, j);
                    s.e.add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, S1);
                    s.found(Cond::Eq, r, done);
                });
            }
            // Ranges: `i < lb` and some pair `p` with `2p + 1 < la` and
            // `a[2p] <= b[i] <= a[2p + 1]`.
            1 => {
                self.e.mov_imm(Size::X, r, 0);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, i, lb);
                self.e.b_cond(Cond::Hs, done);
                lane.load(self, S1, b, i);
                self.e.mov_imm(Size::X, j, 0);

                let (top, skip) = (self.e.label(), self.e.label());

                self.e.bind(top);
                // j counts elements of `a`: 0, 2, 4, ...; the pair is valid when j + 1 < la.
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::X, S0, j, 1, false);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, la);
                self.e.b_cond(Cond::Hs, done);
                lane.load(self, S0, a, j);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, S1);
                self.e.b_cond(Cond::Gt, skip);
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::X, S0, j, 1, false);
                lane.load(self, S0, a, S0);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S1, S0);
                self.found(Cond::Le, r, done);
                self.e.bind(skip);
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::X, j, j, 2, false);
                self.cmp_const(Size::X, j, n);
                self.e.b_cond(Cond::Lo, top);
            }
            // Equal each: both valid and equal, or both missing.
            2 => {
                let (some_valid, one_missing) = (self.e.label(), self.e.label());

                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, i, la);
                self.e.cset(Size::X, Cond::Lo, S0);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, i, lb);
                self.e.cset(Size::X, Cond::Lo, S1);
                self.e.logic_rr(Logic::Orr, Size::X, r, S0, S1);
                self.e.cbnz(Size::X, r, some_valid);
                // Both missing.
                self.e.mov_imm(Size::X, r, 1);
                self.e.b(done);
                self.e.bind(some_valid);
                self.e.logic_rr(Logic::And, Size::X, r, S0, S1);
                self.e.cbz(Size::X, r, one_missing);
                lane.load(self, S0, a, i);
                lane.load(self, S1, b, i);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, S1);
                self.e.cset(Size::X, Cond::Eq, r);
                self.e.b(done);
                self.e.bind(one_missing);
                self.e.mov_imm(Size::X, r, 0);
            }
            // Equal ordered: for every `j < n - i`, `j >= la` or (`i + j < lb` and
            // `a[j] == b[i + j]`).
            _ => {
                let (top, fail) = (self.e.label(), self.e.label());

                self.e.mov_imm(Size::X, j, 0);
                self.e.bind(top);
                // Past n - i elements, or past `a`'s valid ones: it matched.
                self.e.add_sub_rr(AddSub::Add, false, Size::X, S1, i, j);
                self.cmp_const(Size::X, S1, n);
                self.e.b_cond(Cond::Hs, done);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, j, la);
                self.e.b_cond(Cond::Hs, done);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S1, lb);
                self.e.b_cond(Cond::Hs, fail);
                lane.load(self, S1, b, S1);
                lane.load(self, S0, a, j);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, S1);
                self.e.b_cond(Cond::Ne, fail);
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::X, j, j, 1, false);
                self.e.b(top);
                self.e.bind(fail);
                self.e.mov_imm(Size::X, r, 0);

                let out = self.e.label();

                self.e.b(out);
                self.e.bind(done);
                self.e.mov_imm(Size::X, r, 1);
                self.e.bind(out);

                return;
            }
        }

        self.e.bind(done);
    }

    /// The loop `for j in 0..limit { body }`; `body` jumps to `done` when it finds.
    fn each_j(&mut self, j: Gpr, limit: Gpr, done: Label, body: impl Fn(&mut Self)) {
        let top = self.e.label();

        self.e.bind(top);
        self.e
            .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, j, limit);
        self.e.b_cond(Cond::Hs, done);
        body(self);
        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, j, j, 1, false);
        self.e.b(top);
    }

    /// When `cond` holds: `r = 1` and on to `done`.
    fn found(&mut self, cond: Cond, r: Gpr, done: Label) {
        let skip = self.e.label();

        self.e.b_cond(cond.negate(), skip);
        self.e.mov_imm(Size::X, r, 1);
        self.e.b(done);
        self.e.bind(skip);
    }
}

/// How an element is read: a byte or a word, sign- or zero-extended to 64 bits.
#[derive(Clone, Copy)]
struct Lane {
    words: bool,
    signed: bool,
}

impl Lane {
    /// `dst` = element `index` of the 16 bytes at `base`.
    fn load<E: Emit>(self, t: &mut A64Lower<'_, E>, dst: Gpr, base: Gpr, index: Gpr) {
        let width = if self.words {
            Width::B2
        } else {
            Width::B1
        };
        let m = Mem::Indexed {
            base,
            index,
            extend: Extend::Lsl,
            scaled: self.words,
        };

        if self.signed {
            t.e.load_signed(width, Size::X, dst, &m);
        } else {
            t.e.load(width, dst, &m);
        }
    }
}
