//! `Intrinsic::StringCompare`: the SSE4.2 string compares of `#asm`, as `ir::string_compare`
//! defines them, in baseline x86-64 code. Nothing says the machine has SSE4.2 (an `#asm SSE4_2`
//! block records no feature), so, like LLVM's portable lowering, this compares element by element.
//! The control byte is a constant: the code is made for its element size, signedness,
//! aggregation and polarity.
//!
//! Registers, after every caller-saved register is freed: r8 `a`, r9 `b`, r10 `a`'s length, r11
//! `b`'s length, rax the result bits, rcx `i`, rdx `j`, rsi an element of `b`, rdi one of `a`.
use jaic::ir::Val;
use jaic_asm::x64::{Alu, Cond, Emit, Gpr, Mem, Scale, Size};

use super::lower::X64Lower;
use crate::func::cx::FuncCx;
use crate::reg::PReg;

const A: Gpr = Gpr::R8;
const B: Gpr = Gpr::R9;
const LA: Gpr = Gpr::R10;
const LB: Gpr = Gpr::R11;
const RES: Gpr = Gpr::RAX;
const I: Gpr = Gpr::RCX;
const J: Gpr = Gpr::RDX;
const X: Gpr = Gpr::RSI;
const Y: Gpr = Gpr::RDI;

/// The element format of a control byte.
#[derive(Clone, Copy)]
struct Elems {
    words: bool,
    signed: bool,
}

impl Elems {
    fn count(self) -> i32 {
        if self.words {
            8
        } else {
            16
        }
    }
}

