//! arm64 intrinsics (`ir::Intrinsic`): what is inline, what calls a C routine, and what is refused.
//!
//! Atomics are exclusive-pair loops (`ldxr`/`stxr` and their acquire and release forms), the
//! baseline without LSE. Rounding, `fma`, square root and absolute value are single
//! instructions; `sin` and `cos` call the C library. The x86 machine intrinsics are refused by
//! name, with the target, except those with an arm64 meaning: the SHA query (which answers "not
//! here"), the fences (`dmb`), the prefetches (nothing) and `rdtsc` (`isb`, then the virtual
//! counter).
use jaic::ir::{
    ArmSha, AtomicOp, CheckReason, Func, Intrinsic, IntrinsicInst, ORDER_ACQ_REL, ORDER_ACQUIRE,
    ORDER_RELAXED, ORDER_RELEASE, ORDER_SEQ_CST, Ty, Val,
};
use jaic::target::Target;
use jaic_asm::Prec;
use jaic_asm::a64::{AddSub, Cond, Emit, Gpr, Logic, Mem, Rint, ShaOp, ShiftOp, Size, Width};

use super::checks::Opnd;
use super::lower::{A64Lower, F0, F1, S0, S1, call_clobbers, fpr, gpr, prec, width};
use crate::check::{Refusal, Rule};
use crate::func::cx::FuncCx;
use crate::reg::{PReg, RegClass};
use crate::symbols::Helper;

/// The x86-64 instruction `op` is, by its `#asm` name, when arm64 has no meaning for it: the
/// identification and extended-state queries, the random numbers, `pause` (the portable `Pause`
/// is `yield`), `rdtscp` with its processor number and the Linux x86-64 system calls (arm64 Linux
/// numbers its calls differently). `rdtsc`, the fences and the prefetches have a meaning, below.
fn x86_only(op: Intrinsic) -> Option<&'static str> {
    Some(match op {
        Intrinsic::CpuId => "cpuid",
        Intrinsic::X86Xgetbv => "xgetbv",
        Intrinsic::X86Random {
            seed: true, ..
        } => "rdseed",
        Intrinsic::X86Random {
            seed: false, ..
        } => "rdrand",
        Intrinsic::X86Pause => "pause",
        Intrinsic::X86Timestamp {
            aux: true,
        } => "rdtscp",
        Intrinsic::Syscall => "syscall",
        Intrinsic::X86Inst(..) => "#asm",
        _ => return None,
    })
}

/// Why arm64 cannot lower `inst`, if it cannot.
pub(crate) fn refuses(_func: &Func, inst: &IntrinsicInst, target: Target) -> Option<Refusal> {
    let windows = target.os == jaic::target::TargetOs::Windows;

    if let Some(name) = x86_only(inst.op) {
        return Some(Refusal::new(
            Rule::X86Instruction,
            format!(
                "`{name}`, an x86-64 instruction, on {}",
                jaic::target::target_name(target.os, target.cpu)
            ),
        ));
    }

    match inst.op {
        Intrinsic::WideInt(op, _) => super::wide::refuses(op, windows)
            .map(|why| Refusal::new(Rule::WideInt, format!("Intrinsic({:?}) ({why})", inst.op))),
        _ => None,
    }
}

fn acquires(order: u8) -> bool {
    matches!(order, ORDER_ACQUIRE | ORDER_ACQ_REL | ORDER_SEQ_CST)
}

fn releases(order: u8) -> bool {
    matches!(order, ORDER_RELEASE | ORDER_ACQ_REL | ORDER_SEQ_CST)
}

fn sha_op(op: ArmSha) -> ShaOp {
    match op {
        ArmSha::Sha1c => ShaOp::Sha1c,
        ArmSha::Sha1p => ShaOp::Sha1p,
        ArmSha::Sha1m => ShaOp::Sha1m,
        ArmSha::Sha1h => ShaOp::Sha1h,
        ArmSha::Sha1su0 => ShaOp::Sha1su0,
        ArmSha::Sha1su1 => ShaOp::Sha1su1,
        ArmSha::Sha256h => ShaOp::Sha256h,
        ArmSha::Sha256h2 => ShaOp::Sha256h2,
        ArmSha::Sha256su0 => ShaOp::Sha256su0,
        ArmSha::Sha256su1 => ShaOp::Sha256su1,
        ArmSha::Sha512h => ShaOp::Sha512h,
        ArmSha::Sha512h2 => ShaOp::Sha512h2,
        ArmSha::Sha512su0 => ShaOp::Sha512su0,
        ArmSha::Sha512su1 => ShaOp::Sha512su1,
    }
}

