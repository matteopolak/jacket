//! x86-64 intrinsics (`ir::Intrinsic`) and the `#intrinsic "llvm.*"` procedures, on baseline
//! x86-64 (SSE2): bit counts by `bsf`/`bsr` and shifts, rounding and trigonometry as C library
//! calls, atomics as `lock` instructions.
use jaic::ir::{
    AtomicOp, CallInst, CheckReason, Conv, Intrinsic, IntrinsicInst, LlvmIntrinsic, ORDER_SEQ_CST,
    Sig, Ty, Val,
};
use jaic_asm::Prec;
use jaic_asm::x64::{Alu, Cond, Emit, FArith, Gpr, Mem, Packed, Scale, Shift, Size, UnaryOp, Xmm};

use super::lower::{Opnd, X64Lower, bits_of, gpr, prec, size_of, xmm};
use crate::abi::{ArgLoc, ArgPlan};
use crate::func::calls::{CallTarget, call_helper};
use crate::func::cx::FuncCx;
use crate::func::lower::TargetLower;
use crate::reg::{PReg, RegClass, RegSet};
use crate::symbols::Helper;
use crate::symbols::SymAccess;

pub(super) fn c_sig(params: &[Ty], returns: &[Ty]) -> Sig {
    Sig {
        params: params.to_vec(),
        returns: returns.to_vec(),
        conv: Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

const RAX: PReg = PReg::int(0);
const RCX: PReg = PReg::int(1);
const RDX: PReg = PReg::int(2);

impl<E: Emit> X64Lower<'_, E> {
    /// Calls the C library routine `helper` with `args`; its results are `results`.
    fn helper(
        &mut self,
        cx: &mut FuncCx<'_>,
        helper: Helper,
        sig: &Sig,
        args: &[Val],
        results: &[Val],
    ) {
        let env = self.env();
        let sym = env.symbols.helper(helper);

        call_helper(self, cx, env, sym, sig, args, results);
    }

    /// `memcpy(dst, src, size)`, or `memset(dst, 0, size)` without `src`: what a copy or fill
    /// too large to write out becomes.
    pub(super) fn bulk_call(&mut self, cx: &mut FuncCx<'_>, dst: Val, src: Option<Val>, size: u64) {
        let env = self.env();
        let (helper, second) = match src {
            Some(_) => (Helper::Memcpy, Ty::Ptr),
            None => (Helper::Memset, Ty::I32),
        };
        let plan = cx.plan(env, &c_sig(&[Ty::Ptr, second, Ty::I64], &[]));
        let reg = |i: usize| match &plan.args[i] {
            ArgPlan::Scalar {
                loc: ArgLoc::Reg(r),
                ..
            } => *r,
            _ => unreachable!("the first three scalar arguments are in registers"),
        };

        // All three are taken before any operand is read: what lives in one moves out while every
        // value this instruction reads is still there, not after another operand has used it.
        for i in 0..3 {
            cx.take_reg(self, reg(i));
        }

        let kind = if src.is_some() {
            jaic::ir::NULL_COPY
        } else {
            jaic::ir::NULL_FILL
        };

        cx.use_reg_in(self, dst, reg(0));
        self.null_check(cx, dst, gpr(reg(0)), kind);

        match src {
            Some(src) => {
                cx.use_reg_in(self, src, reg(1));
                self.null_check(cx, src, gpr(reg(1)), kind);
            }
            None => self.e.alu_rr(Alu::Xor, Size::B4, gpr(reg(1)), gpr(reg(1))),
        }

        self.e.mov_ri(Size::B8, gpr(reg(2)), size as i64);
        cx.clobber(self, plan.clobbers);
        self.call(
            CallTarget::Sym(env.symbols.helper(helper), SymAccess::Direct),
            &plan,
        );
    }

    /// A one-operand float routine of the C library, by the operand's precision.
    fn libm(
        &mut self,
        cx: &mut FuncCx<'_>,
        f64_routine: Helper,
        f32_routine: Helper,
        args: &[Val],
        results: &[Val],
    ) {
        let ty = cx.ty(args[0]);
        let (routine, t) = if ty == Ty::F32 {
            (f32_routine, Ty::F32)
        } else {
            (f64_routine, Ty::F64)
        };
        let params = vec![t; args.len()];

        self.helper(cx, routine, &c_sig(&params, &[t]), args, results);
    }

    /// The value of the constant operand `v` (reasons and fatality flags of checks).
    fn constant(&self, v: Val) -> u64 {
        self.konst(v).unwrap_or(0)
    }

    pub(super) fn lower_intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        let (args, results) = (&inst.args[..], &inst.results[..]);
        let result = results.first().copied();

        match inst.op {
            Intrinsic::Memcpy => {
                self.helper(
                    cx,
                    Helper::Memmove,
                    &c_sig(&[Ty::Ptr, Ty::Ptr, Ty::I64], &[]),
                    args,
                    &[],
                );
            }
            Intrinsic::Memset => {
                self.helper(
                    cx,
                    Helper::Memset,
                    &c_sig(&[Ty::Ptr, Ty::I32, Ty::I64], &[]),
                    args,
                    &[],
                );
            }
            Intrinsic::Memcmp => {
                let r = result.expect("memcmp has a result");

                self.helper(
                    cx,
                    Helper::Memcmp,
                    &c_sig(&[Ty::Ptr, Ty::Ptr, Ty::I64], &[Ty::I32]),
                    args,
                    &[r],
                );

                // -1, 0 or 1 from the sign of the C result, in place in rax.
                self.e.mov_rr(Size::B4, Gpr::R11, Gpr::RAX);
                self.e.alu_rr(Alu::Xor, Size::B4, Gpr::RAX, Gpr::RAX);
                self.e.test_rr(Size::B4, Gpr::R11, Gpr::R11);
                self.e.setcc(Cond::G, Gpr::RAX);
                self.e.shift_ri(Shift::Shr, Size::B4, Gpr::R11, 31);
                self.e.alu_rr(Alu::Sub, Size::B4, Gpr::RAX, Gpr::R11);
                self.ext(cx.ty(r), Gpr::RAX);
            }
            Intrinsic::CompareAndSwap | Intrinsic::AtomicCas(..) => self.cas(cx, args, results),
            Intrinsic::AtomicLoad(_) | Intrinsic::VolatileLoad => {
                let r = result.expect("a load has a result");
                let p = self.int_use(cx, args[0]);
                let d = cx.def_reg(self, r);
                let ty = cx.ty(r);
                let m = Mem::base(p, 0);

                if d.class() == RegClass::Float {
                    self.e.fmov_rm(prec(ty), xmm(d), &m);
                } else {
                    match size_of(ty) {
                        Size::B1 => self.e.movzx_rm(Size::B1, gpr(d), &m),
                        Size::B2 => self.e.movzx_rm(Size::B2, gpr(d), &m),
                        s => self.e.mov_rm(s, gpr(d), &m),
                    }
                }
            }
            Intrinsic::AtomicStore(_) | Intrinsic::VolatileStore => {
                let ty = cx.ty(args[1]);
                let p = self.int_use(cx, args[0]);
                let v = self.int_use(cx, args[1]);
                let m = Mem::base(p, 0);
                let seq_cst = inst.op == Intrinsic::AtomicStore(ORDER_SEQ_CST);

                if seq_cst {
                    self.e.mov_rr(Size::B8, Gpr::R11, v);
                    self.e.xchg_mr(size_of(ty), &m, Gpr::R11);
                } else {
                    self.e.mov_mr(size_of(ty), &m, v);
                }
            }
            Intrinsic::AtomicRmw(op, _) => {
                self.rmw(cx, op, args, result.expect("an atomic has a result"));
            }
            Intrinsic::DebugBreak => self.e.int3(),
            Intrinsic::Trap => match args.first() {
                Some(&reason) => {
                    let label = self.stub(self.constant(reason), Opnd::Imm(0), Opnd::Imm(0));

                    self.e.jmp(label);
                }
                None => self.e.ud2(),
            },
            Intrinsic::BoundsCheck => {
                // Fails unless 0 <= index < count, as signed numbers. An unsigned compare says
                // that whenever the count is not negative.
                let i = self.int_use(cx, args[0]);
                let n = self.int_use(cx, args[1]);
                let label = self.stub(CheckReason::Bounds as u64, Opnd::Reg(i), Opnd::Reg(n));

                self.e.alu_rr(Alu::Cmp, Size::B8, i, n);
                self.e.jcc(Cond::Ae, label);

                if self.konst(args[1]).is_none_or(|n| (n as i64) < 0) {
                    self.e.test_rr(Size::B8, n, n);
                    self.e.jcc(Cond::S, label);
                }
            }
            Intrinsic::CheckFailed => {
                let reason = self.constant(args[0]);
                let fatal = self.constant(args[3]) != 0;

                if fatal {
                    let a = self.int_use(cx, args[1]);
                    let b = self.int_use(cx, args[2]);
                    let label = self.stub(reason, Opnd::Reg(a), Opnd::Reg(b));

                    self.e.jmp(label);
                } else {
                    let clobbers = self.call_clobbers();

                    cx.clobber(self, clobbers);
                    cx.copy_to(self, args[2], PReg::int(11));
                    self.e.mov_rr(Size::B8, Gpr::RAX, Gpr::R11);
                    cx.copy_to(self, args[1], PReg::int(11));

                    let (line, file) = (self.line, self.file);

                    self.report(reason, false, line, file);
                }
            }
            Intrinsic::CompilerWrite => self.compiler_write(cx, args),
            Intrinsic::Sqrt => {
                let r = result.expect("sqrt has a result");
                let p = prec(cx.ty(r));
                let s = self.float_use(cx, args[0], p);
                let d = xmm(cx.def_reg(self, r));

                self.e.farith(FArith::Sqrt, p, d, s);
            }
            Intrinsic::Fabs => {
                let r = result.expect("fabs has a result");
                let d = cx.def_reuse(self, r, args[0]);

                self.fabs(cx.ty(r), xmm(d));
            }
            Intrinsic::Sin => self.libm(cx, Helper::Sin, Helper::SinF, args, results),
            Intrinsic::Cos => self.libm(cx, Helper::Cos, Helper::CosF, args, results),
            Intrinsic::Floor => self.libm(cx, Helper::Floor, Helper::FloorF, args, results),
            Intrinsic::Ceil => self.libm(cx, Helper::Ceil, Helper::CeilF, args, results),
            Intrinsic::Round => self.libm(cx, Helper::Round, Helper::RoundF, args, results),
            Intrinsic::Trunc => self.libm(cx, Helper::Trunc, Helper::TruncF, args, results),
            Intrinsic::Fma => self.libm(cx, Helper::Fma, Helper::FmaF, args, results),
            Intrinsic::ReturnAddress => {
                let d = gpr(cx.def_reg(self, result.expect("a result")));

                self.e.mov_rm(Size::B8, d, &Mem::base(Gpr::RBP, 8));
            }
            Intrinsic::CycleCounter => {
                cx.clobber(self, RegSet::of(&[RAX, RDX]));
                cx.def_in(self, result.expect("a result"), RAX);
                self.e.rdtsc();
                self.combine_edx_eax();
            }
            Intrinsic::Pause => self.e.pause(),
            Intrinsic::BlackBox => {
                let r = result.expect("a result");

                cx.def_reuse(self, r, args[0]);
            }
            Intrinsic::BlackBoxMemory | Intrinsic::FiberFree => {}
            Intrinsic::IsCompileTime => {
                let d = gpr(cx.def_reg(self, result.expect("a result")));

                self.e.alu_rr(Alu::Xor, Size::B4, d, d);
            }
            Intrinsic::DynamicSpecialize(_) => {
                if let Some(r) = result {
                    let d = gpr(cx.def_reg(self, r));

                    self.e.alu_rr(Alu::Xor, Size::B4, d, d);
                }

                self.e.ud2();
            }
            Intrinsic::Popcount => {
                let r = result.expect("a result");
                let ty = cx.ty(args[0]);
                let d = gpr(cx.def_reuse(self, r, args[0]));
                let k = gpr(cx.temp(self, RegClass::Int));

                self.ext(ty, d);
                self.popcount(d, k);
            }
            Intrinsic::Cttz | Intrinsic::Ctlz => {
                let r = result.expect("a result");
                let ty = cx.ty(args[0]);
                let x = self.int_use(cx, args[0]);
                let d = gpr(cx.def_reg(self, r));
                let bits = i64::from(bits_of(ty));

                self.e.mov_rr(Size::B8, Gpr::R11, x);
                self.ext(ty, Gpr::R11);

                if inst.op == Intrinsic::Cttz {
                    self.e.bsf(Size::B8, d, Gpr::R11);
                    self.e.mov_ri(Size::B8, Gpr::R11, bits);
                    self.e.cmovcc(Cond::E, Size::B8, d, Gpr::R11);
                } else {
                    self.e.bsr(Size::B8, d, Gpr::R11);
                    self.e.mov_ri(Size::B8, Gpr::R11, -1);
                    self.e.cmovcc(Cond::E, Size::B8, d, Gpr::R11);
                    self.e.unary_r(UnaryOp::Neg, Size::B8, d);
                    self.e.alu_ri(Alu::Add, Size::B8, d, (bits - 1) as i32);
                }
            }
            Intrinsic::Bswap => {
                let r = result.expect("a result");
                let ty = cx.ty(args[0]);
                let d = gpr(cx.def_reuse(self, r, args[0]));

                self.bswap(ty, d);
            }
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => {
                self.overflow(cx, inst.op, args, result.expect("a result"));
            }
            Intrinsic::MulWide => {
                cx.use_reg_in(self, args[0], RAX);
                cx.copy_to(self, args[1], PReg::int(11));
                cx.clobber(self, RegSet::of(&[RDX]));
                cx.def_in(self, results[0], RDX);
                cx.def_in(self, results[1], RAX);
                self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::R11);
            }
            Intrinsic::ByteLookup(width) => self.byte_lookup(cx, width, args),
            Intrinsic::SignMask(width) => {
                self.sign_mask_of(cx, width, args[0], result.expect("a result"));
            }
            Intrinsic::WideInt(op, signed) => self.wide_int(cx, op, signed, args, results),
            Intrinsic::Wide(..) => {
                unreachable!(
                    "`legalize_func` turns {:?} into a soft-numbers call",
                    inst.op
                )
            }
            Intrinsic::FiberSwitch => {
                let env = self.env();
                let sym = env
                    .symbols
                    .fiber(false)
                    .expect("a fiber switch declares the routines");

                call_helper(
                    self,
                    cx,
                    env,
                    sym,
                    &c_sig(&[Ty::Ptr, Ty::Ptr], &[]),
                    args,
                    &[],
                );
            }
            Intrinsic::FiberInit => self.fiber_init(cx, args),
        }
    }

    /// `(fiber, stack, size, entry, data)`: `prepare(stack + size, entry, data)` lays out the
    /// first frame; the context records its stack pointer and the stack's bounds.
    fn fiber_init(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        let env = self.env();
        let sym = env
            .symbols
            .fiber(true)
            .expect("a fiber start declares the routines");
        let clobbers = self.call_clobbers();
        let at = jaic::fiber::offsets(8);
        let r11 = PReg::int(11);

        let plan = env.plan(&c_sig(&[Ty::I64, Ty::Ptr, Ty::I64], &[Ty::I64]));
        let reg = |i: usize| match &plan.args[i] {
            crate::abi::ArgPlan::Scalar {
                loc: crate::abi::ArgLoc::Reg(r),
                ..
            } => gpr(*r),
            other => unreachable!("`prepare` takes its arguments in registers, not {other:?}"),
        };

        cx.clobber(self, clobbers);
        cx.copy_to(self, args[1], r11);
        self.e.mov_rr(Size::B8, reg(0), Gpr::R11);
        cx.copy_to(self, args[2], r11);
        self.e.alu_rr(Alu::Add, Size::B8, reg(0), Gpr::R11);
        cx.copy_to(self, args[3], r11);
        self.e.mov_rr(Size::B8, reg(1), Gpr::R11);
        cx.copy_to(self, args[4], r11);
        self.e.mov_rr(Size::B8, reg(2), Gpr::R11);
        self.call(CallTarget::Sym(sym, SymAccess::Direct), &plan);
        cx.copy_to(self, args[1], RCX);
        cx.copy_to(self, args[2], RDX);
        self.e.alu_rr(Alu::Add, Size::B8, Gpr::RDX, Gpr::RCX);
        cx.copy_to(self, args[0], r11);

        for (offset, r) in [
            (at.sp, Gpr::RAX),
            (at.stack_low, Gpr::RCX),
            (at.stack_high, Gpr::RDX),
            (at.stack_dealloc, Gpr::RCX),
        ] {
            self.e
                .mov_mr(Size::B8, &Mem::base(Gpr::R11, offset as i32), r);
        }
    }

    /// `(dst, table, indices)`: an index of 16 or more gives 0. One byte at a time (baseline
    /// x86-64 has no `pshufb`), or with `vpshufb` in a function that may use AVX2. `dst` may
    /// overlap either operand, so the table is copied first, and each block of indices before
    /// the block of results is written.
    fn byte_lookup(&mut self, cx: &mut FuncCx<'_>, width: u8, args: &[Val]) {
        if self.avx2 {
            return self.byte_lookup_avx2(cx, width, args);
        }

        let dst = self.int_use(cx, args[0]);
        let table = self.int_use(cx, args[1]);
        let idx = self.int_use(cx, args[2]);
        let t = gpr(cx.temp(self, RegClass::Int));
        let v = xmm(cx.temp(self, RegClass::Float));
        // The table in the first 16 bytes, the indices of one block in the second.
        let area = cx.frame_area(32, 16).disp;
        let at = |disp| Mem::base(Gpr::RBP, disp);

        self.e.movdqu_rm(v, &Mem::base(table, 0));
        self.e.movdqu_mr(&at(area), v);

        for block in (0..i32::from(width)).step_by(16) {
            self.e.movdqu_rm(v, &Mem::base(idx, block));
            self.e.movdqu_mr(&at(area + 16), v);

            for k in 0..16 {
                let skip = self.e.label();

                self.e.alu_rr(Alu::Xor, Size::B4, t, t);
                self.e.movzx_rm(Size::B1, Gpr::R11, &at(area + 16 + k));
                self.e.alu_ri(Alu::Cmp, Size::B4, Gpr::R11, 16);
                self.e.jcc(Cond::Ae, skip);
                self.e.movzx_rm(
                    Size::B1,
                    t,
                    &Mem {
                        base: jaic_asm::x64::Base::Reg(Gpr::RBP),
                        index: Some((Gpr::R11, Scale::S1)),
                        disp: area,
                    },
                );
                self.e.bind(skip);
                self.e.mov_mr(Size::B1, &Mem::base(dst, block + k), t);
            }
        }
    }

    fn byte_lookup_avx2(&mut self, cx: &mut FuncCx<'_>, width: u8, args: &[Val]) {
        let dst = self.int_use(cx, args[0]);
        let table = self.int_use(cx, args[1]);
        let idx = self.int_use(cx, args[2]);
        let order = xmm(cx.temp(self, RegClass::Float));
        let bias = xmm(cx.temp(self, RegClass::Float));
        let out = self.xs;
        // The table is read before `dst`, which may overlap it, is written.
        let copy = Mem::base(Gpr::RBP, cx.frame_area(32, 16).disp);

        self.e.ybroadcast16(out, &Mem::base(table, 0));
        self.e.ymovdqu_mr(&copy, out);

        for at in (0..i32::from(width)).step_by(32) {
            let from = Mem::base(idx, at);

            if width == 16 {
                self.e.movdqu_rm(order, &from);
            } else {
                self.e.ymovdqu_rm(order, &from);
            }

            // `vpshufb` gives 0 for an order byte with its top bit set, and picks by the low four
            // bits otherwise: adding 0x70 with saturation sets the top bit from 16 up and keeps
            // the low bits below that.
            self.e.mov_ri(Size::B4, Gpr::R11, 0x70);
            self.e.vmov_from_gpr(Size::B4, bias, Gpr::R11);
            self.e.ybroadcast(Size::B1, bias, bias);
            self.e.ypacked(Packed::Paddusb, order, bias);
            self.e.ymovdqu_rm(out, &copy);
            self.e.yshufb(out, order);

            let to = Mem::base(dst, at);

            if width == 16 {
                self.e.vzeroupper();
                self.e.movdqu_mr(&to, out);
            } else {
                self.e.ymovdqu_mr(&to, out);
            }
        }

        if width > 16 {
            self.e.vzeroupper();
        }
    }

    /// `(src) -> I64`: bit i is the top bit of byte i.
    fn sign_mask_of(&mut self, cx: &mut FuncCx<'_>, width: u8, src: Val, result: Val) {
        let src = self.int_use(cx, src);
        let d = gpr(cx.def_reg(self, result));

        self.e.alu_rr(Alu::Xor, Size::B4, d, d);

        let piece = if self.avx2 && width >= 32 {
            32
        } else {
            16
        };

        for k in 0..i32::from(width) / piece {
            let from = Mem::base(src, piece * k);

            if piece == 32 {
                self.e.ymovdqu_rm(self.xs, &from);
                self.e.ypmovmskb(Gpr::R11, self.xs);
            } else {
                self.e.movdqu_rm(self.xs, &from);
                self.e.pmovmskb(Gpr::R11, self.xs);
            }

            if k > 0 {
                self.e
                    .shift_ri(Shift::Shl, Size::B8, Gpr::R11, (piece * k) as u8);
            }

            self.e.alu_rr(Alu::Or, Size::B8, d, Gpr::R11);
        }

        if piece == 32 {
            self.e.vzeroupper();
        }
    }

    /// What a call destroys: the caller-saved registers of the convention.
    fn call_clobbers(&self) -> RegSet {
        self.env().plan(&c_sig(&[], &[])).clobbers
    }

    /// `rax = rdx << 32 | eax` after `rdtsc`.
    fn combine_edx_eax(&mut self) {
        self.e.shift_ri(Shift::Shl, Size::B8, Gpr::RDX, 32);
        self.e.alu_rr(Alu::Or, Size::B8, Gpr::RAX, Gpr::RDX);
    }

    fn fabs(&mut self, ty: Ty, d: Xmm) {
        let p = prec(ty);

        self.e.fbits_to_gpr(p, Gpr::R11, d);

        if p == Prec::F32 {
            self.e.alu_ri(Alu::And, Size::B4, Gpr::R11, 0x7fff_ffff);
        } else {
            self.e.shift_ri(Shift::Shl, Size::B8, Gpr::R11, 1);
            self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, 1);
        }

        self.e.fbits_from_gpr(p, d, Gpr::R11);
    }

    /// The number of set bits of the zero-extended `d`, in `d`; `k` is a free register.
    fn popcount(&mut self, d: Gpr, k: Gpr) {
        let steps: [(u8, u64); 2] = [(1, 0x5555_5555_5555_5555), (2, 0x3333_3333_3333_3333)];

        self.e.mov_rr(Size::B8, Gpr::R11, d);
        self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, steps[0].0);
        self.e.mov_ri(Size::B8, k, steps[0].1 as i64);
        self.e.alu_rr(Alu::And, Size::B8, Gpr::R11, k);
        self.e.alu_rr(Alu::Sub, Size::B8, d, Gpr::R11);
        self.e.mov_ri(Size::B8, k, steps[1].1 as i64);
        self.e.mov_rr(Size::B8, Gpr::R11, d);
        self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, steps[1].0);
        self.e.alu_rr(Alu::And, Size::B8, Gpr::R11, k);
        self.e.alu_rr(Alu::And, Size::B8, d, k);
        self.e.alu_rr(Alu::Add, Size::B8, d, Gpr::R11);
        self.e.mov_rr(Size::B8, Gpr::R11, d);
        self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, 4);
        self.e.alu_rr(Alu::Add, Size::B8, d, Gpr::R11);
        self.e.mov_ri(Size::B8, k, 0x0f0f_0f0f_0f0f_0f0f);
        self.e.alu_rr(Alu::And, Size::B8, d, k);
        self.e.mov_ri(Size::B8, k, 0x0101_0101_0101_0101);
        self.e.imul_rr(Size::B8, d, k);
        self.e.shift_ri(Shift::Shr, Size::B8, d, 56);
    }

    fn bswap(&mut self, ty: Ty, d: Gpr) {
        match size_of(ty) {
            Size::B1 => self.ext(ty, d),
            Size::B2 => {
                self.e.shift_ri(Shift::Rol, Size::B2, d, 8);
                self.ext(ty, d);
            }
            s => self.e.bswap(s, d),
        }
    }

    /// The bits of the zero-extended `d` of type `ty` reversed; `k` is a free register.
    fn bit_reverse(&mut self, ty: Ty, d: Gpr, k: Gpr) {
        self.e.bswap(Size::B8, d);

        for (shift, m) in [
            (4u8, 0x0f0f_0f0f_0f0f_0f0fu64),
            (2, 0x3333_3333_3333_3333),
            (1, 0x5555_5555_5555_5555),
        ] {
            self.e.mov_ri(Size::B8, k, m as i64);
            self.e.mov_rr(Size::B8, Gpr::R11, d);
            self.e.shift_ri(Shift::Shr, Size::B8, Gpr::R11, shift);
            self.e.alu_rr(Alu::And, Size::B8, Gpr::R11, k);
            self.e.alu_rr(Alu::And, Size::B8, d, k);
            self.e.shift_ri(Shift::Shl, Size::B8, d, shift);
            self.e.alu_rr(Alu::Or, Size::B8, d, Gpr::R11);
        }

        let bits = bits_of(ty);

        if bits < 64 {
            self.e.shift_ri(Shift::Shr, Size::B8, d, (64 - bits) as u8);
        }
    }

    /// `(ptr, old, new, ..) -> (success, previous)`: `lock cmpxchg` at the width of `old`.
    fn cas(&mut self, cx: &mut FuncCx<'_>, args: &[Val], results: &[Val]) {
        let ty = cx.ty(results[1]);
        let size = size_of(ty);

        self.bits_into(cx, args[1], RAX);

        let p = self.int_use(cx, args[0]);
        let n = self.int_use(cx, args[2]);
        let ok = gpr(cx.def_reg(self, results[0]));
        let float = self.float_of(cx, results[1], RAX);

        self.e.lock_cmpxchg(size, &Mem::base(p, 0), n);
        self.e.setcc(Cond::E, ok);
        self.e.movzx_rr(Size::B1, ok, ok);
        self.ext(ty, Gpr::RAX);

        if let Some(d) = float {
            self.e.fbits_from_gpr(prec(ty), d, Gpr::RAX);
        }
    }

    /// The bits of `v` in the general register `r`, whatever its class.
    fn bits_into(&mut self, cx: &mut FuncCx<'_>, v: Val, r: PReg) {
        if RegClass::of(cx.ty(v)) == RegClass::Int {
            cx.use_reg_in(self, v, r);
        } else {
            cx.take_reg(self, r);

            let from = self.int_use(cx, v);

            self.e.mov_rr(Size::B8, gpr(r), from);
        }
    }

    /// Defines `v`, whose bits the instruction leaves in `r`: in `r` itself, or for a float in
    /// the register returned, which the caller then moves them to.
    fn float_of(&mut self, cx: &mut FuncCx<'_>, v: Val, r: PReg) -> Option<Xmm> {
        if RegClass::of(cx.ty(v)) == RegClass::Int {
            cx.def_in(self, v, r);
            return None;
        }

        Some(xmm(cx.def_reg(self, v)))
    }

    /// `(ptr, value, ..) -> previous`: `*ptr = op(*ptr, value)` atomically.
    fn rmw(&mut self, cx: &mut FuncCx<'_>, op: AtomicOp, args: &[Val], result: Val) {
        let ty = cx.ty(result);
        let size = size_of(ty);

        match op {
            AtomicOp::Xchg | AtomicOp::Add | AtomicOp::Sub => {
                let p = self.int_use(cx, args[0]);
                let v = self.int_use(cx, args[1]);
                let d = cx.def_reg(self, result);
                let r = if d.class() == RegClass::Float {
                    Gpr::R11
                } else {
                    gpr(d)
                };
                let m = Mem::base(p, 0);

                self.e.mov_rr(Size::B8, r, v);

                match op {
                    AtomicOp::Xchg => self.e.xchg_mr(size, &m, r),
                    AtomicOp::Add => self.e.lock_xadd(size, &m, r),
                    _ => {
                        self.e.unary_r(UnaryOp::Neg, Size::B8, r);
                        self.e.lock_xadd(size, &m, r);
                    }
                }

                if d.class() == RegClass::Float {
                    self.e.fbits_from_gpr(prec(ty), xmm(d), r);
                } else {
                    self.ext(ty, r);
                }
            }
            AtomicOp::And | AtomicOp::Or | AtomicOp::Xor => {
                cx.use_reg_in(self, args[0], RDX);
                self.bits_into(cx, args[1], RCX);
                cx.clobber(self, RegSet::of(&[RAX]));

                let float = self.float_of(cx, result, RAX);

                let m = Mem::base(Gpr::RDX, 0);
                let again = self.e.label();
                let alu = match op {
                    AtomicOp::And => Alu::And,
                    AtomicOp::Or => Alu::Or,
                    _ => Alu::Xor,
                };

                match size {
                    Size::B1 => self.e.movzx_rm(Size::B1, Gpr::RAX, &m),
                    Size::B2 => self.e.movzx_rm(Size::B2, Gpr::RAX, &m),
                    s => self.e.mov_rm(s, Gpr::RAX, &m),
                }

                self.e.bind(again);
                self.e.mov_rr(Size::B8, Gpr::R11, Gpr::RAX);
                self.e.alu_rr(alu, Size::B8, Gpr::R11, Gpr::RCX);
                self.e.lock_cmpxchg(size, &m, Gpr::R11);
                self.e.jcc(Cond::Ne, again);
                self.ext(ty, Gpr::RAX);

                if let Some(d) = float {
                    self.e.fbits_from_gpr(prec(ty), d, Gpr::RAX);
                }
            }
        }
    }

    /// `(ptr, count, to_stderr)`: `write(1 or 2, ptr, count)`.
    fn compiler_write(&mut self, cx: &mut FuncCx<'_>, args: &[Val]) {
        let sig = c_sig(&[Ty::I32, Ty::Ptr, Ty::I64], &[]);
        let plan = self.env().plan(&sig);
        let reg = |i: usize| match &plan.args[i] {
            crate::abi::ArgPlan::Scalar {
                loc: crate::abi::ArgLoc::Reg(r),
                ..
            } => *r,
            other => unreachable!("`write` takes its arguments in registers, not {other:?}"),
        };
        let fd = reg(0);

        cx.use_reg_in(self, args[0], reg(1));
        cx.use_reg_in(self, args[1], reg(2));

        let to_err = self.int_use(cx, args[2]);

        self.e.test_rr(Size::B1, to_err, to_err);
        self.e.setcc(Cond::Ne, Gpr::R11);
        self.e.movzx_rr(Size::B1, Gpr::R11, Gpr::R11);
        self.e.alu_ri(Alu::Add, Size::B4, Gpr::R11, 1);
        cx.clobber(self, plan.clobbers);
        self.e.mov_rr(Size::B4, gpr(fd), Gpr::R11);

        let sym = self.env().symbols.helper(Helper::Write);

        self.call(CallTarget::Sym(sym, SymAccess::Direct), &plan);
    }

    /// `(a, b, width_bytes) -> I8`: whether the operation overflows `width_bytes` bytes.
    fn overflow(&mut self, cx: &mut FuncCx<'_>, op: Intrinsic, args: &[Val], result: Val) {
        let size = match args.get(2).and_then(|&w| self.konst(w)) {
            Some(1) => Size::B1,
            Some(2) => Size::B2,
            Some(4) => Size::B4,
            _ => Size::B8,
        };

        if op == Intrinsic::UMulOverflow && size == Size::B8 {
            cx.use_reg_in(self, args[0], RAX);
            cx.use_reg_in(self, args[1], RCX);
            cx.clobber(self, RegSet::of(&[RDX]));
            cx.def_in(self, result, RDX);
            self.e.mov_rr(Size::B8, Gpr::R11, Gpr::RAX);
            self.e.unary_r(UnaryOp::Mul, Size::B8, Gpr::RCX);
            self.e.setcc(Cond::O, Gpr::RDX);
            self.e.movzx_rr(Size::B1, Gpr::RDX, Gpr::RDX);
            self.e.mov_rr(Size::B8, Gpr::RAX, Gpr::R11);

            return;
        }

        let a = self.int_use(cx, args[0]);
        let b = self.int_use(cx, args[1]);
        let d = gpr(cx.def_reg(self, result));
        let k = gpr(cx.temp(self, RegClass::Int));

        let cond = match op {
            Intrinsic::SAddOverflow | Intrinsic::SSubOverflow => {
                let alu = if op == Intrinsic::SAddOverflow {
                    Alu::Add
                } else {
                    Alu::Sub
                };

                self.e.mov_rr(Size::B8, Gpr::R11, a);
                self.e.alu_rr(alu, size, Gpr::R11, b);
                Cond::O
            }
            Intrinsic::UAddOverflow | Intrinsic::USubOverflow => {
                let alu = if op == Intrinsic::UAddOverflow {
                    Alu::Add
                } else {
                    Alu::Sub
                };

                self.e.mov_rr(Size::B8, Gpr::R11, a);
                self.e.alu_rr(alu, size, Gpr::R11, b);
                Cond::B
            }
            Intrinsic::SMulOverflow if size != Size::B1 => {
                self.e.mov_rr(Size::B8, Gpr::R11, a);
                self.e.imul_rr(size, Gpr::R11, b);
                Cond::O
            }
            Intrinsic::SMulOverflow => {
                self.e.movsx_rr(Size::B1, Size::B4, Gpr::R11, a);
                self.e.movsx_rr(Size::B1, Size::B4, k, b);
                self.e.imul_rr(Size::B4, Gpr::R11, k);
                self.e.movsx_rr(Size::B1, Size::B4, k, Gpr::R11);
                self.e.alu_rr(Alu::Cmp, Size::B4, k, Gpr::R11);
                Cond::Ne
            }
            _ => {
                // Unsigned, narrower than 64 bits: the full product has bits above the width.
                let zext = |s: &mut Self, dst: Gpr, src: Gpr| match size {
                    Size::B1 => s.e.movzx_rr(Size::B1, dst, src),
                    Size::B2 => s.e.movzx_rr(Size::B2, dst, src),
                    _ => s.e.mov_rr(Size::B4, dst, src),
                };

                zext(self, Gpr::R11, a);
                zext(self, k, b);
                self.e.imul_rr(Size::B8, Gpr::R11, k);
                self.e
                    .shift_ri(Shift::Shr, Size::B8, Gpr::R11, (size.bytes() * 8) as u8);
                self.e.test_rr(Size::B8, Gpr::R11, Gpr::R11);
                Cond::Ne
            }
        };

        self.e.setcc(cond, d);
        self.e.movzx_rr(Size::B1, d, d);
    }

    pub(super) fn lower_llvm(&mut self, cx: &mut FuncCx<'_>, op: LlvmIntrinsic, call: &CallInst) {
        let (args, results) = (&call.args[..], &call.results[..]);

        match op {
            LlvmIntrinsic::Trap => self.e.ud2(),
            LlvmIntrinsic::DebugTrap => self.e.int3(),
            LlvmIntrinsic::Sqrt => {
                let r = results[0];
                let p = prec(cx.ty(r));
                let s = self.float_use(cx, args[0], p);
                let d = xmm(cx.def_reg(self, r));

                self.e.farith(FArith::Sqrt, p, d, s);
            }
            LlvmIntrinsic::FAbs => {
                let d = cx.def_reuse(self, results[0], args[0]);

                self.fabs(cx.ty(results[0]), xmm(d));
            }
            LlvmIntrinsic::Floor => self.libm(cx, Helper::Floor, Helper::FloorF, args, results),
            LlvmIntrinsic::Ceil => self.libm(cx, Helper::Ceil, Helper::CeilF, args, results),
            LlvmIntrinsic::Trunc => self.libm(cx, Helper::Trunc, Helper::TruncF, args, results),
            LlvmIntrinsic::Nearest => {
                self.libm(cx, Helper::Nearbyint, Helper::NearbyintF, args, results);
            }
            LlvmIntrinsic::CtPop | LlvmIntrinsic::BitReverse | LlvmIntrinsic::ByteSwap => {
                let ty = cx.ty(args[0]);
                let d = gpr(cx.def_reuse(self, results[0], args[0]));
                let k = gpr(cx.temp(self, RegClass::Int));

                self.ext(ty, d);

                match op {
                    LlvmIntrinsic::CtPop => self.popcount(d, k),
                    LlvmIntrinsic::BitReverse => self.bit_reverse(ty, d, k),
                    _ => self.bswap(ty, d),
                }
            }
        }
    }
}