impl<E: Emit> X64Lower<'_, E> {
    /// `(a, b, len_a, len_b) -> (result: I32, b_ends: I8, a_ends: I8)`.
    pub(super) fn string_compare(
        &mut self,
        cx: &mut FuncCx<'_>,
        ctl: u8,
        explicit: bool,
        args: &[Val],
        results: &[Val],
    ) {
        let el = Elems {
            words: ctl & 1 != 0,
            signed: ctl & 2 != 0,
        };
        let n = el.count();
        let clobbers = self
            .env()
            .plan(&super::intrinsics::c_sig(&[], &[]))
            .clobbers;

        // Everything caller-saved is free; rsi and rdi are kept for Windows, where they are not.
        cx.clobber(self, clobbers);
        self.e.push(Gpr::RSI);
        self.e.push(Gpr::RDI);

        for (k, r) in [(0, A), (1, B), (2, LA), (3, LB)] {
            if k < 2 || explicit {
                cx.copy_to(self, args[k], PReg::int(11));
                self.e.mov_rr(Size::B8, r, Gpr::R11);
            }
        }

        for (len, p) in [(LA, A), (LB, B)] {
            if explicit {
                self.explicit_length(len, n);
            } else {
                self.implicit_length(len, p, el);
            }
        }

        self.compare(ctl, el);

        // The flags: each string ends before its last element.
        self.e.alu_ri(Alu::Cmp, Size::B8, LB, n);
        self.e.setcc(Cond::B, Gpr::RCX);
        self.e.movzx_rr(Size::B1, Gpr::RCX, Gpr::RCX);
        self.e.alu_ri(Alu::Cmp, Size::B8, LA, n);
        self.e.setcc(Cond::B, Gpr::RDX);
        self.e.movzx_rr(Size::B1, Gpr::RDX, Gpr::RDX);
        self.e.pop(Gpr::RDI);
        self.e.pop(Gpr::RSI);
        cx.def_in(self, results[0], PReg::int(0));
        cx.def_in(self, results[1], PReg::int(1));
        cx.def_in(self, results[2], PReg::int(2));
    }

    /// `len`, a 32-bit length, as its absolute value at most `n`.
    fn explicit_length(&mut self, len: Gpr, n: i32) {
        let (positive, fits) = (self.e.label(), self.e.label());

        self.e.movsx_rr(Size::B4, Size::B8, len, len);
        self.e.test_rr(Size::B8, len, len);
        self.e.jcc(Cond::Ns, positive);
        self.e.neg_r(Size::B8, len);
        self.e.bind(positive);
        self.e.alu_ri(Alu::Cmp, Size::B8, len, n);
        self.e.jcc(Cond::Be, fits);
        self.e.mov_ri(Size::B8, len, i64::from(n));
        self.e.bind(fits);
    }

    /// `len` = the index of the first zero element at `p`, or the element count.
    fn implicit_length(&mut self, len: Gpr, p: Gpr, el: Elems) {
        let (again, done) = (self.e.label(), self.e.label());

        self.e.alu_rr(Alu::Xor, Size::B4, len, len);
        self.e.bind(again);
        self.e.alu_ri(Alu::Cmp, Size::B8, len, el.count());
        self.e.jcc(Cond::Ae, done);
        self.element(Y, p, len, el);
        self.e.test_rr(Size::B8, Y, Y);
        self.e.jcc(Cond::E, done);
        self.e.alu_ri(Alu::Add, Size::B8, len, 1);
        self.e.jmp(again);
        self.e.bind(done);
    }

    /// `dst` = element `index` of the operand at `p`, extended to 64 bits by its signedness.
    fn element(&mut self, dst: Gpr, p: Gpr, index: Gpr, el: Elems) {
        let (size, scale) = if el.words {
            (Size::B2, Scale::S2)
        } else {
            (Size::B1, Scale::S1)
        };
        let m = Mem {
            base: jaic_asm::x64::Base::Reg(p),
            index: Some((index, scale)),
            disp: 0,
        };

        if el.signed {
            self.e.movsx_rm(size, Size::B8, dst, &m);
        } else {
            self.e.movzx_rm(size, dst, &m);
        }
    }

    /// The result bits in rax, one element `i` of `b` at a time.
    fn compare(&mut self, ctl: u8, el: Elems) {
        let n = el.count();
        let (next_i, done_i) = (self.e.label(), self.e.label());

        self.e.alu_rr(Alu::Xor, Size::B4, RES, RES);
        self.e.alu_rr(Alu::Xor, Size::B4, I, I);
        self.e.bind(next_i);
        self.e.alu_ri(Alu::Cmp, Size::B8, I, n);
        self.e.jcc(Cond::Ae, done_i);

        // Each mode leaves its bit for element i in the low bit of rsi (0 or 1).
        let (yes, no, set) = (self.e.label(), self.e.label(), self.e.label());

        match (ctl >> 2) & 3 {
            0 => self.equal_any(el, yes, no),
            1 => self.ranges(el, yes, no),
            2 => self.equal_each(el, yes, no),
            _ => self.equal_ordered(el, yes, no),
        }

        self.e.bind(no);
        self.e.alu_rr(Alu::Xor, Size::B4, X, X);
        self.e.jmp(set);
        self.e.bind(yes);
        self.e.mov_ri(Size::B4, X, 1);
        self.e.bind(set);

        // Polarity: negative inverts; masked negative inverts the valid elements of `b` only.
        match (ctl >> 4) & 3 {
            1 => self.e.alu_ri(Alu::Xor, Size::B4, X, 1),
            3 => {
                self.e.alu_rr(Alu::Cmp, Size::B8, I, LB);
                self.e.setcc(Cond::B, Gpr::RDX);
                self.e.movzx_rr(Size::B1, Gpr::RDX, Gpr::RDX);
                self.e.alu_rr(Alu::Xor, Size::B4, X, Gpr::RDX);
            }
            _ => {}
        }

        self.e.shift_cl(jaic_asm::x64::Shift::Shl, Size::B4, X);
        self.e.alu_rr(Alu::Or, Size::B4, RES, X);
        self.e.alu_ri(Alu::Add, Size::B8, I, 1);
        self.e.jmp(next_i);
        self.e.bind(done_i);
    }

    /// Some valid `a[j]` equals the valid `b[i]`.
    fn equal_any(&mut self, el: Elems, yes: jaic_asm::Label, no: jaic_asm::Label) {
        let next_j = self.e.label();

        self.e.alu_rr(Alu::Cmp, Size::B8, I, LB);
        self.e.jcc(Cond::Ae, no);
        self.element(X, B, I, el);
        self.e.alu_rr(Alu::Xor, Size::B4, J, J);
        self.e.bind(next_j);
        self.e.alu_rr(Alu::Cmp, Size::B8, J, LA);
        self.e.jcc(Cond::Ae, no);
        self.element(Y, A, J, el);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, Y);
        self.e.jcc(Cond::E, yes);
        self.e.alu_ri(Alu::Add, Size::B8, J, 1);
        self.e.jmp(next_j);
    }

    /// The valid `b[i]` lies in one of the valid `(a[2p], a[2p + 1])` ranges.
    fn ranges(&mut self, el: Elems, yes: jaic_asm::Label, no: jaic_asm::Label) {
        let (next_p, skip) = (self.e.label(), self.e.label());

        self.e.alu_rr(Alu::Cmp, Size::B8, I, LB);
        self.e.jcc(Cond::Ae, no);
        self.element(X, B, I, el);
        self.e.alu_rr(Alu::Xor, Size::B4, J, J);
        self.e.bind(next_p);
        // j is the low element of a pair; both must be valid: j + 1 < la.
        self.e.alu_ri(Alu::Add, Size::B8, J, 1);
        self.e.alu_rr(Alu::Cmp, Size::B8, J, LA);
        self.e.jcc(Cond::Ae, no);
        self.element(Y, A, J, el);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, Y);
        self.e.jcc(Cond::G, skip);
        self.e.alu_ri(Alu::Sub, Size::B8, J, 1);
        self.element(Y, A, J, el);
        self.e.alu_ri(Alu::Add, Size::B8, J, 1);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, Y);
        self.e.jcc(Cond::Ge, yes);
        self.e.bind(skip);
        self.e.alu_ri(Alu::Add, Size::B8, J, 1);
        self.e.jmp(next_p);
    }

    /// Pairwise: both valid and equal, or both missing.
    fn equal_each(&mut self, el: Elems, yes: jaic_asm::Label, no: jaic_asm::Label) {
        let a_missing = self.e.label();

        self.e.alu_rr(Alu::Cmp, Size::B8, I, LA);
        self.e.jcc(Cond::Ae, a_missing);
        self.e.alu_rr(Alu::Cmp, Size::B8, I, LB);
        self.e.jcc(Cond::Ae, no);
        self.element(X, B, I, el);
        self.element(Y, A, I, el);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, Y);
        self.e.jcc(Cond::E, yes);
        self.e.jmp(no);
        self.e.bind(a_missing);
        self.e.alu_rr(Alu::Cmp, Size::B8, I, LB);
        self.e.jcc(Cond::Ae, yes);
        self.e.jmp(no);
    }

    /// `a` occurs in `b` from element i: every valid `a[j]` (j < n - i) equals a valid
    /// `b[i + j]`.
    fn equal_ordered(&mut self, el: Elems, yes: jaic_asm::Label, no: jaic_asm::Label) {
        let next_j = self.e.label();
        let n = el.count();

        self.e.alu_rr(Alu::Xor, Size::B4, J, J);
        self.e.bind(next_j);
        // Done when j reaches la or n - i.
        self.e.alu_rr(Alu::Cmp, Size::B8, J, LA);
        self.e.jcc(Cond::Ae, yes);
        self.e.mov_rr(Size::B8, X, I);
        self.e.alu_rr(Alu::Add, Size::B8, X, J);
        self.e.alu_ri(Alu::Cmp, Size::B8, X, n);
        self.e.jcc(Cond::Ae, yes);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, LB);
        self.e.jcc(Cond::Ae, no);
        self.element(Y, A, J, el);
        self.element(X, B, X, el);
        self.e.alu_rr(Alu::Cmp, Size::B8, X, Y);
        self.e.jcc(Cond::Ne, no);
        self.e.alu_ri(Alu::Add, Size::B8, J, 1);
        self.e.jmp(next_j);
    }
}
