//! The intrinsics that call into the C library or the fiber routines, or loop over bytes:
//! `CompilerWrite` (`write`), `DynamicSpecialize`, `ByteLookup`, `SignMask` and the fibers.
//!
//! Fibers use the routines of `jaic::fiber` (`fiber/aarch64-aapcs64.s`, assembled as
//! `jaic::fiber::code::AARCH64_*`), which `data.rs` writes into the object as LLVM puts the same
//! text into its modules and Cranelift the same bytes: `jaic_fiber_switch(from, to)` saves the
//! callee-saved registers on the running stack and the stack pointer in `from`, and
//! `jaic_fiber_prepare(top, entry, arg)` lays out the first frame of a new fiber. On Windows the
//! switch also saves and loads the stack bounds the thread environment block keeps
//! (`code::AARCH64_WIN_SWITCH`), which `fiber_init` records in the context.
use jaic::ir::Val;
use jaic_asm::a64::{AddSub, Cond, Emit, Extend, Gpr, Logic, Mem, ShiftOp, Size, Width};

use super::lower::{A64Lower, S0, S1, call_clobbers, gpr};
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegClass};
use crate::symbols::Helper;

fn at_index(base: Gpr, index: Gpr) -> Mem {
    Mem::Indexed {
        base,
        index,
        extend: Extend::Lsl,
        scaled: false,
    }
}

impl<E: Emit> A64Lower<'_, E> {
    /// `(ptr, count, to_stderr)`: `write(to_stderr ? 2 : 1, ptr, count)`. On Windows `write` is
    /// the C runtime's POSIX name for `_write` (`oldnames.lib`), as the x86-64 lowering calls it.
    pub(super) fn compiler_write(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        cx.use_reg_in(self, args[0], PReg::int(1));
        cx.use_reg_in(self, args[1], PReg::int(2));

        let to_stderr = args.get(2).map(|&v| gpr(cx.use_reg(self, v)));

        cx.clobber(self, call_clobbers());

        match to_stderr {
            Some(r) => {
                self.e.logic_ri(Logic::And, Size::W, Gpr(0), r, 1);
                self.e
                    .add_sub_ri(AddSub::Add, false, Size::W, Gpr(0), Gpr(0), 1, false);
            }
            None => self.e.mov_imm(Size::X, Gpr(0), 1),
        }

        let sym = self.helper(Helper::Write);

        self.e.bl_sym(sym);
    }

    /// `(dst, table, indices)` over `width` bytes: `dst[i] = idx[i] < 16 ? table[idx[i]] : 0`.
    pub(super) fn byte_lookup(&mut self, cx: &mut FuncCx<'_>, args: &[Val], width: u8) {
        let d = gpr(cx.use_reg(self, args[0]));
        let t = gpr(cx.use_reg(self, args[1]));
        let x = gpr(cx.use_reg(self, args[2]));
        let i = gpr(cx.temp(self, RegClass::Int));
        let top = self.e.label();

        self.e.mov_imm(Size::X, i, 0);
        self.e.bind(top);
        self.e.load(Width::B1, S0, &at_index(x, i));
        // An index of 16 or more reads entry 0 and gives 0: nothing past the table is read.
        self.cmp_const(Size::X, S0, 16);
        self.e.csel(Size::X, Cond::Lo, S0, S0, Gpr::ZR);
        self.e.load(Width::B1, S1, &at_index(t, S0));
        self.e.csel(Size::X, Cond::Lo, S1, S1, Gpr::ZR);
        self.e.store(Width::B1, S1, &at_index(d, i));
        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, i, i, 1, false);
        self.cmp_const(Size::X, i, u64::from(width));
        self.e.b_cond(Cond::Ne, top);
    }

    /// `(src) -> I64` over `width` bytes: bit `i` is the top bit of byte `i`.
    pub(super) fn sign_mask(&mut self, cx: &mut FuncCx<'_>, args: &[Val], result: Val, width: u8) {
        let s = gpr(cx.use_reg(self, args[0]));
        let i = gpr(cx.temp(self, RegClass::Int));
        let acc = gpr(cx.temp(self, RegClass::Int));
        let top = self.e.label();

        self.e.mov_imm(Size::X, i, 0);
        self.e.mov_imm(Size::X, acc, 0);
        self.e.bind(top);
        self.e.load(Width::B1, S0, &at_index(s, i));
        self.e.shift_ri(ShiftOp::Lsr, Size::X, S0, S0, 7);
        self.e.shift_rr(ShiftOp::Lsl, Size::X, S0, S0, i);
        self.e.logic_rr(Logic::Orr, Size::X, acc, acc, S0);
        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, i, i, 1, false);
        self.cmp_const(Size::X, i, u64::from(width));
        self.e.b_cond(Cond::Ne, top);

        let d = gpr(cx.def_reg(self, result));

        self.e.mov_rr(Size::X, d, acc);
    }

    /// `(fiber, stack, size, entry, data)`: `prepare(stack + size, entry, data)` lays out the
    /// first frame; the context records its stack pointer and the stack's bounds.
    pub(super) fn fiber_init(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        let sym = self
            .env()
            .symbols
            .fiber(true)
            .expect("a fiber start declares the routines");
        let at = jaic::fiber::offsets(8);

        // Each argument through S0 into its register: after the clobber nothing lives there.
        cx.clobber(self, call_clobbers());

        for (k, to) in [(1, Gpr(9)), (2, Gpr(10)), (3, Gpr(1)), (4, Gpr(2))] {
            cx.copy_to(self, args[k], PReg::int(S0.0));
            self.e.mov_rr(Size::X, to, S0);
        }

        self.e
            .add_sub_rr(AddSub::Add, false, Size::X, Gpr(0), Gpr(9), Gpr(10));
        self.e.bl_sym(sym);

        // x0 is the new stack pointer; the bounds again, the call destroyed x9 and x10.
        for (k, to) in [(1, Gpr(9)), (2, Gpr(10)), (0, Gpr(11))] {
            cx.copy_to(self, args[k], PReg::int(S0.0));
            self.e.mov_rr(Size::X, to, S0);
        }

        self.e
            .add_sub_rr(AddSub::Add, false, Size::X, Gpr(10), Gpr(9), Gpr(10));

        for (offset, r) in [
            (at.sp, Gpr(0)),
            (at.stack_low, Gpr(9)),
            (at.stack_high, Gpr(10)),
            (at.stack_dealloc, Gpr(9)),
        ] {
            self.e
                .store(Width::B8, r, &Mem::offset(Gpr(11), offset as i32));
        }
    }

    /// `(from, to)`: `jaic_fiber_switch(from, to)`.
    pub(super) fn fiber_switch(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        let sym = self
            .env()
            .symbols
            .fiber(false)
            .expect("a fiber switch declares the routines");

        self.call_sym(cx, sym, &args[..2], None);
    }
}
