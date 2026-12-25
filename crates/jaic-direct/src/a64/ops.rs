//! The longer arm64 sequences: conversions, copies and zeroing, and switches.
use jaic::ir::{BlockId, ConvOp, Ty, Val};
use jaic_asm::Label;
use jaic_asm::a64::{AddSub, Cond, Emit, Gpr, Mem, Size, Width};

use super::lower::{A64Lower, F0, S0, S1, S2, bits, call_clobbers, fpr, gpr, masked, prec, size};
use crate::func::cx::{Addr, FuncCx, Moves};
use crate::func::parts::copy_parts;
use crate::reg::PReg;
use crate::symbols::Helper;

impl<E: Emit> A64Lower<'_, E> {
    pub(super) fn conv(
        &mut self,
        cx: &mut FuncCx<'_>,
        dst: Val,
        op: ConvOp,
        from: Ty,
        to: Ty,
        src: Val,
    ) {
        match op {
            ConvOp::Trunc => {
                let r = gpr(cx.use_reg(self, src));
                let d = gpr(cx.def_reg(self, dst));

                self.e.mov_rr(Size::X, d, r);
            }
            ConvOp::ZExt | ConvOp::SExt => {
                let r = gpr(cx.use_reg(self, src));
                let d = gpr(cx.def_reg(self, dst));

                self.extend(from, op == ConvOp::SExt, d, r);
            }
            ConvOp::Bitcast => match (from.is_float(), to.is_float()) {
                (false, false) => {
                    let r = gpr(cx.use_reg(self, src));
                    let d = gpr(cx.def_reg(self, dst));

                    self.e.mov_rr(Size::X, d, r);
                }
                (false, true) => {
                    let r = gpr(cx.use_reg(self, src));
                    let d = fpr(cx.def_reg(self, dst));

                    self.e.fmov_from_gpr(prec(to), d, r);
                }
                (true, false) => {
                    let r = fpr(cx.use_reg(self, src));
                    let d = gpr(cx.def_reg(self, dst));

                    self.e.fmov_to_gpr(prec(from), d, r);
                }
                (true, true) => {
                    let r = fpr(cx.use_reg(self, src));
                    let d = fpr(cx.def_reg(self, dst));

                    self.e.fmov_rr(prec(to), d, r);
                }
            },
            ConvOp::FToS | ConvOp::FToU => {
                let signed = op == ConvOp::FToS;
                let r = fpr(cx.use_reg(self, src));
                let n = bits(to);

                // `fcvtz*` saturates at 32 and 64 bits and turns NaN into 0; narrower types are
                // clamped after a 32-bit conversion.
                if n >= 32 {
                    let d = gpr(cx.def_reg(self, dst));

                    if signed {
                        self.e.fcvtzs(prec(from), size(to), d, r);
                    } else {
                        self.e.fcvtzu(prec(from), size(to), d, r);
                    }

                    return;
                }

                if signed {
                    self.e.fcvtzs(prec(from), Size::W, S0, r);

                    let hi = (1u64 << (n - 1)) - 1;
                    let lo = (-(1i64 << (n - 1))) as u32;

                    self.e.mov_imm(Size::W, S1, hi);
                    self.e
                        .add_sub_rr(AddSub::Sub, true, Size::W, Gpr::ZR, S0, S1);
                    self.e.csel(Size::W, Cond::Gt, S0, S1, S0);
                    self.e.mov_imm(Size::W, S1, u64::from(lo));
                    self.e
                        .add_sub_rr(AddSub::Sub, true, Size::W, Gpr::ZR, S0, S1);
                    self.e.csel(Size::W, Cond::Lt, S0, S1, S0);
                } else {
                    self.e.fcvtzu(prec(from), Size::W, S0, r);
                    self.e.mov_imm(Size::W, S1, (1u64 << n) - 1);
                    self.e
                        .add_sub_rr(AddSub::Sub, true, Size::W, Gpr::ZR, S0, S1);
                    self.e.csel(Size::W, Cond::Hi, S0, S1, S0);
                }

                let d = gpr(cx.def_reg(self, dst));

                self.e.mov_rr(Size::X, d, S0);
            }
            ConvOp::SToF | ConvOp::UToF => {
                let signed = op == ConvOp::SToF;
                let r = gpr(cx.use_reg(self, src));

                self.extend(from, signed, S0, r);

                let d = fpr(cx.def_reg(self, dst));

                if signed {
                    self.e.scvtf(Size::X, prec(to), d, S0);
                } else {
                    self.e.ucvtf(Size::X, prec(to), d, S0);
                }
            }
            ConvOp::FExt | ConvOp::FTrunc => {
                let r = fpr(cx.use_reg(self, src));
                let d = fpr(cx.def_reg(self, dst));

                self.e.fcvt(prec(from), d, r);
            }
        }
    }

    /// Copies or zeroes `size` bytes: unrolled up to 128 bytes, a 16-byte loop up to 512, then
    /// `memcpy`/`memset`.
    pub(super) fn copy_or_zero(&mut self, cx: &mut FuncCx<'_>, dst: Val, src: Option<Val>, n: u64) {
        let kind = if src.is_some() {
            jaic::ir::NULL_COPY
        } else {
            jaic::ir::NULL_FILL
        };

        if n > 512 {
            cx.use_reg_in(self, dst, PReg::int(0));
            self.null_check(cx, dst, Gpr(0), kind);

            if let Some(s) = src {
                cx.use_reg_in(self, s, PReg::int(1));
                self.null_check(cx, s, Gpr(1), kind);
            }

            cx.clobber(self, call_clobbers());

            // Only after the clobber is `x1` free of a value still to be saved.
            if src.is_none() {
                self.e.mov_imm(Size::X, Gpr(1), 0);
            }

            self.e.mov_imm(Size::X, Gpr(2), n);

            let helper = if src.is_some() {
                Helper::Memcpy
            } else {
                Helper::Memset
            };
            let sym = self.helper(helper);

            self.e.bl_sym(sym);

            return;
        }

        let rd = gpr(cx.use_reg(self, dst));
        let rs = src.map(|s| gpr(cx.use_reg(self, s)));

        self.null_check(cx, dst, rd, kind);

        if let (Some(s), Some(r)) = (src, rs) {
            self.null_check(cx, s, r, kind);
        }

        if n <= 128 {
            self.copy_tail(rd, rs, 0, n);
            return;
        }

        let td = gpr(cx.temp(self, crate::reg::RegClass::Int));
        let ts = gpr(cx.temp(self, crate::reg::RegClass::Int));

        self.e.mov_rr(Size::X, td, rd);

        if let Some(rs) = rs {
            self.e.mov_rr(Size::X, ts, rs);
        }

        self.copy_loop(cx, td, rs.map(|_| ts), n);
    }

    /// Copies `n` bytes from `src` to `dst` (a by-value argument's copy) through scratch
    /// registers only: the source address in S0 (where `copy_source` may have put it), the
    /// destination in S1, the bytes through v31; unrolled up to 256 bytes, past that a 16-byte
    /// loop counted in S2. No allocatable register is held, so a call copies any number of
    /// arguments.
    pub(super) fn copy_addr(&mut self, dst: &Addr, src: &Addr, n: u64) {
        self.lea(PReg::int(S0.0), src);
        self.lea(PReg::int(S1.0), dst);

        let mut left = n;

        if n > 256 {
            self.e.mov_imm(Size::X, S2, n / 16);

            let top = self.e.label();
            let post = |base| Mem::Post {
                base,
                disp: 16,
            };

            self.e.bind(top);
            self.e.fload(Width::B16, F0, &post(S0));
            self.e.fstore(Width::B16, F0, &post(S1));
            self.e
                .add_sub_ri(AddSub::Sub, true, Size::X, S2, S2, 1, false);
            self.e.b_cond(Cond::Ne, top);
            left = n % 16;
        }

        let mut done = 0;

        while left >= 16 {
            self.e.fload(Width::B16, F0, &Mem::offset(S0, done as i32));
            self.e.fstore(Width::B16, F0, &Mem::offset(S1, done as i32));
            done += 16;
            left -= 16;
        }

        for (from, width) in copy_parts(done, done + left) {
            let w = part_width(width);

            self.e.fload(w, F0, &Mem::offset(S0, from as i32));
            self.e.fstore(w, F0, &Mem::offset(S1, from as i32));
        }
    }

    /// The 16-byte loop over `n` bytes from the cursors `td` and `ts` (which it moves), then the
    /// tail.
    fn copy_loop(&mut self, cx: &mut FuncCx<'_>, td: Gpr, ts: Option<Gpr>, n: u64) {
        let count = gpr(cx.temp(self, crate::reg::RegClass::Int));

        self.e.mov_imm(Size::X, count, n / 16);

        let top = self.e.label();

        self.e.bind(top);

        let post = |base| Mem::Post {
            base,
            disp: 16,
        };

        if let Some(ts) = ts {
            self.e.ldp(Size::X, S0, S1, &post(ts));
            self.e.stp(Size::X, S0, S1, &post(td));
        } else {
            self.e.stp(Size::X, Gpr::ZR, Gpr::ZR, &post(td));
        }

        self.e
            .add_sub_ri(AddSub::Sub, true, Size::X, count, count, 1, false);
        self.e.b_cond(Cond::Ne, top);
        self.copy_tail(td, ts, 0, n % 16);
    }

    /// Copies (or zeroes, without `src`) `n` bytes at `dst + at` with unrolled moves.
    fn copy_tail(&mut self, dst: Gpr, src: Option<Gpr>, mut at: i32, n: u64) {
        let mut left = n;

        while left >= 16 {
            let m = |base| Mem::offset(base, at);

            match src {
                Some(s) => {
                    self.e.ldp(Size::X, S0, S1, &m(s));
                    self.e.stp(Size::X, S0, S1, &m(dst));
                }
                None => self.e.stp(Size::X, Gpr::ZR, Gpr::ZR, &m(dst)),
            }

            at += 16;
            left -= 16;
        }

        if let Some(src) = src {
            for (_, width) in copy_parts(n - left, n) {
                let w = part_width(width);

                self.e.load(w, S0, &Mem::offset(src, at));
                self.e.store(w, S0, &Mem::offset(dst, at));
                at += width as i32;
            }

            return;
        }

        for w in [Width::B8, Width::B4, Width::B2, Width::B1] {
            if left >= u64::from(w.bytes()) {
                self.e.store(w, Gpr::ZR, &Mem::offset(dst, at));
                at += w.bytes() as i32;
                left -= u64::from(w.bytes());
            }
        }
    }

    pub(super) fn switch(
        &mut self,
        cx: &mut FuncCx<'_>,
        value: Val,
        ty: Ty,
        cases: &[(u64, BlockId)],
        default: BlockId,
    ) {
        let r = gpr(cx.use_reg(self, value));

        self.extend(ty, false, S0, r);

        let mut sorted: Vec<(u64, Label)> = cases
            .iter()
            .map(|&(c, b)| (masked(ty, c), cx.block_label(b)))
            .collect();

        sorted.sort_by_key(|c| c.0);
        sorted.dedup_by_key(|c| c.0);

        let default = cx.block_label(default);

        if let (Some(&(lo, _)), Some(&(hi, _))) = (sorted.first(), sorted.last()) {
            let span = hi - lo;

            // Dense: a table of branches, when it is at most four times the cases.
            if sorted.len() > 4 && span < 4096 && span < 4 * sorted.len() as u64 {
                self.jump_table(&sorted, lo, span, default);
                return;
            }
        }

        self.switch_range(&sorted, default);
    }

    /// `S0 - lo` indexes a table of `b` instructions placed right after the indirect branch;
    /// values outside `lo..=lo + span` go to `default`.
    fn jump_table(&mut self, cases: &[(u64, Label)], lo: u64, span: u64, default: Label) {
        if lo != 0 {
            self.e.mov_imm(Size::X, S1, lo);
            self.e
                .add_sub_rr_lsl(AddSub::Sub, false, Size::X, S0, S0, S1, 0);
        }

        self.cmp_const(Size::X, S0, span);
        self.bcond(Cond::Hi, default);

        let table = self.e.label();

        self.e.adr(S1, table);
        self.e
            .add_sub_rr_lsl(AddSub::Add, false, Size::X, S1, S1, S0, 2);
        self.e.br(S1);
        self.e.bind(table);

        let mut next = cases.iter().peekable();

        for value in lo..=lo + span {
            match next.peek() {
                Some(&&(v, l)) if v == value => {
                    self.e.b(l);
                    next.next();
                }
                _ => self.e.b(default),
            }
        }
    }

    /// A compare chain of up to four cases, else a binary search over the sorted cases.
    fn switch_range(&mut self, cases: &[(u64, Label)], default: Label) {
        if cases.len() <= 4 {
            for &(c, l) in cases {
                self.cmp_const(Size::X, S0, c);
                self.bcond(Cond::Eq, l);
            }

            self.e.b(default);

            return;
        }

        let mid = cases.len() / 2;
        let upper = self.e.label();

        self.cmp_const(Size::X, S0, cases[mid].0);
        self.bcond(Cond::Eq, cases[mid].1);
        self.bcond(Cond::Hi, upper);
        self.switch_range(&cases[..mid], default);
        self.e.bind(upper);
        self.switch_range(&cases[mid + 1..], default);
    }
}

/// The register width of a copy's part of `bytes` bytes (8, 4, 2 or 1).
fn part_width(bytes: u32) -> Width {
    match bytes {
        8 => Width::B8,
        4 => Width::B4,
        2 => Width::B2,
        _ => Width::B1,
    }
}