/// Whether `func` may use the instructions of `feature` (`#target_features`).
fn has_feature(func: &Func, feature: &str) -> bool {
    func.target_features.as_deref().is_some_and(|list| {
        list.split(',')
            .map(|f| f.trim().trim_start_matches('+'))
            .any(|f| f == feature || (feature == "sha2" && f == "sha3"))
    })
}

impl<E: Emit> A64Lower<'_, E> {
    /// Calls the C routine `sym` with `args` in `x0..`/`v0..` and binds `result` to `x0`/`v0`.
    fn call_helper(
        &mut self,
        cx: &mut FuncCx<'_>,
        helper: Helper,
        args: &[Val],
        result: Option<Val>,
    ) {
        let sym = self.helper(helper);

        self.call_sym(cx, sym, args, result);
    }

    /// Calls `sym` with `args` in `x0..`/`v0..` and binds `result` to `x0`/`v0`.
    pub(super) fn call_sym(
        &mut self,
        cx: &mut FuncCx<'_>,
        sym: jaic_object::SymId,
        args: &[Val],
        result: Option<Val>,
    ) {
        let (mut ints, mut floats) = (0, 0);

        for &a in args {
            if cx.ty(a).is_float() {
                cx.use_reg_in(self, a, PReg::float(floats));
                floats += 1;
            } else {
                cx.use_reg_in(self, a, PReg::int(ints));
                ints += 1;
            }
        }

        cx.clobber(self, call_clobbers());
        self.e.bl_sym(sym);

        if let Some(r) = result {
            let reg = if cx.ty(r).is_float() {
                PReg::float(0)
            } else {
                PReg::int(0)
            };

            cx.def_in(self, r, reg);
        }
    }

    /// `cbnz status, again` for an exclusive-store loop: the loop is a few instructions, so the
    /// branch always reaches.
    fn retry(&mut self, status: Gpr, again: jaic_asm::Label) {
        self.e.cbnz(Size::W, status, again);
    }

    pub(super) fn lower_intrinsic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        let a = &inst.args;
        let res = &inst.results;
        let func = cx.func();

        match inst.op {
            Intrinsic::Memcpy => self.call_helper(cx, Helper::Memcpy, &a[..3], None),
            Intrinsic::Memset => self.call_helper(cx, Helper::Memset, &a[..3], None),
            Intrinsic::Memcmp => {
                self.call_helper(cx, Helper::Memcmp, &a[..3], None);
                // -1, 0 or 1 from the sign of `memcmp`'s result.
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::W, Gpr::ZR, Gpr(0), 0, false);
                self.e.cset(Size::W, Cond::Gt, S0);
                self.e.cset(Size::W, Cond::Lt, S1);

                if let Some(&r) = res.first() {
                    let d = gpr(cx.def_reg(self, r));

                    self.e.add_sub_rr(AddSub::Sub, false, Size::W, d, S0, S1);
                }
            }
            Intrinsic::CompareAndSwap => self.cas(cx, inst, ORDER_SEQ_CST, ORDER_SEQ_CST),
            Intrinsic::AtomicCas(success, failure) => self.cas(cx, inst, success, failure),
            Intrinsic::AtomicLoad(_)
            | Intrinsic::VolatileLoad
            | Intrinsic::AtomicStore(_)
            | Intrinsic::VolatileStore
            | Intrinsic::AtomicRmw(..) => self.atomic(cx, inst),
            Intrinsic::DebugBreak => self.e.brk(0xf000),
            Intrinsic::Trap => match a.first() {
                // With a reason: reported like a failed check.
                Some(&reason) => {
                    let reason = self.checks.constant(reason).unwrap_or(0);
                    let label = self.stub(reason, Opnd::Imm(0), Opnd::Imm(0));

                    self.e.b(label);
                }
                None => self.e.brk(1),
            },
            Intrinsic::BoundsCheck => {
                // Fails unless 0 <= index < count, as signed numbers.
                let i = gpr(cx.use_reg(self, a[0]));
                let n = gpr(cx.use_reg(self, a[1]));
                let label = self.stub(CheckReason::Bounds as u64, Opnd::Reg(i), Opnd::Reg(n));

                self.e.add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, i, n);
                self.bcond(Cond::Ge, label);
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, i, 0, false);
                self.bcond(Cond::Lt, label);
            }
            Intrinsic::CheckFailed => self.check_failed(cx, a),
            Intrinsic::Sqrt
            | Intrinsic::Fabs
            | Intrinsic::Floor
            | Intrinsic::Ceil
            | Intrinsic::Round
            | Intrinsic::Trunc => {
                let ty = cx.ty(res[0]);
                let p = prec(ty);
                let r = fpr(cx.use_reg(self, a[0]));
                let d = fpr(cx.def_reg(self, res[0]));

                match inst.op {
                    Intrinsic::Sqrt => self.e.fsqrt(p, d, r),
                    Intrinsic::Fabs => self.e.fabs(p, d, r),
                    Intrinsic::Floor => self.e.frint(Rint::M, p, d, r),
                    Intrinsic::Ceil => self.e.frint(Rint::P, p, d, r),
                    // Halfway cases away from zero, as `f64::round`.
                    Intrinsic::Round => self.e.frint(Rint::A, p, d, r),
                    _ => self.e.frint(Rint::Z, p, d, r),
                }
            }
            Intrinsic::Fma => {
                let ty = cx.ty(res[0]);
                let (x, y, z) = (
                    fpr(cx.use_reg(self, a[0])),
                    fpr(cx.use_reg(self, a[1])),
                    fpr(cx.use_reg(self, a[2])),
                );
                let d = fpr(cx.def_reg(self, res[0]));

                self.e.fmadd(prec(ty), d, x, y, z);
            }
            Intrinsic::Sin | Intrinsic::Cos => {
                let f32 = cx.ty(res[0]) == Ty::F32;
                let helper = match (inst.op, f32) {
                    (Intrinsic::Sin, false) => Helper::Sin,
                    (Intrinsic::Sin, true) => Helper::SinF,
                    (_, false) => Helper::Cos,
                    (_, true) => Helper::CosF,
                };

                self.call_helper(cx, helper, &a[..1], Some(res[0]));
            }
            Intrinsic::ReturnAddress => {
                let d = gpr(cx.def_reg(self, res[0]));

                self.e.load(Width::B8, d, &Mem::offset(Gpr::FP, 8));
            }
            Intrinsic::CycleCounter => {
                let d = gpr(cx.def_reg(self, res[0]));

                self.e.mrs_cntvct(d);
            }
            // `rdtsc`: the virtual counter, read after an `isb` so that the instructions before
            // it have finished. It counts at the counter's own frequency, not the core's.
            Intrinsic::X86Timestamp {
                aux: false,
            } => {
                let d = gpr(cx.def_reg(self, res[0]));

                self.e.isb();
                self.e.mrs_cntvct(d);
            }
            Intrinsic::X86Sha(..) | Intrinsic::IsCompileTime => {
                // Not an x86 machine, and never compile time: the caller computes the result.
                if let Some(&r) = res.first() {
                    let d = gpr(cx.def_reg(self, r));

                    self.e.mov_imm(Size::X, d, 0);
                }
            }
            Intrinsic::ArmSha(op) => self.sha(cx, func, inst, op),
            Intrinsic::Pause => self.e.yield_(),
            // The x86 fences order the same accesses as these barriers; a prefetch is a hint.
            Intrinsic::X86Fence(f) => self.e.dmb(match f {
                jaic::ir::X86Fence::Load => jaic_asm::a64::Barrier::IshLd,
                jaic::ir::X86Fence::Store => jaic_asm::a64::Barrier::IshSt,
                jaic::ir::X86Fence::Full => jaic_asm::a64::Barrier::Ish,
            }),
            Intrinsic::X86Prefetch(_) => {}
            Intrinsic::BlackBox => {
                let r = cx.use_reg(self, a[0]);
                let d = cx.def_reg(self, res[0]);
                let ty = cx.ty(res[0]);

                crate::func::cx::Moves::mov(self, ty, d, r);
            }
            Intrinsic::BlackBoxMemory => {}
            Intrinsic::Popcount => {
                let ty = cx.ty(a[0]);
                let r = gpr(cx.use_reg(self, a[0]));

                self.extend(ty, false, S0, r);
                self.e.fmov_from_gpr(Prec::F64, F0, S0);
                self.e.cnt_8b(F0, F0);
                self.e.addv_8b(F0, F0);

                let d = gpr(cx.def_reg(self, res[0]));

                self.e.fmov_to_gpr(Prec::F32, d, F0);
            }
            Intrinsic::Ctlz | Intrinsic::Cttz => {
                let ty = cx.ty(a[0]);
                let r = gpr(cx.use_reg(self, a[0]));
                let n = gpr(cx.use_reg(self, a[1]));

                self.extend(ty, false, S0, r);

                if inst.op == Intrinsic::Ctlz {
                    // The leading zeros of the 64-bit word, less the bits above the width.
                    self.e.clz(Size::X, S0, S0);
                    self.e.add_sub_rr(AddSub::Add, false, Size::X, S0, S0, n);

                    let d = gpr(cx.def_reg(self, res[0]));

                    self.e
                        .add_sub_ri(AddSub::Sub, false, Size::X, d, S0, 64, false);
                } else {
                    // The trailing zeros of the word (64 for zero), at most the width.
                    self.e.rbit(Size::X, S0, S0);
                    self.e.clz(Size::X, S0, S0);
                    self.e
                        .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, n);

                    let d = gpr(cx.def_reg(self, res[0]));

                    self.e.csel(Size::X, Cond::Hi, d, n, S0);
                }
            }
            Intrinsic::Bswap => {
                let r = gpr(cx.use_reg(self, a[0]));
                let n = gpr(cx.use_reg(self, a[1]));

                // Reversed, the value's bytes are at the top and what was above it at the bottom.
                self.e.rev(Size::X, S0, r);
                self.e.mov_imm(Size::X, S1, 64);
                self.e.add_sub_rr(AddSub::Sub, false, Size::X, S1, S1, n);

                let d = gpr(cx.def_reg(self, res[0]));

                self.e.shift_rr(ShiftOp::Lsr, Size::X, d, S0, S1);
            }
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => self.overflow(cx, inst),
            Intrinsic::MulWide => {
                let x = gpr(cx.use_reg(self, a[0]));
                let y = gpr(cx.use_reg(self, a[1]));

                self.e.umulh(S0, x, y);
                self.e.madd(Size::X, S1, x, y, Gpr::ZR);

                let hi = gpr(cx.def_reg(self, res[0]));
                let lo = gpr(cx.def_reg(self, res[1]));

                self.e.mov_rr(Size::X, hi, S0);
                self.e.mov_rr(Size::X, lo, S1);
            }
            Intrinsic::CompilerWrite => self.compiler_write(cx, a),
            Intrinsic::DynamicSpecialize(_) => {
                // Only compile-time code runs it (`Compiler::check_dynamic_specialize`): a
                // program that gets here stops.
                if let Some(&r) = res.first() {
                    let d = gpr(cx.def_reg(self, r));

                    self.e.mov_imm(Size::X, d, 0);
                }

                self.e.brk(1);
            }
            Intrinsic::StringCompare(ctl, explicit) => {
                self.string_compare(cx, ctl, explicit, a, res);
            }
            Intrinsic::ByteLookup(width) => self.byte_lookup(cx, a, width),
            Intrinsic::SignMask(width) => self.sign_mask(cx, a, res[0], width),
            Intrinsic::FiberInit => self.fiber_init(cx, a),
            Intrinsic::FiberSwitch => self.fiber_switch(cx, a),
            Intrinsic::FiberFree => {}
            Intrinsic::WideInt(op, signed) => self.wide_int(cx, op, signed, a, res),
            op => unreachable!("`check::scan` refuses Intrinsic({op:?})"),
        }
    }

    /// `(reason, a, b, fatal)`: a fatal failure reports and stops (a stub); a warning reports
    /// here and goes on. Without a reporter a warning does nothing.
    fn check_failed(&mut self, cx: &mut FuncCx<'_>, a: &[Val]) {
        let reason = self.checks.constant(a[0]).unwrap_or(0);
        let fatal = self.checks.constant(a[3]);

        if fatal != Some(0) {
            let x = gpr(cx.use_reg(self, a[1]));
            let y = gpr(cx.use_reg(self, a[2]));
            let label = self.stub(reason, Opnd::Reg(x), Opnd::Reg(y));

            if fatal.is_some() {
                self.e.b(label);
                return;
            }

            let f = gpr(cx.use_reg(self, a[3]));

            self.e.logic_ri(Logic::Ands, Size::W, Gpr::ZR, f, 0xff);
            self.bcond(Cond::Ne, label);
        }

        if !self.checks.reports() {
            return;
        }

        // After the clobber nothing lives in x9 and x10: `a` and `b` wait there while the
        // scratch registers build the other loads' addresses.
        cx.clobber(self, call_clobbers());
        cx.copy_to(self, a[1], PReg::int(9));
        cx.copy_to(self, a[2], PReg::int(10));
        self.e.mov_rr(Size::X, S0, Gpr(9));
        self.e.mov_rr(Size::X, S1, Gpr(10));

        let (line, file) = self.checks.position();

        self.report(reason, false, line, file);
    }

    /// A foreign `#intrinsic "llvm.*"` procedure the program calls.
    pub(super) fn lower_llvm(
        &mut self,
        cx: &mut FuncCx<'_>,
        op: jaic::ir::LlvmIntrinsic,
        args: &[Val],
        results: &[Val],
    ) {
        use jaic::ir::LlvmIntrinsic as L;

        match op {
            L::Trap => self.e.brk(1),
            L::DebugTrap => self.e.brk(0xf000),
            L::Sqrt | L::Floor | L::Ceil | L::Trunc | L::FAbs | L::Nearest => {
                let ty = cx.ty(results[0]);
                let p = prec(ty);
                let r = fpr(cx.use_reg(self, args[0]));
                let d = fpr(cx.def_reg(self, results[0]));

                match op {
                    L::Sqrt => self.e.fsqrt(p, d, r),
                    L::FAbs => self.e.fabs(p, d, r),
                    L::Floor => self.e.frint(Rint::M, p, d, r),
                    L::Ceil => self.e.frint(Rint::P, p, d, r),
                    L::Trunc => self.e.frint(Rint::Z, p, d, r),
                    // Ties to even in the default rounding mode.
                    _ => self.e.frint(Rint::N, p, d, r),
                }
            }
            L::CtPop | L::BitReverse | L::ByteSwap => {
                let ty = cx.ty(args[0]);
                let r = gpr(cx.use_reg(self, args[0]));
                let bits = super::lower::bits(ty);

                self.extend(ty, false, S0, r);

                match op {
                    L::CtPop => {
                        self.e.fmov_from_gpr(Prec::F64, F0, S0);
                        self.e.cnt_8b(F0, F0);
                        self.e.addv_8b(F0, F0);
                        self.e.fmov_to_gpr(Prec::F32, S0, F0);
                    }
                    // Reversed in 64 bits, the value's bits are at the top.
                    L::BitReverse => {
                        self.e.rbit(Size::X, S0, S0);
                        self.e
                            .shift_ri(ShiftOp::Lsr, Size::X, S0, S0, (64 - bits) as u8);
                    }
                    _ => {
                        self.e.rev(Size::X, S0, S0);
                        self.e
                            .shift_ri(ShiftOp::Lsr, Size::X, S0, S0, (64 - bits) as u8);
                    }
                }

                let d = gpr(cx.def_reg(self, results[0]));

                self.e.mov_rr(Size::X, d, S0);
            }
        }
    }

    /// Atomic and volatile loads, stores and read-modify-writes.
    fn atomic(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        let a = &inst.args;
        let res = &inst.results;

        match inst.op {
            Intrinsic::AtomicLoad(_) | Intrinsic::VolatileLoad => {
                let order = match inst.op {
                    Intrinsic::AtomicLoad(o) => o,
                    _ => ORDER_RELAXED,
                };
                let ty = cx.ty(res[0]);
                let p = gpr(cx.use_reg(self, a[0]));

                if acquires(order) {
                    self.e.ldar(width(ty), S1, p);
                } else {
                    self.e.load(width(ty), S1, &Mem::offset(p, 0));
                }

                self.def_bits(cx, res[0], S1);
            }
            Intrinsic::AtomicStore(_) | Intrinsic::VolatileStore => {
                let order = match inst.op {
                    Intrinsic::AtomicStore(o) => o,
                    _ => ORDER_RELAXED,
                };
                let ty = cx.ty(a[1]);
                let p = gpr(cx.use_reg(self, a[0]));
                let r = self.use_bits(cx, a[1]);

                if releases(order) {
                    self.e.stlr(width(ty), r, p);
                } else {
                    self.e.store(width(ty), r, &Mem::offset(p, 0));
                }
            }
            Intrinsic::AtomicRmw(op, order) => {
                let ty = cx.ty(a[1]);
                let w = width(ty);
                let p = gpr(cx.use_reg(self, a[0]));
                let val = self.use_bits(cx, a[1]);
                let status = gpr(cx.temp(self, RegClass::Int));
                let again = self.e.label();

                self.e.bind(again);

                if acquires(order) {
                    self.e.ldaxr(w, S1, p);
                } else {
                    self.e.ldxr(w, S1, p);
                }

                let new = match op {
                    AtomicOp::Xchg => val,
                    AtomicOp::Add | AtomicOp::Sub => {
                        let add = if op == AtomicOp::Add {
                            AddSub::Add
                        } else {
                            AddSub::Sub
                        };

                        self.e.add_sub_rr(add, false, Size::X, S0, S1, val);
                        S0
                    }
                    AtomicOp::And | AtomicOp::Or | AtomicOp::Xor => {
                        let logic = match op {
                            AtomicOp::And => Logic::And,
                            AtomicOp::Or => Logic::Orr,
                            _ => Logic::Eor,
                        };

                        self.e.logic_rr(logic, Size::X, S0, S1, val);
                        S0
                    }
                };

                if releases(order) {
                    self.e.stlxr(w, status, new, p);
                } else {
                    self.e.stxr(w, status, new, p);
                }

                self.retry(status, again);

                if let Some(&r) = res.first() {
                    self.def_bits(cx, r, S1);
                }
            }
            _ => unreachable!("only atomics come here"),
        }
    }

    /// A compare-exchange: `(ptr, old, new[, width]) -> (success, previous)`.
    fn cas(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst, success: u8, failure: u8) {
        let a = &inst.args;
        let ty = cx.ty(a[1]);
        let w = width(ty);
        let p = gpr(cx.use_reg(self, a[0]));
        let old = self.use_bits(cx, a[1]);
        let new = self.use_bits(cx, a[2]);
        let status = gpr(cx.temp(self, RegClass::Int));
        let again = self.e.label();
        let done = self.e.label();

        self.extend(ty, false, S0, old);
        self.e.bind(again);

        if acquires(success) || acquires(failure) {
            self.e.ldaxr(w, S1, p);
        } else {
            self.e.ldxr(w, S1, p);
        }

        self.e
            .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S1, S0);
        self.e.b_cond(Cond::Ne, done);

        if releases(success) {
            self.e.stlxr(w, status, new, p);
        } else {
            self.e.stxr(w, status, new, p);
        }

        self.retry(status, again);
        // The flags are still those of the equal compare.
        self.e.bind(done);

        let ok = gpr(cx.def_reg(self, inst.results[0]));

        self.e.cset(Size::W, Cond::Eq, ok);

        if let Some(&prev) = inst.results.get(1) {
            self.def_bits(cx, prev, S1);
        }
    }

    /// `v` in an integer register: a float's bits are moved into a temporary one (atomics
    /// work on the bits, as the interpreter's do).
    fn use_bits(&mut self, cx: &mut FuncCx<'_>, v: Val) -> Gpr {
        let ty = cx.ty(v);
        let r = cx.use_reg(self, v);

        if !ty.is_float() {
            return gpr(r);
        }

        let t = gpr(cx.temp(self, RegClass::Int));

        self.e.fmov_to_gpr(prec(ty), t, fpr(r));
        t
    }

    /// `v` defined from the bits in `from`.
    fn def_bits(&mut self, cx: &mut FuncCx<'_>, v: Val, from: Gpr) {
        let ty = cx.ty(v);
        let d = cx.def_reg(self, v);

        if ty.is_float() {
            self.e.fmov_from_gpr(prec(ty), fpr(d), from);
        } else {
            self.e.mov_rr(Size::X, gpr(d), from);
        }
    }

    /// `(a, b, width_bytes) -> I8`: whether the operation overflows. Both operands are shifted to
    /// the top of the register, so the 64-bit flags (or high product) answer for any width.
    fn overflow(&mut self, cx: &mut FuncCx<'_>, inst: &IntrinsicInst) {
        let a = &inst.args;
        let x = gpr(cx.use_reg(self, a[0]));
        let y = gpr(cx.use_reg(self, a[1]));
        let wb = gpr(cx.use_reg(self, a[2]));
        let t = gpr(cx.temp(self, RegClass::Int));

        // S1 = 64 - 8 * width
        self.e.shift_ri(ShiftOp::Lsl, Size::X, S1, wb, 3);
        // The shifted form, so register 31 is the zero register and not `sp`.
        self.e
            .add_sub_rr_lsl(AddSub::Sub, true, Size::X, S1, Gpr::ZR, S1, 0);
        self.e
            .add_sub_ri(AddSub::Add, false, Size::X, S1, S1, 64, false);
        self.e.shift_rr(ShiftOp::Lsl, Size::X, S0, x, S1);
        self.e.shift_rr(ShiftOp::Lsl, Size::X, t, y, S1);

        let cond = match inst.op {
            Intrinsic::SAddOverflow | Intrinsic::UAddOverflow => {
                self.e
                    .add_sub_rr(AddSub::Add, true, Size::X, Gpr::ZR, S0, t);

                if inst.op == Intrinsic::SAddOverflow {
                    Cond::Vs
                } else {
                    Cond::Hs
                }
            }
            Intrinsic::SSubOverflow | Intrinsic::USubOverflow => {
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S0, t);

                if inst.op == Intrinsic::SSubOverflow {
                    Cond::Vs
                } else {
                    Cond::Lo
                }
            }
            Intrinsic::SMulOverflow => {
                // (x << s) * sext(y): overflow when the high half is not the sign of the low.
                self.e.shift_rr(ShiftOp::Asr, Size::X, t, t, S1);
                self.e.smulh(S1, S0, t);
                self.e.madd(Size::X, t, S0, t, Gpr::ZR);
                self.e.shift_ri(ShiftOp::Asr, Size::X, t, t, 63);
                self.e
                    .add_sub_rr(AddSub::Sub, true, Size::X, Gpr::ZR, S1, t);
                Cond::Ne
            }
            _ => {
                // (x << s) * zext(y): overflow when the high half is not zero.
                self.e.shift_rr(ShiftOp::Lsr, Size::X, t, t, S1);
                self.e.umulh(S1, S0, t);
                self.e
                    .add_sub_ri(AddSub::Sub, true, Size::X, Gpr::ZR, S1, 0, false);
                Cond::Ne
            }
        };
        let d = gpr(cx.def_reg(self, inst.results[0]));

        self.e.cset(Size::W, cond, d);
    }

    /// An Arm SHA instruction on operands in memory, when the function's features have it; else
    /// the answer 0, and the caller computes the result.
    fn sha(&mut self, cx: &mut FuncCx<'_>, func: &Func, inst: &IntrinsicInst, op: ArmSha) {
        let res = inst.results.first().copied();

        if !has_feature(func, op.feature()) {
            if let Some(r) = res {
                let d = gpr(cx.def_reg(self, r));

                self.e.mov_imm(Size::X, d, 0);
            }

            return;
        }

        let regs: Vec<Gpr> = inst
            .args
            .iter()
            .map(|&v| gpr(cx.use_reg(self, v)))
            .collect();
        let vm = fpr(cx.temp(self, RegClass::Float));
        let at = |r: Gpr| Mem::offset(r, 0);
        let scalar_n = matches!(op, ArmSha::Sha1c | ArmSha::Sha1p | ArmSha::Sha1m);

        if op == ArmSha::Sha1h {
            self.e.fload(Width::B4, F1, &at(regs[1]));
            self.e.sha(ShaOp::Sha1h, F0, F1, F1);
            self.e.fstore(Width::B4, F0, &at(regs[0]));
        } else {
            let sources = op.sources();

            self.e.fload(Width::B16, F0, &at(regs[1]));

            if sources >= 2 {
                let w = if scalar_n {
                    Width::B4
                } else {
                    Width::B16
                };

                self.e.fload(w, F1, &at(regs[2]));
            }

            if sources >= 3 {
                self.e.fload(Width::B16, vm, &at(regs[3]));
            }

            self.e.sha(sha_op(op), F0, F1, vm);
            self.e.fstore(Width::B16, F0, &at(regs[0]));
        }

        if let Some(r) = res {
            let d = gpr(cx.def_reg(self, r));

            self.e.mov_imm(Size::X, d, 1);
        }
    }
}
