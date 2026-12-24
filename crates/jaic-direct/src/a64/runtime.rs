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
use jaic_asm::a64::{AddSub, Emit, Gpr, Logic, Mem, Size, Width};

use super::lower::{A64Lower, S0, call_clobbers, gpr};
use crate::func::cx::FuncCx;
use crate::reg::PReg;
use crate::symbols::Helper;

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
