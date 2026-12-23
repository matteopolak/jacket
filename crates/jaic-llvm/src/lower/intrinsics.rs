//! Lowering compiler intrinsics, fibers and inline assembly.
use inkwell::AtomicOrdering;
use inkwell::AtomicRMWBinOp;
use inkwell::IntPredicate;
use inkwell::module::Linkage;
use inkwell::types::{BasicTypeEnum, FunctionType};
use inkwell::values::{
    BasicMetadataValueEnum, BasicValue, BasicValueEnum, FunctionValue, IntValue, PointerValue,
};
use jaic::abi::Arch;
use jaic::ir::{self, AtomicOp, Intrinsic, Ty};

use super::error::Error;
use super::inst::basic;
use super::state::FnState;
use super::{Backend, R};

impl<'ctx> Backend<'ctx, '_> {
    /// What the SIMD intrinsics (`ByteLookup`, `SignMask`) lower through: see `simd`.
    fn simd_cx<'a>(&'a self, st: &'a FnState<'ctx>) -> crate::simd::Cx<'a, 'ctx> {
        crate::simd::Cx {
            ctx: self.ctx,
            builder: &self.builder,
            module: self.module,
            target: &st.target,
        }
    }

    /// What the target machine has, with the `#target_features` of `func` applied.
    pub(super) fn function_target(&self, func: &jaic::ir::Func) -> crate::simd::Target {
        match func
            .target_features
            .as_deref()
            .and_then(|extra| crate::simd::function_features(self.arch, "", extra))
        {
            Some(extra) => self.simd.extended(&extra),
            None => self.simd,
        }
    }

    pub(super) fn intrinsic(
        &self,
        st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let ptr_arg = |i: usize| {
            self.coerce(args[i], Ty::Ptr)
                .map(|v| v.into_pointer_value())
        };

        match op {
            Intrinsic::Memcpy
            | Intrinsic::Memset
            | Intrinsic::Memcmp
            | Intrinsic::CompareAndSwap
            | Intrinsic::AtomicLoad(..)
            | Intrinsic::AtomicStore(..)
            | Intrinsic::VolatileLoad
            | Intrinsic::VolatileStore
            | Intrinsic::AtomicRmw(..)
            | Intrinsic::AtomicCas(..) => self.intrinsic_memory(st, op, args, want),
            Intrinsic::DebugBreak
            | Intrinsic::Trap
            | Intrinsic::CheckFailed
            | Intrinsic::BoundsCheck
            | Intrinsic::CompilerWrite
            | Intrinsic::DynamicSpecialize(_) => self.intrinsic_traps(st, op, args, want),
            Intrinsic::Sqrt
            | Intrinsic::Sin
            | Intrinsic::Cos
            | Intrinsic::Floor
            | Intrinsic::Ceil
            | Intrinsic::Round
            | Intrinsic::Trunc
            | Intrinsic::Fabs
            | Intrinsic::Fma
            | Intrinsic::Popcount
            | Intrinsic::Bswap
            | Intrinsic::Ctlz
            | Intrinsic::Cttz
            | Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow
            | Intrinsic::MulWide => self.intrinsic_math(st, op, args, want),
            Intrinsic::ReturnAddress
            | Intrinsic::CpuId
            | Intrinsic::X86Xgetbv
            | Intrinsic::X86Timestamp {
                ..
            }
            | Intrinsic::X86Random {
                ..
            }
            | Intrinsic::X86Fence(..)
            | Intrinsic::X86Pause
            | Intrinsic::X86Prefetch(..)
            | Intrinsic::CycleCounter
            | Intrinsic::Syscall
            | Intrinsic::Pause => self.intrinsic_machine(st, op, args, want),
            Intrinsic::BlackBox => self.black_box(args[0]).map(|v| vec![v]),
            Intrinsic::BlackBoxMemory => {
                self.black_box_memory(ptr_arg(0)?)?;
                Ok(vec![])
            }
            Intrinsic::FiberInit | Intrinsic::FiberSwitch | Intrinsic::FiberFree => {
                self.intrinsic_fibers(st, op, args, want)
            }
            Intrinsic::Wide(op, fmt) => self.wide(op, fmt, args),
            Intrinsic::WideInt(op, signed) => self.wide_int(op, signed, args),
            Intrinsic::ByteLookup(width) => {
                let (dst, table, idx) = (ptr_arg(0)?, ptr_arg(1)?, ptr_arg(2)?);

                crate::simd::byte_lookup(&self.simd_cx(st), width, dst, table, idx)?;
                Ok(vec![])
            }
            Intrinsic::StringCompare(ctl, explicit) => {
                let length = |i: usize| self.coerce(args[i], Ty::I32).map(|v| v.into_int_value());
                let r = crate::simd::string_compare(
                    &self.simd_cx(st),
                    (ctl, explicit),
                    (ptr_arg(0)?, ptr_arg(1)?),
                    (length(2)?, length(3)?),
                )?;

                Ok(r.into_iter().map(Into::into).collect())
            }
            Intrinsic::SignMask(width) => {
                let mask = crate::simd::sign_mask(&self.simd_cx(st), width, ptr_arg(0)?)?;
                Ok(vec![mask.into()])
            }
            Intrinsic::X86Sha(..) | Intrinsic::ArmSha(_) => {
                let ptrs = args
                    .iter()
                    .enumerate()
                    .map(|(i, _)| ptr_arg(i))
                    .collect::<R<Vec<_>>>()?;
                let cx = self.simd_cx(st);
                let done = match op {
                    Intrinsic::X86Sha(sha, named) => {
                        let done = crate::simd::x86_sha(&cx, sha, &ptrs)?;

                        if !done && named && self.arch.is_x86_64() {
                            self.x86_sha_asm(sha, &ptrs)?;
                            true
                        } else {
                            done
                        }
                    }
                    Intrinsic::ArmSha(sha) => crate::simd::arm_sha(&cx, sha, &ptrs)?,
                    _ => unreachable!("matched above"),
                };

                Ok(vec![
                    self.ctx.i8_type().const_int(u64::from(done), false).into(),
                ])
            }
            Intrinsic::X86Inst(op, ty) => self.x86_inst(op, ty, args),
            Intrinsic::IsCompileTime => {
                let ty = want.first().copied().unwrap_or(Ty::I8);
                Ok(vec![self.ll(ty).into_int_type().const_zero().into()])
            }
        }
    }

    pub(super) fn intrinsic_memory(
        &self,
        _st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let ptr_arg = |i: usize| {
            self.coerce(args[i], Ty::Ptr)
                .map(|v| v.into_pointer_value())
        };
        let size_arg = |i: usize| self.as_int(args[i]).and_then(|v| self.i64_of(v));

        match op {
            Intrinsic::Memcpy => {
                b.build_memmove(ptr_arg(0)?, 1, ptr_arg(1)?, 1, size_arg(2)?)?;
                Ok(vec![])
            }
            Intrinsic::Memset => {
                let byte = b.build_int_truncate_or_bit_cast(
                    self.as_int(args[1])?,
                    self.ctx.i8_type(),
                    "",
                )?;

                b.build_memset(ptr_arg(0)?, 1, byte, size_arg(2)?)?;
                Ok(vec![])
            }
            Intrinsic::Memcmp => {
                // C's `memcmp`: the count is a `size_t`, as wide as a pointer. Where calls are
                // checked against the definition (wasm32), any other width fails to link.
                let word = self.word_ty();
                let count = b.build_int_cast_sign_flag(size_arg(2)?, word, false, "")?;
                let ty = self.ctx.i32_type().fn_type(
                    &[self.ptr_ty().into(), self.ptr_ty().into(), word.into()],
                    false,
                );
                let r = basic(self.libc_call(
                    "memcmp",
                    ty,
                    &[ptr_arg(0)?.into(), ptr_arg(1)?.into(), count.into()],
                )?)
                .ok_or("memcmp returned no value")?
                .into_int_value();
                // Normalize to -1/0/1 as I16, like the interpreter.
                let i16t = self.ctx.i16_type();
                let zero = self.ctx.i32_type().const_zero();
                let lt = b.build_int_compare(IntPredicate::SLT, r, zero, "")?;
                let gt = b.build_int_compare(IntPredicate::SGT, r, zero, "")?;
                let pos = b.build_int_z_extend(gt, i16t, "")?;
                let neg = b.build_int_s_extend(lt, i16t, "")?;

                Ok(vec![b.build_or(pos, neg, "")?.into()])
            }
            Intrinsic::CompareAndSwap => {
                // (ptr, old, new, width_bytes) -> (success, previous); width comes from the operand type.
                let p = ptr_arg(0)?;
                // cmpxchg compares bits and takes only integers: a float goes through the
                // integer of its width, and the previous value comes back as that float.
                let float = match args[1] {
                    BasicValueEnum::FloatValue(f) => Some(f.get_type()),
                    _ => None,
                };
                let bits = |v: BasicValueEnum<'ctx>| -> R<IntValue<'ctx>> {
                    match v {
                        BasicValueEnum::FloatValue(f) => {
                            let int = match f.get_type().get_bit_width() {
                                16 => self.ctx.i16_type(),
                                32 => self.ctx.i32_type(),
                                64 => self.ctx.i64_type(),
                                _ => self.ctx.i128_type(),
                            };
                            Ok(b.build_bit_cast(f, int, "")?.into_int_value())
                        }
                        BasicValueEnum::PointerValue(p) => {
                            Ok(b.build_ptr_to_int(p, self.word_ty(), "")?)
                        }
                        other => self.as_int(other),
                    }
                };
                let old = bits(args[1])?;
                let new = bits(args[2])?;
                let new = b.build_int_truncate_or_bit_cast(new, old.get_type(), "")?;
                let res = b.build_cmpxchg(
                    p,
                    old,
                    new,
                    AtomicOrdering::SequentiallyConsistent,
                    AtomicOrdering::SequentiallyConsistent,
                )?;
                let mut prev = b.build_extract_value(res, 0, "")?;

                if let Some(float) = float {
                    prev = b.build_bit_cast(prev, float, "")?;
                }

                let ok = b.build_extract_value(res, 1, "")?.into_int_value();
                let ok = b.build_int_z_extend(ok, self.ctx.i8_type(), "")?;

                Ok(vec![ok.into(), prev])
            }
            Intrinsic::AtomicLoad(order) => {
                // (ptr, width) -> value. LLVM wants the alignment of an atomic access stated.
                let ty = want
                    .first()
                    .copied()
                    .ok_or("an atomic load has no result")?;
                let int = self.atomic_int_ty(ty)?;
                let load = b.build_load(int, ptr_arg(0)?, "")?;
                let inst = load
                    .as_instruction_value()
                    .ok_or("an atomic load is not an instruction")?;

                inst.set_atomic_ordering(atomic_ordering(order))
                    .map_err(|e| Error(format!("atomic ordering: {e:?}")))?;
                inst.set_alignment(int.get_bit_width() / 8)
                    .map_err(|e| Error(format!("atomic alignment: {e:?}")))?;
                Ok(vec![self.coerce(load, ty)?])
            }
            Intrinsic::VolatileLoad => {
                let ty = want
                    .first()
                    .copied()
                    .ok_or("a volatile load has no result")?;
                let int = self.atomic_int_ty(ty)?;
                let load = b.build_load(int, ptr_arg(0)?, "")?;
                let inst = load
                    .as_instruction_value()
                    .ok_or("a volatile load is not an instruction")?;

                inst.set_volatile(true)
                    .map_err(|e| Error(format!("volatile: {e:?}")))?;
                inst.set_alignment(int.get_bit_width() / 8)
                    .map_err(|e| Error(format!("volatile alignment: {e:?}")))?;
                Ok(vec![self.coerce(load, ty)?])
            }
            Intrinsic::VolatileStore => {
                let value = self.atomic_bits(args[1])?;
                let inst = b.build_store(ptr_arg(0)?, value)?;

                inst.set_volatile(true)
                    .map_err(|e| Error(format!("volatile: {e:?}")))?;
                inst.set_alignment(value.get_type().get_bit_width() / 8)
                    .map_err(|e| Error(format!("volatile alignment: {e:?}")))?;
                Ok(vec![])
            }
            Intrinsic::AtomicStore(order) => {
                let value = self.atomic_bits(args[1])?;
                let inst = b.build_store(ptr_arg(0)?, value)?;

                inst.set_atomic_ordering(atomic_ordering(order))
                    .map_err(|e| Error(format!("atomic ordering: {e:?}")))?;
                inst.set_alignment(value.get_type().get_bit_width() / 8)
                    .map_err(|e| Error(format!("atomic alignment: {e:?}")))?;
                Ok(vec![])
            }
            Intrinsic::AtomicRmw(rmw, order) => {
                let ty = want
                    .first()
                    .copied()
                    .ok_or("an atomic update has no result")?;
                let value = self.atomic_bits(args[1])?;
                let rmw = match rmw {
                    AtomicOp::Xchg => AtomicRMWBinOp::Xchg,
                    AtomicOp::Add => AtomicRMWBinOp::Add,
                    AtomicOp::Sub => AtomicRMWBinOp::Sub,
                    AtomicOp::And => AtomicRMWBinOp::And,
                    AtomicOp::Or => AtomicRMWBinOp::Or,
                    AtomicOp::Xor => AtomicRMWBinOp::Xor,
                };
                let old = b.build_atomicrmw(rmw, ptr_arg(0)?, value, atomic_ordering(order))?;

                Ok(vec![self.coerce(old.into(), ty)?])
            }
            Intrinsic::AtomicCas(success, failure) => {
                let ty = want
                    .get(1)
                    .copied()
                    .ok_or("a compare-exchange has no value")?;
                let old = self.atomic_bits(args[1])?;
                let new = self.atomic_bits(args[2])?;
                let new = b.build_int_truncate_or_bit_cast(new, old.get_type(), "")?;
                let res = b.build_cmpxchg(
                    ptr_arg(0)?,
                    old,
                    new,
                    atomic_ordering(success),
                    atomic_ordering(failure),
                )?;
                let prev = b.build_extract_value(res, 0, "")?;
                let ok = b.build_extract_value(res, 1, "")?.into_int_value();
                let ok = b.build_int_z_extend(ok, self.ctx.i8_type(), "")?;

                Ok(vec![ok.into(), self.coerce(prev, ty)?])
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    pub(super) fn intrinsic_traps(
        &self,
        st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        _want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let i64t = self.ctx.i64_type();
        let ptr_arg = |i: usize| {
            self.coerce(args[i], Ty::Ptr)
                .map(|v| v.into_pointer_value())
        };
        let size_arg = |i: usize| self.as_int(args[i]).and_then(|v| self.i64_of(v));

        match op {
            Intrinsic::DebugBreak => {
                self.call_intrinsic("llvm.debugtrap", &[], &[])?;
                Ok(vec![])
            }
            Intrinsic::Trap => {
                if let Some(&reason) = args.first() {
                    let reason = self.constant_operand(reason, "trap reason")?;
                    let zero = i64t.const_zero();
                    let fatal = self.ctx.i8_type().const_int(1, false);

                    self.report_check(st, reason, zero, zero, fatal)?;
                }

                self.call_intrinsic("llvm.trap", &[], &[])?;
                Ok(vec![])
            }
            // Only compile-time code reaches it; elsewhere it stops the program.
            Intrinsic::DynamicSpecialize(_) => {
                self.call_intrinsic("llvm.trap", &[], &[])?;
                Ok(vec![
                    self.ll(Ty::Ptr).into_pointer_type().const_null().into(),
                ])
            }
            Intrinsic::CheckFailed => {
                let reason = self.constant_operand(args[0], "check reason")?;
                let a = self.i64_of(self.as_int(args[1])?)?;
                let bv = self.i64_of(self.as_int(args[2])?)?;
                let fatal = self.constant_operand(args[3], "check fatality")?;
                let fatal_value = self.ctx.i8_type().const_int(fatal, false);

                self.report_check(st, reason, a, bv, fatal_value)?;

                if fatal != 0 {
                    self.call_intrinsic("llvm.trap", &[], &[])?;
                }

                Ok(vec![])
            }
            Intrinsic::BoundsCheck => {
                // Fails unless `0 <= index < count`, as signed numbers. An unsigned compare says
                // that whenever the count is not negative.
                let index = self.i64_of(self.as_int(args[0])?)?;
                let count = self.i64_of(self.as_int(args[1])?)?;
                let reason = jaic::ir::CheckReason::Bounds;
                let known = count.get_sign_extended_constant();
                let negative = |value: IntValue<'ctx>| {
                    b.build_int_compare(IntPredicate::SLT, value, value.get_type().const_zero(), "")
                };

                if known.is_some_and(|n| n >= 0) {
                    let out = b.build_int_compare(IntPredicate::UGE, index, count, "")?;

                    self.trap_if(st, out, reason, index, count)?;
                } else if self.unoptimized {
                    // Two branches take fewer instructions than combining them without the
                    // optimizer.
                    let out = b.build_int_compare(IntPredicate::UGE, index, count, "")?;

                    self.trap_if(st, out, reason, index, count)?;
                    self.trap_if(st, negative(count)?, reason, index, count)?;
                } else {
                    // A negative count clamps to zero, which no index is below: one branch, and
                    // the optimizer can still move the limit out of a loop.
                    let limit =
                        b.build_select(negative(count)?, count.get_type().const_zero(), count, "")?;
                    let out =
                        b.build_int_compare(IntPredicate::UGE, index, limit.into_int_value(), "")?;

                    self.trap_if(st, out, reason, index, count)?;
                }

                Ok(vec![])
            }
            Intrinsic::CompilerWrite if self.arch.is_wasm() => {
                // WebAssembly has no `write`; Runtime_Support's import (`wasm_write_string`)
                // takes the same three arguments, count first.
                let ty = self.ctx.void_type().fn_type(
                    &[i64t.into(), self.ptr_ty().into(), self.ctx.i8_type().into()],
                    false,
                );
                let to_err = b.build_int_truncate_or_bit_cast(
                    self.as_int(args[2])?,
                    self.ctx.i8_type(),
                    "",
                )?;

                self.libc_call(
                    "wasm_write_string",
                    ty,
                    &[size_arg(1)?.into(), ptr_arg(0)?.into(), to_err.into()],
                )?;
                Ok(vec![])
            }
            Intrinsic::CompilerWrite => {
                // (ptr, count, to_stderr): write(2) on fd 1 or 2.
                let to_err = self.as_int(args[2])?;
                let to_err = b.build_int_compare(
                    IntPredicate::NE,
                    to_err,
                    to_err.get_type().const_zero(),
                    "",
                )?;
                let fd = b
                    .build_select(
                        to_err,
                        self.ctx.i32_type().const_int(2, false),
                        self.ctx.i32_type().const_int(1, false),
                        "",
                    )?
                    .into_int_value();
                let ty = i64t.fn_type(
                    &[
                        self.ctx.i32_type().into(),
                        self.ptr_ty().into(),
                        i64t.into(),
                    ],
                    false,
                );
                // The Windows C runtime spells POSIX `write` with an underscore.
                let name = if self.arch.is_windows() {
                    "_write"
                } else {
                    "write"
                };

                self.libc_call(
                    name,
                    ty,
                    &[fd.into(), ptr_arg(0)?.into(), size_arg(1)?.into()],
                )?;
                Ok(vec![])
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    pub(super) fn intrinsic_math(
        &self,
        _st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        _want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let float_unary = |name: &str| -> R<Vec<BasicValueEnum<'ctx>>> {
            let ty = args[0].get_type();
            let v = self
                .call_intrinsic(name, &[ty], &[args[0].into()])?
                .ok_or("math intrinsic produced no value")?;

            Ok(vec![v])
        };

        match op {
            Intrinsic::Sqrt => float_unary("llvm.sqrt"),
            Intrinsic::Sin => float_unary("llvm.sin"),
            Intrinsic::Cos => float_unary("llvm.cos"),
            Intrinsic::Floor => float_unary("llvm.floor"),
            Intrinsic::Ceil => float_unary("llvm.ceil"),
            Intrinsic::Round => float_unary("llvm.round"),
            Intrinsic::Trunc => float_unary("llvm.trunc"),
            Intrinsic::Fabs => float_unary("llvm.fabs"),
            Intrinsic::Fma => {
                let ty = args[0].get_type();
                let v = self
                    .call_intrinsic(
                        "llvm.fma",
                        &[ty],
                        &[args[0].into(), args[1].into(), args[2].into()],
                    )?
                    .ok_or("fma produced no value")?;

                Ok(vec![v])
            }
            Intrinsic::MulWide => {
                // Widen, multiply, and split: LLVM selects `mul` and `umulh` or the
                // x86-64 `mul` that leaves the high half in `rdx`.
                let wide = self.ctx.i128_type();
                let x = self.as_int(args[0])?;
                let y = self.as_int(args[1])?;
                let x = b.build_int_z_extend(x, wide, "")?;
                let y = b.build_int_z_extend(y, wide, "")?;
                let product = b.build_int_mul(x, y, "")?;
                let shift = wide.const_int(64, false);
                let high = b.build_right_shift(product, shift, false, "")?;
                let i64t = self.ctx.i64_type();

                Ok(vec![
                    b.build_int_truncate(high, i64t, "")?.into(),
                    b.build_int_truncate(product, i64t, "")?.into(),
                ])
            }
            Intrinsic::Popcount | Intrinsic::Bswap => {
                let name = if op == Intrinsic::Popcount {
                    "llvm.ctpop"
                } else {
                    "llvm.bswap"
                };
                let ty = args[0].get_type();
                let v = self
                    .call_intrinsic(name, &[ty], &[args[0].into()])?
                    .ok_or("bit intrinsic produced no value")?;

                Ok(vec![v])
            }
            Intrinsic::Ctlz | Intrinsic::Cttz => {
                // The second IR argument is the width; LLVM's is_zero_poison flag stays false.
                let name = if op == Intrinsic::Ctlz {
                    "llvm.ctlz"
                } else {
                    "llvm.cttz"
                };
                let ty = args[0].get_type();
                let no_poison = self.ctx.bool_type().const_zero();
                let v = self
                    .call_intrinsic(name, &[ty], &[args[0].into(), no_poison.into()])?
                    .ok_or("bit intrinsic produced no value")?;

                Ok(vec![v])
            }
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => {
                // (a, b, width_bytes) -> overflowed, through the `*.with.overflow` intrinsics.
                let name = match op {
                    Intrinsic::SAddOverflow => "llvm.sadd.with.overflow",
                    Intrinsic::UAddOverflow => "llvm.uadd.with.overflow",
                    Intrinsic::SSubOverflow => "llvm.ssub.with.overflow",
                    Intrinsic::USubOverflow => "llvm.usub.with.overflow",
                    Intrinsic::SMulOverflow => "llvm.smul.with.overflow",
                    _ => "llvm.umul.with.overflow",
                };
                let x = self.as_int(args[0])?;
                let y = self.as_int(args[1])?;
                let pair = self
                    .call_intrinsic(name, &[x.get_type().into()], &[x.into(), y.into()])?
                    .ok_or("overflow intrinsic produced no value")?;
                let flag = b
                    .build_extract_value(pair.into_struct_value(), 1, "")?
                    .into_int_value();

                Ok(vec![
                    b.build_int_z_extend(flag, self.ctx.i8_type(), "")?.into(),
                ])
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    /// The x86-64 instructions with no portable equivalent: `cpuid`, `xgetbv`, the timestamp and
    /// random-number instructions, fences, `pause` and prefetches.
    fn intrinsic_x86(
        &self,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let i64t = self.ctx.i64_type();

        match op {
            Intrinsic::CpuId => {
                let x86 = self.arch == Arch::X86;

                if !x86 && !self.arch.is_x86_64() {
                    return Err("CPUID requires an x86-64 or i686 target".into());
                }

                let i32t = self.ctx.i32_type();
                let outputs = self.ctx.struct_type(&[i32t.into(); 4], false);
                let ty = self.fn_type(Some(outputs.into()), &[i32t.into(); 2], false);
                // Tied EAX/ECX inputs select leaf/subleaf. On x86-64 LLVM owns saving EBX under
                // each platform ABI; on 32-bit x86 EBX holds the PIC base, so EBX's result goes
                // through a register of the compiler's choice by swapping it in and out. Side
                // effects and the memory clobber retain the architectural serialization boundary
                // through optimization.
                let (text, constraints) = if x86 {
                    (
                        "xchgl %ebx, $1\ncpuid\nxchgl %ebx, $1",
                        "={ax},=&r,={cx},={dx},0,2,~{memory},~{dirflag},~{fpsr},~{flags}",
                    )
                } else {
                    (
                        "cpuid",
                        "={ax},={bx},={cx},={dx},0,2,~{memory},~{dirflag},~{fpsr},~{flags}",
                    )
                };
                let asm = self.ctx.create_inline_asm(
                    ty,
                    text.into(),
                    constraints.into(),
                    true,
                    false,
                    None,
                    false,
                );
                let call_args = args
                    .iter()
                    .map(|&v| self.as_int(v).map(Into::into))
                    .collect::<R<Vec<BasicMetadataValueEnum>>>()?;
                let value = basic(self.builder.build_indirect_call(ty, asm, &call_args, "")?)
                    .ok_or("CPUID produced no value")?
                    .into_struct_value();

                (0..4)
                    .map(|i| {
                        self.builder
                            .build_extract_value(value, i, "")
                            .map_err(Into::into)
                    })
                    .collect()
            }
            Intrinsic::X86Xgetbv => {
                if !self.arch.is_x86_64() {
                    return Err("XGETBV requires an x86-64 target".into());
                }

                let i32t = self.ctx.i32_type();
                let outputs = self.ctx.struct_type(&[i32t.into(); 2], false);
                let ty = self.fn_type(Some(outputs.into()), &[i32t.into()], false);
                // Keep the architectural read even when its outputs are unused.
                // XGETBV preserves EFLAGS and does not access process memory.
                let (text, constraints) = ("xgetbv", "={dx},={ax},{cx}");
                let asm = self.ctx.create_inline_asm(
                    ty,
                    text.into(),
                    constraints.into(),
                    true,
                    false,
                    None,
                    false,
                );
                let index = self.as_int(args[0])?;
                let result =
                    basic(
                        self.builder
                            .build_indirect_call(ty, asm, &[index.into()], "")?,
                    )
                    .ok_or("XGETBV produced no value")?
                    .into_struct_value();

                // The results are EDX, then EAX.
                (0..2)
                    .map(|i| {
                        self.builder
                            .build_extract_value(result, i, "")
                            .map_err(Into::into)
                    })
                    .collect()
            }
            Intrinsic::X86Timestamp {
                aux,
            } => {
                if !self.arch.is_x86_64() {
                    return Err("x86 timestamp instruction requires an x86-64 target".into());
                }

                let i32t = self.ctx.i32_type();
                let fields = [i32t.into(); 3];
                let outputs = self.ctx.struct_type(
                    &fields[..if aux {
                        3
                    } else {
                        2
                    }],
                    false,
                );
                let (instruction, constraints) = if aux {
                    ("rdtscp", "={ax},={dx},={cx},~{memory}")
                } else {
                    ("rdtsc", "={ax},={dx},~{memory}")
                };
                let value = self
                    .inline_asm(instruction, constraints, Some(outputs.into()))?
                    .ok_or("timestamp instruction produced no value")?
                    .into_struct_value();
                let lo = self
                    .builder
                    .build_extract_value(value, 0, "")?
                    .into_int_value();
                let hi = self
                    .builder
                    .build_extract_value(value, 1, "")?
                    .into_int_value();
                let lo = self.builder.build_int_z_extend(lo, i64t, "")?;
                let hi = self.builder.build_int_z_extend(hi, i64t, "")?;
                let hi = self
                    .builder
                    .build_left_shift(hi, i64t.const_int(32, false), "")?;
                let timestamp = self.builder.build_or(lo, hi, "")?;
                let mut result = vec![timestamp.into()];

                if aux {
                    result.push(self.builder.build_extract_value(value, 2, "")?);
                }

                Ok(result)
            }
            Intrinsic::X86Random {
                seed,
                width,
            } => {
                if !self.arch.is_x86_64() {
                    return Err("x86 random instruction requires an x86-64 target".into());
                }

                let (ty, suffix) = match width {
                    Ty::I16 => (self.ctx.i16_type(), "w"),
                    Ty::I32 => (self.ctx.i32_type(), "l"),
                    Ty::I64 => (i64t, "q"),
                    _ => return Err("invalid x86 random instruction width".into()),
                };
                let outputs = self
                    .ctx
                    .struct_type(&[ty.into(), self.ctx.i8_type().into()], false);
                let instruction = if seed {
                    "rdseed"
                } else {
                    "rdrand"
                };
                let value = self
                    .inline_asm(
                        &format!("{instruction}{suffix} $0; setc $1"),
                        "=&r,=&q,~{flags}",
                        Some(outputs.into()),
                    )?
                    .ok_or("random instruction produced no value")?
                    .into_struct_value();

                (0..2)
                    .map(|i| {
                        self.builder
                            .build_extract_value(value, i, "")
                            .map_err(Into::into)
                    })
                    .collect()
            }
            Intrinsic::X86Fence(kind) => {
                if !self.arch.is_x86_64() {
                    return Err("x86 memory fence requires an x86-64 target".into());
                }

                let instruction = match kind {
                    ir::X86Fence::Load => "lfence",
                    ir::X86Fence::Store => "sfence",
                    ir::X86Fence::Full => "mfence",
                };

                self.inline_asm(instruction, "~{memory}", None)?;
                Ok(vec![])
            }
            Intrinsic::X86Pause => {
                if !self.arch.is_x86_64() {
                    return Err("x86 PAUSE requires an x86-64 target".into());
                }

                self.call_intrinsic("llvm.x86.sse2.pause", &[], &[])?;
                Ok(vec![])
            }
            Intrinsic::X86Prefetch(hint) => {
                if !self.arch.is_x86_64() {
                    return Err("x86 prefetch requires an x86-64 target".into());
                }

                let [address] = args else {
                    return Err("invalid x86 prefetch operands".into());
                };
                let pointer = self.coerce(*address, Ty::Ptr)?.into_pointer_value();
                let ty = self.fn_type(None, &[pointer.get_type().into()], false);
                let instruction = match hint {
                    ir::X86Prefetch::T0 => "prefetcht0",
                    ir::X86Prefetch::T1 => "prefetcht1",
                    ir::X86Prefetch::T2 => "prefetcht2",
                    ir::X86Prefetch::NonTemporal => "prefetchnta",
                };
                let asm = self.ctx.create_inline_asm(
                    ty,
                    format!("{instruction} ($0)"),
                    "r".into(),
                    true,
                    false,
                    None,
                    false,
                );

                self.builder
                    .build_indirect_call(ty, asm, &[pointer.into()], "")?;
                Ok(vec![])
            }
            _ => unreachable!("dispatched only for the x86 operations"),
        }
    }

    pub(super) fn intrinsic_machine(
        &self,
        _st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        _want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let i64t = self.ctx.i64_type();

        match op {
            // WebAssembly code cannot see its own call stack.
            Intrinsic::ReturnAddress if self.arch.is_wasm() => {
                Ok(vec![self.ptr_ty().const_null().into()])
            }
            Intrinsic::ReturnAddress => {
                let zero = self.ctx.i32_type().const_zero();
                let v = self
                    .call_intrinsic("llvm.returnaddress", &[], &[zero.into()])?
                    .ok_or("returnaddress produced no value")?;

                Ok(vec![v])
            }
            Intrinsic::CpuId
            | Intrinsic::X86Xgetbv
            | Intrinsic::X86Timestamp {
                ..
            }
            | Intrinsic::X86Random {
                ..
            }
            | Intrinsic::X86Fence(_)
            | Intrinsic::X86Pause
            | Intrinsic::X86Prefetch(_) => self.intrinsic_x86(op, args),
            Intrinsic::CycleCounter => {
                let v = match self.arch {
                    // The user-space virtual counter; PMCCNTR is not readable from EL0.
                    Arch::Aarch64 | Arch::Win64Arm => {
                        self.inline_asm("mrs $0, cntvct_el0", "=r", Some(i64t.into()))?
                    }
                    Arch::X86_64 | Arch::Win64 | Arch::X86 => {
                        self.call_intrinsic("llvm.readcyclecounter", &[], &[])?
                    }
                    // No cycle counter is visible to wasm code or to s390x user code.
                    Arch::Wasm | Arch::S390x | Arch::PowerPc64 | Arch::Arm32 | Arch::Avr => {
                        return Err(
                            "no architectural cycle counter is available on this target".into()
                        );
                    }
                };
                Ok(vec![v.ok_or("cycle counter produced no value")?])
            }
            Intrinsic::Syscall => {
                if !matches!(self.arch, Arch::X86_64 | Arch::Win64) {
                    return Err("`syscall` in #asm needs an x86-64 target".into());
                }

                let i64t = self.ctx.i64_type();
                let ty = self.fn_type(Some(i64t.into()), &[i64t.into(); 7], false);
                // rax = number; rdi, rsi, rdx, r10, r8, r9 = arguments; rcx and r11 are clobbered.
                let asm = self.ctx.create_inline_asm(
                    ty,
                    "syscall".to_string(),
                    "={rax},{rax},{rdi},{rsi},{rdx},{r10},{r8},{r9},~{rcx},~{r11},~{memory},~{dirflag},~{fpsr},~{flags}"
                        .to_string(),
                    true,
                    false,
                    None,
                    false,
                );
                let call_args = args
                    .iter()
                    .map(|&v| self.as_int(v).map(Into::into))
                    .collect::<R<Vec<BasicMetadataValueEnum>>>()?;
                let v = basic(self.builder.build_indirect_call(ty, asm, &call_args, "")?)
                    .ok_or("syscall produced no value")?;

                Ok(vec![v])
            }
            Intrinsic::Pause => {
                let asm = match self.arch {
                    Arch::Aarch64 | Arch::Win64Arm | Arch::Arm32 => "yield",
                    Arch::X86_64 | Arch::Win64 | Arch::X86 => "pause",
                    Arch::Wasm | Arch::S390x | Arch::PowerPc64 | Arch::Avr => return Ok(vec![]),
                };

                self.inline_asm(asm, "", None)?;
                Ok(vec![])
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    pub(super) fn intrinsic_fibers(
        &self,
        _st: &FnState<'ctx>,
        op: Intrinsic,
        args: &[BasicValueEnum<'ctx>],
        _want: &[Ty],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let b = &self.builder;
        let ptr_arg = |i: usize| {
            self.coerce(args[i], Ty::Ptr)
                .map(|v| v.into_pointer_value())
        };
        let size_arg = |i: usize| self.as_int(args[i]).and_then(|v| self.i64_of(v));

        match op {
            Intrinsic::FiberInit | Intrinsic::FiberSwitch | Intrinsic::FiberFree
                if self.arch.is_wasm() => Err(
                "fibers are not supported when compiling for WebAssembly: wasm code cannot switch stacks"
                    .into(),
            ),
            // Native fibers hold nothing but their stacks, which the program owns.
            Intrinsic::FiberFree => Ok(vec![]),
            Intrinsic::FiberSwitch => {
                let void = self.ctx.void_type();
                let ty = void.fn_type(&[self.ptr_ty().into(), self.ptr_ty().into()], false);
                let f = self.fiber_routine(jaic::fiber::SWITCH, ty)?;

                b.build_call(f, &[ptr_arg(0)?.into(), ptr_arg(1)?.into()], "")?;
                Ok(vec![])
            }
            Intrinsic::FiberInit => {
                // (fiber, stack, size, entry, data): `prepare` lays out the first frame below the
                // top of the stack; the context also records the stack's bounds, which Windows
                // wants in the thread information block when it switches to the fiber.
                let ptr = self.ptr_ty();
                let word = self.word_ty();
                let ty = word.fn_type(&[word.into(), ptr.into(), ptr.into()], false);
                let prepare = self.fiber_routine(jaic::fiber::PREPARE, ty)?;
                let (fiber, stack) = (ptr_arg(0)?, ptr_arg(1)?);
                let size = b.build_int_truncate_or_bit_cast(size_arg(2)?, word, "")?;
                let low = b.build_ptr_to_int(stack, word, "")?;
                let high = b.build_int_add(low, size, "")?;
                let sp = basic(b.build_call(
                    prepare,
                    &[high.into(), ptr_arg(3)?.into(), ptr_arg(4)?.into()],
                    "",
                )?)
                .ok_or("fiber prepare produced no value")?
                .into_int_value();
                let at = jaic::fiber::offsets(self.layout.pointer_size);

                for (offset, value) in [
                    (at.sp, sp),
                    (at.stack_low, low),
                    (at.stack_high, high),
                    (at.stack_dealloc, low),
                ] {
                    b.build_store(self.gep_const(fiber, offset)?, value)?;
                }

                Ok(vec![])
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    /// The fiber routine `name` (`jaic::fiber`), declared on first use. The assembly that defines
    /// both routines goes into the module with the first one, with symbols local to the module.
    fn fiber_routine(&self, name: &str, ty: FunctionType<'ctx>) -> R<FunctionValue<'ctx>> {
        if let Some(f) = self.module.get_function(name) {
            return Ok(f);
        }

        let text = jaic::fiber::module_asm(self.arch, self.target.is_apple())
            .ok_or("fibers need a native target")?;

        // One text defines both routines, so only the first one declared brings it.
        if [jaic::fiber::SWITCH, jaic::fiber::PREPARE]
            .iter()
            .all(|other| self.module.get_function(other).is_none())
        {
            crate::llvm_c::append_module_asm(self.module, &text);
        }

        Ok(self.module.add_function(name, ty, Some(Linkage::External)))
    }

    fn inline_asm(
        &self,
        text: &str,
        constraints: &str,
        ret: Option<BasicTypeEnum<'ctx>>,
    ) -> R<Option<BasicValueEnum<'ctx>>> {
        let ty = self.fn_type(ret, &[], false);
        let asm = self.ctx.create_inline_asm(
            ty,
            text.to_string(),
            constraints.to_string(),
            true,
            false,
            None,
            false,
        );

        Ok(basic(self.builder.build_indirect_call(ty, asm, &[], "")?))
    }

    /// `black_box` of a scalar: an empty assembly block that takes the value in a register and
    /// gives it back in the same one. It emits no instruction, but the optimizer must assume the
    /// block changed the value and touched memory, so the value is never known and whatever
    /// computed it is kept.
    pub(super) fn black_box(&self, value: BasicValueEnum<'ctx>) -> R<BasicValueEnum<'ctx>> {
        let ty = value.get_type();
        let class = if ty.is_float_type() {
            match self.arch {
                Arch::Aarch64 | Arch::Win64Arm | Arch::Arm32 => "w",
                Arch::Avr => "r",
                Arch::X86_64 | Arch::Win64 | Arch::X86 => "x",
                Arch::S390x | Arch::PowerPc64 => "f",
                Arch::Wasm => "r",
            }
        } else {
            "r"
        };
        let fn_ty = self.fn_type(Some(ty), &[ty.into()], false);
        let asm = self.ctx.create_inline_asm(
            fn_ty,
            String::new(),
            format!("={class},0,~{{memory}}"),
            true,
            false,
            None,
            false,
        );

        basic(
            self.builder
                .build_indirect_call(fn_ty, asm, &[value.into()], "")?,
        )
        .ok_or_else(|| "black_box produced no value".into())
    }

    /// `black_box` of an aggregate: an empty assembly block that is given the address of the
    /// copy and may read and write it.
    pub(super) fn black_box_memory(&self, pointer: PointerValue<'ctx>) -> R<()> {
        let ptr_ty = self.ptr_ty();
        let fn_ty = self.fn_type(None, &[ptr_ty.into()], false);
        let asm = self.ctx.create_inline_asm(
            fn_ty,
            String::new(),
            "r,~{memory}".to_string(),
            true,
            false,
            None,
            false,
        );

        self.builder
            .build_indirect_call(fn_ty, asm, &[pointer.into()], "")?;
        Ok(())
    }
}

/// The LLVM ordering of an `ir::ORDER_*` constant.
fn atomic_ordering(order: u8) -> AtomicOrdering {
    match order {
        ir::ORDER_RELAXED => AtomicOrdering::Monotonic,
        ir::ORDER_ACQUIRE => AtomicOrdering::Acquire,
        ir::ORDER_RELEASE => AtomicOrdering::Release,
        ir::ORDER_ACQ_REL => AtomicOrdering::AcquireRelease,
        _ => AtomicOrdering::SequentiallyConsistent,
    }
}
