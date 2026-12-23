//! Lowering compiler intrinsics and the `#intrinsic "llvm.*"` procedures the standard library
//! declares.
use cranelift_codegen::ir::{
    self, AtomicRmwOp, InstBuilder, MemFlagsData, Value, condcodes::IntCC, types,
};
use jaic::ir::X86Inst;
use jaic::ir::{AtomicOp, CheckReason, Intrinsic, LlvmIntrinsic, Ty, Val};

use super::R;
use super::clif_ty;
use super::data::Helper;
use super::function::Cx;
use crate::x86_inst;

impl Cx<'_, '_> {
    /// Trap, and go on lowering in a block nothing reaches (a trap ends a Cranelift block, an IR
    /// intrinsic does not).
    pub(crate) fn trap_here(&mut self) {
        self.b.ins().trap(super::checks::TRAP);
        let rest = self.b.create_block();

        self.b.switch_to_block(rest);
    }

    /// The Cranelift integer type an atomic access of IR class `ty` goes through: atomic
    /// operations compare and exchange bits, so floats and pointers use the integer of their width.
    fn atomic_ty(&self, ty: Ty) -> R<ir::Type> {
        Ok(match ty {
            Ty::I8 => types::I8,
            Ty::I16 => types::I16,
            Ty::I32 | Ty::F32 => types::I32,
            Ty::I64 | Ty::F64 | Ty::Ptr => types::I64,
            _ => return Err("an atomic operation takes 1, 2, 4 or 8 bytes".into()),
        })
    }

    /// `v` as the integer of its width.
    fn bits(&mut self, v: Value) -> Value {
        let ty = self.b.func.dfg.value_type(v);

        if ty.is_float() {
            let int = ir::Type::int(ty.bits() as u16).expect("an integer as wide as a float");
            self.b.ins().bitcast(int, MemFlagsData::new(), v)
        } else {
            v
        }
    }

    fn constant(&self, v: Val, what: &str) -> R<u64> {
        self.consts[v.0 as usize].ok_or_else(|| format!("{what} is not a constant").into())
    }

    pub(crate) fn call_helper(&mut self, helper: Helper, args: &[Value]) -> Vec<Value> {
        let f = self.helper(helper);
        let call = self.b.ins().call(f, args);

        self.b.inst_results(call).to_vec()
    }

    /// `ByteLookup`: each 16-byte block of the indices looks up the one 16-byte table; an index
    /// of 16 or more gives 0, as `swizzle` does.
    fn byte_lookup(&mut self, width: u8, dst: Value, table: Value, indices: Value) {
        let flags = MemFlagsData::new();

        // Baseline x86-64 has no `pshufb` (SSSE3), and `swizzle` there is a call to a library
        // routine nothing links: look the bytes up one at a time.
        if self.sh.arch.is_x86_64() {
            let zero = self.b.ins().iconst(types::I8, 0);

            for k in 0..i32::from(width) {
                let byte = self.b.ins().load(types::I8, flags, indices, k);
                let index = self.b.ins().uextend(types::I64, byte);
                let low = self.b.ins().band_imm_s(index, 15);
                let at = self.b.ins().iadd(table, low);
                let found = self.b.ins().load(types::I8, flags, at, 0);
                let inside = self.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, index, 16);
                let out = self.b.ins().select(inside, found, zero);

                self.b.ins().store(flags, out, dst, k);
            }

            return;
        }

        let table = self.b.ins().load(types::I8X16, flags, table, 0);

        for k in 0..i32::from(width) / 16 {
            let idx = self.b.ins().load(types::I8X16, flags, indices, 16 * k);
            let out = self.b.ins().swizzle(table, idx);

            self.b.ins().store(flags, out, dst, 16 * k);
        }
    }

    /// `SignMask`: bit i of the result is the top bit of byte i.
    fn sign_mask(&mut self, width: u8, src: Value) -> Value {
        let flags = MemFlagsData::new();
        let mut mask = self.b.ins().iconst(types::I64, 0);

        for k in 0..i32::from(width) / 16 {
            let v = self.b.ins().load(types::I8X16, flags, src, 16 * k);
            let bits = self.b.ins().vhigh_bits(types::I64, v);
            let bits = self.b.ins().ishl_imm_u(bits, i64::from(16 * k));

            mask = self.b.ins().bor(mask, bits);
        }

        mask
    }

    /// `fiber_init(fiber, stack, size, entry, data)`: `prepare` lays out the first frame below the
    /// top of the stack, and the context records the stack pointer and the stack's bounds.
    fn fiber_init(&mut self, fiber: Value, low: Value, size: Value, entry: Value, data: Value) {
        let high = self.b.ins().iadd(low, size);
        let sp = self.call_helper(Helper::FiberPrepare, &[high, entry, data])[0];
        let at = jaic::fiber::offsets(8);

        for (offset, value) in [
            (at.sp, sp),
            (at.stack_low, low),
            (at.stack_high, high),
            (at.stack_dealloc, low),
        ] {
            self.b
                .ins()
                .store(MemFlagsData::new(), value, fiber, offset as i32);
        }
    }

    /// The atomic and volatile memory intrinsics: `op` is one of them.
    fn atomic_intrinsic(&mut self, op: Intrinsic, args: &[Val], want: &[Ty]) -> R<Vec<Value>> {
        let arg = |cx: &mut Self, i: usize| cx.get(args[i]);
        let ptr = |cx: &mut Self, i: usize| cx.get_i64(args[i]);
        let flags = MemFlagsData::new();
        let first_want = || want.first().copied().ok_or("an intrinsic has no result");

        Ok(match op {
            Intrinsic::CompareAndSwap => {
                let p = ptr(self, 0)?;
                let old = arg(self, 1)?;
                let float = self.b.func.dfg.value_type(old);
                let old = self.bits(old);
                let new = arg(self, 2)?;
                let new = self.bits(new);
                let new = self.coerce(new, self.b.func.dfg.value_type(old));
                let prev = self.b.ins().atomic_cas(flags, p, old, new);
                let ok = self.b.ins().icmp(IntCC::Equal, prev, old);
                let prev = self.coerce(prev, float);

                vec![ok, prev]
            }
            Intrinsic::AtomicLoad(_) | Intrinsic::VolatileLoad => {
                let ty = first_want()?;
                let int = self.atomic_ty(ty)?;
                let p = ptr(self, 0)?;
                let v = if matches!(op, Intrinsic::AtomicLoad(_)) {
                    self.b.ins().atomic_load(int, flags, p)
                } else {
                    // Unoptimized code keeps every access as written.
                    self.b.ins().load(int, flags, p, 0)
                };

                vec![self.coerce(v, clif_ty(ty)?)]
            }
            Intrinsic::AtomicStore(_) | Intrinsic::VolatileStore => {
                let p = ptr(self, 0)?;
                let v = arg(self, 1)?;
                let v = self.bits(v);

                if matches!(op, Intrinsic::AtomicStore(_)) {
                    self.b.ins().atomic_store(flags, v, p);
                } else {
                    self.b.ins().store(flags, v, p, 0);
                }

                vec![]
            }
            Intrinsic::AtomicRmw(rmw, _) => {
                let ty = first_want()?;
                let p = ptr(self, 0)?;
                let v = arg(self, 1)?;
                let v = self.bits(v);
                let v = self.coerce(v, self.atomic_ty(ty)?);
                let rmw = match rmw {
                    AtomicOp::Xchg => AtomicRmwOp::Xchg,
                    AtomicOp::Add => AtomicRmwOp::Add,
                    AtomicOp::Sub => AtomicRmwOp::Sub,
                    AtomicOp::And => AtomicRmwOp::And,
                    AtomicOp::Or => AtomicRmwOp::Or,
                    AtomicOp::Xor => AtomicRmwOp::Xor,
                };
                let int = self.b.func.dfg.value_type(v);
                let old = self.b.ins().atomic_rmw(int, flags, rmw, p, v);

                vec![self.coerce(old, clif_ty(ty)?)]
            }
            Intrinsic::AtomicCas(..) => {
                let ty = want
                    .get(1)
                    .copied()
                    .ok_or("a compare-exchange has no value")?;
                let int = self.atomic_ty(ty)?;
                let p = ptr(self, 0)?;
                let old = arg(self, 1)?;
                let old = self.bits(old);
                let old = self.coerce(old, int);
                let new = arg(self, 2)?;
                let new = self.bits(new);
                let new = self.coerce(new, int);
                let prev = self.b.ins().atomic_cas(flags, p, old, new);
                let ok = self.b.ins().icmp(IntCC::Equal, prev, old);

                vec![ok, self.coerce(prev, clif_ty(ty)?)]
            }
            _ => unreachable!("`intrinsic` sends only atomic and volatile accesses here"),
        })
    }

    pub(crate) fn intrinsic(&mut self, op: Intrinsic, args: &[Val], want: &[Ty]) -> R<Vec<Value>> {
        let arg = |cx: &mut Self, i: usize| cx.get(args[i]);
        let ptr = |cx: &mut Self, i: usize| cx.get_i64(args[i]);

        Ok(match op {
            Intrinsic::Memcpy => {
                let (d, s, n) = (ptr(self, 0)?, ptr(self, 1)?, ptr(self, 2)?);

                self.call_mem(cranelift_codegen::ir::LibCall::Memmove, &[d, s, n]);
                vec![]
            }
            Intrinsic::Memset => {
                let d = ptr(self, 0)?;
                let byte = arg(self, 1)?;
                let byte = self.coerce(byte, types::I8);
                let n = ptr(self, 2)?;

                self.call_mem(cranelift_codegen::ir::LibCall::Memset, &[d, byte, n]);
                vec![]
            }
            Intrinsic::Memcmp => {
                let (a, b, n) = (ptr(self, 0)?, ptr(self, 1)?, ptr(self, 2)?);
                let r = self.call_helper(Helper::Memcmp, &[a, b, n])[0];
                // Normalized to -1/0/1 as I16, like the interpreter.
                let lt = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, r, 0);
                let gt = self.b.ins().icmp_imm_s(IntCC::SignedGreaterThan, r, 0);
                let pos = self.b.ins().uextend(types::I16, gt);
                let lt = self.b.ins().uextend(types::I16, lt);
                let neg = self.b.ins().ineg(lt);

                vec![self.b.ins().bor(pos, neg)]
            }
            Intrinsic::CompareAndSwap
            | Intrinsic::AtomicLoad(_)
            | Intrinsic::VolatileLoad
            | Intrinsic::AtomicStore(_)
            | Intrinsic::VolatileStore
            | Intrinsic::AtomicRmw(..)
            | Intrinsic::AtomicCas(..) => self.atomic_intrinsic(op, args, want)?,
            Intrinsic::DebugBreak => {
                self.b.ins().debugtrap();
                vec![]
            }
            Intrinsic::Trap => {
                if let Some(&reason) = args.first() {
                    let reason = self.constant(reason, "trap reason")?;
                    let zero = self.b.ins().iconst(types::I64, 0);
                    let fatal = self.b.ins().iconst(types::I8, 1);

                    self.report_check(reason, zero, zero, fatal)?;
                }

                self.trap_here();
                vec![]
            }
            Intrinsic::CheckFailed => {
                let reason = self.constant(args[0], "check reason")?;
                let (a, b) = (self.get_i64(args[1])?, self.get_i64(args[2])?);
                let fatal = self.constant(args[3], "check fatality")?;
                let fatal_value = self.b.ins().iconst(types::I8, (fatal != 0) as i64);

                self.report_check(reason, a, b, fatal_value)?;

                if fatal != 0 {
                    self.trap_here();
                }

                vec![]
            }
            Intrinsic::BoundsCheck => {
                // Fails unless `0 <= index < count`, as signed numbers. An unsigned compare says
                // that whenever the count is not negative.
                let known = self.consts[args[1].0 as usize];
                let (index, count) = (self.get_i64(args[0])?, self.get_i64(args[1])?);
                let out = self
                    .b
                    .ins()
                    .icmp(IntCC::UnsignedGreaterThanOrEqual, index, count);

                self.trap_if(out, CheckReason::Bounds, index, count)?;

                if known.is_none_or(|n| (n as i64) < 0) {
                    let negative = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, count, 0);

                    self.trap_if(negative, CheckReason::Bounds, index, count)?;
                }

                vec![]
            }
            Intrinsic::CompilerWrite => {
                // (ptr, count, to_stderr): write(2) on fd 1 or 2.
                let (p, n) = (ptr(self, 0)?, ptr(self, 1)?);
                let to_err = arg(self, 2)?;
                let to_err = self.is_nonzero(to_err);
                let two = self.b.ins().iconst(types::I32, 2);
                let one = self.b.ins().iconst(types::I32, 1);
                let fd = self.b.ins().select(to_err, two, one);

                self.call_helper(Helper::Write, &[fd, p, n]);
                vec![]
            }
            Intrinsic::Sqrt => vec![self.unary(args[0], |b, x| b.ins().sqrt(x))?],
            Intrinsic::Floor => vec![self.unary(args[0], |b, x| b.ins().floor(x))?],
            Intrinsic::Ceil => vec![self.unary(args[0], |b, x| b.ins().ceil(x))?],
            Intrinsic::Trunc => vec![self.unary(args[0], |b, x| b.ins().trunc(x))?],
            Intrinsic::Fabs => vec![self.unary(args[0], |b, x| b.ins().fabs(x))?],
            Intrinsic::Sin | Intrinsic::Cos | Intrinsic::Round => {
                let x = arg(self, 0)?;
                let f32 = self.b.func.dfg.value_type(x) == types::F32;
                let helper = match (op, f32) {
                    (Intrinsic::Sin, false) => Helper::Sin,
                    (Intrinsic::Sin, true) => Helper::Sinf,
                    (Intrinsic::Cos, false) => Helper::Cos,
                    (Intrinsic::Cos, true) => Helper::Cosf,
                    (_, false) => Helper::Round,
                    (_, true) => Helper::Roundf,
                };

                self.call_helper(helper, &[x])
            }
            Intrinsic::Fma => {
                let (a, b, c) = (arg(self, 0)?, arg(self, 1)?, arg(self, 2)?);
                vec![self.b.ins().fma(a, b, c)]
            }
            Intrinsic::MulWide => {
                let (x, y) = (arg(self, 0)?, arg(self, 1)?);
                let high = self.b.ins().umulhi(x, y);

                vec![high, self.b.ins().imul(x, y)]
            }
            Intrinsic::Popcount => vec![self.unary(args[0], |b, x| b.ins().popcnt(x))?],
            Intrinsic::Ctlz => vec![self.unary(args[0], |b, x| b.ins().clz(x))?],
            Intrinsic::Cttz => vec![self.unary(args[0], |b, x| b.ins().ctz(x))?],
            Intrinsic::Bswap => {
                let x = arg(self, 0)?;

                if self.b.func.dfg.value_type(x) == types::I8 {
                    vec![x]
                } else {
                    vec![self.b.ins().bswap(x)]
                }
            }
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => {
                let x = arg(self, 0)?;
                let y = arg(self, 1)?;
                let y = self.coerce(y, self.b.func.dfg.value_type(x));
                let (_, flag) = match op {
                    Intrinsic::SAddOverflow => self.b.ins().sadd_overflow(x, y),
                    Intrinsic::UAddOverflow => self.b.ins().uadd_overflow(x, y),
                    Intrinsic::SSubOverflow => self.b.ins().ssub_overflow(x, y),
                    Intrinsic::USubOverflow => self.b.ins().usub_overflow(x, y),
                    Intrinsic::SMulOverflow => self.b.ins().smul_overflow(x, y),
                    _ => self.b.ins().umul_overflow(x, y),
                };

                vec![flag]
            }
            Intrinsic::ReturnAddress => vec![self.b.ins().get_return_address(types::I64)],
            Intrinsic::CycleCounter => self.call_helper(Helper::CycleCounter, &[]),
            Intrinsic::Pause => {
                self.call_helper(Helper::Pause, &[]);
                vec![]
            }
            // Unoptimized code folds nothing, so the value is already opaque.
            Intrinsic::BlackBox => vec![arg(self, 0)?],
            Intrinsic::BlackBoxMemory => vec![],
            Intrinsic::IsCompileTime => {
                let ty = clif_ty(want.first().copied().unwrap_or(Ty::I8))?;
                vec![self.b.ins().iconst(ty, 0)]
            }
            // Only compile-time code reaches it; elsewhere it stops the program.
            Intrinsic::DynamicSpecialize(_) => {
                self.trap_here();
                vec![self.b.ins().iconst(types::I64, 0)]
            }
            // Native fibers hold nothing but their stacks, which the program owns.
            Intrinsic::FiberFree => vec![],
            Intrinsic::FiberSwitch => {
                let (from, to) = (ptr(self, 0)?, ptr(self, 1)?);

                self.call_helper(Helper::FiberSwitch, &[from, to]);
                vec![]
            }
            Intrinsic::FiberInit => {
                let (fiber, stack, size) = (ptr(self, 0)?, ptr(self, 1)?, ptr(self, 2)?);
                let (entry, data) = (ptr(self, 3)?, ptr(self, 4)?);

                self.fiber_init(fiber, stack, size, entry, data);
                vec![]
            }
            Intrinsic::Wide(..) => {
                return Err(self.unsupported("`float16`, `float128` and `long double` arithmetic"));
            }
            Intrinsic::WideInt(op, signed) => self.wide_int(op, signed, args)?,
            Intrinsic::ByteLookup(width) => {
                let (dst, table, indices) = (ptr(self, 0)?, ptr(self, 1)?, ptr(self, 2)?);

                self.byte_lookup(width, dst, table, indices);
                vec![]
            }
            Intrinsic::SignMask(width) => {
                let src = ptr(self, 0)?;
                vec![self.sign_mask(width, src)]
            }
            Intrinsic::StringCompare(..) => {
                return Err(self.unsupported(format!("the `#asm` SIMD operation {op:?}")));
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
            | Intrinsic::X86Prefetch(_)
            | Intrinsic::X86Sha(..)
            | Intrinsic::ArmSha(_)
            | Intrinsic::Syscall => return self.x86_machine(op, args),
            Intrinsic::X86Inst(op, ty) => return self.x86_inst(op, ty, args),
        })
    }

    /// The x86-64 machine instructions, each a small helper function (`data::Helper`) because
    /// Cranelift has no operation for them. `cpuid` (leaf, subleaf: eax, ebx, ecx, edx),
    /// `xgetbv` (index: edx, eax) and `rdtscp` (timestamp, `IA32_TSC_AUX`) store their extra
    /// results in a stack slot to read back, as does the success flag of `rdrand` and `rdseed`;
    /// `syscall` reads its number and arguments from one.
    fn x86_machine(&mut self, op: Intrinsic, args: &[Val]) -> R<Vec<Value>> {
        // A SHA extension instruction runs only where the block or the procedure says so;
        // anywhere else the caller computes it with ordinary operations.
        if let Intrinsic::X86Sha(..) | Intrinsic::ArmSha(_) = op {
            let (helper, usable) = match op {
                Intrinsic::X86Sha(sha, named) => (
                    Helper::Sha(sha),
                    self.sh.arch.is_x86_64()
                        && (named || crate::data::has_feature(self.func, sha.feature())),
                ),
                Intrinsic::ArmSha(sha) => (
                    Helper::ArmSha(sha),
                    self.sh.arch.is_aarch64() && crate::data::has_feature(self.func, sha.feature()),
                ),
                _ => unreachable!("matched above"),
            };

            if !usable {
                return Ok(vec![self.b.ins().iconst(types::I8, 0)]);
            }

            let mut call = Vec::with_capacity(4);

            for &a in args {
                call.push(self.get(a)?);
            }

            self.call_helper(helper, &call);

            return Ok(vec![self.b.ins().iconst(types::I8, 1)]);
        }

        if !self.sh.arch.is_x86_64() {
            return Err(self.unsupported(format!("the `#asm` instruction {op:?}")));
        }

        let flags = MemFlagsData::new();

        match op {
            Intrinsic::CpuId | Intrinsic::X86Xgetbv => {
                let (helper, count) = if op == Intrinsic::CpuId {
                    (Helper::CpuId, 4)
                } else {
                    (Helper::Xgetbv, 2)
                };
                let out = self.call_temp(16, 4);
                let mut call = Vec::with_capacity(3);

                for &a in args {
                    call.push(self.get(a)?);
                }

                call.push(out);
                self.call_helper(helper, &call);

                Ok((0..count)
                    .map(|i| self.b.ins().load(types::I32, flags, out, 4 * i))
                    .collect())
            }
            Intrinsic::X86Timestamp {
                aux: false,
            } => Ok(self.call_helper(Helper::CycleCounter, &[])),
            Intrinsic::X86Timestamp {
                aux: true,
            } => {
                let out = self.call_temp(16, 4);
                let timestamp = self.call_helper(Helper::Rdtscp, &[out])[0];
                let aux = self.b.ins().load(types::I32, flags, out, 0);

                Ok(vec![timestamp, aux])
            }
            Intrinsic::X86Random {
                seed,
                width,
            } => {
                let bits = match width {
                    Ty::I16 => 16,
                    Ty::I32 => 32,
                    Ty::I64 => 64,
                    _ => return Err(self.unsupported("an x86 random instruction of this width")),
                };
                let out = self.call_temp(16, 4);
                let result = self.call_helper(
                    Helper::Random {
                        seed,
                        bits,
                    },
                    &[out],
                )[0];
                let value = if bits == 64 {
                    result
                } else {
                    self.b.ins().ireduce(clif_ty(width)?, result)
                };
                let carry = self.b.ins().load(types::I8, flags, out, 0);

                Ok(vec![value, carry])
            }
            Intrinsic::X86Fence(kind) => {
                self.call_helper(Helper::Fence(kind), &[]);
                Ok(vec![])
            }
            Intrinsic::X86Pause => {
                self.call_helper(Helper::Pause, &[]);
                Ok(vec![])
            }
            Intrinsic::X86Prefetch(hint) => {
                let address = self.get(args[0])?;

                self.call_helper(Helper::Prefetch(hint), &[address]);
                Ok(vec![])
            }
            Intrinsic::X86Sha(..) | Intrinsic::ArmSha(_) => {
                unreachable!("handled before the architecture check")
            }
            Intrinsic::Syscall => {
                let words = self.call_temp(8 * args.len() as u64, 8);

                for (i, &a) in args.iter().enumerate() {
                    let word = self.get(a)?;

                    self.b.ins().store(flags, word, words, 8 * i as i32);
                }

                Ok(self.call_helper(Helper::Syscall, &[words]))
            }
            _ => unreachable!("dispatched only for the x86 machine instructions"),
        }
    }

    /// The instruction an `#asm` block names, through its helper.
    fn x86_inst(&mut self, op: X86Inst, ty: Ty, args: &[Val]) -> R<Vec<Value>> {
        if !self.sh.arch.is_x86_64() {
            return Err(self.unsupported(format!("the `#asm` instruction {op:?}")));
        }

        let mut call = Vec::with_capacity(4);

        for &a in args {
            call.push(self.get(a)?);
        }

        let second = x86_inst::has_second(op).then(|| self.call_temp(16, 4));

        call.extend(second);
        let mut results = self.call_helper(Helper::X86Inst(op, ty), &call);

        if let Some(out) = second {
            let ty = if op == X86Inst::Mulx {
                clif_ty(ty)?
            } else {
                types::I8
            };
            let other = self.b.ins().load(ty, MemFlagsData::new(), out, 0);

            // `mulx` returns the high half; the low one is at `out`.
            results.push(other);
        }

        if x86_inst::on_blocks(op) {
            results.push(self.b.ins().iconst(types::I8, 1));
        }

        Ok(results)
    }

    fn unary(
        &mut self,
        v: Val,
        f: impl FnOnce(&mut cranelift_frontend::FunctionBuilder, Value) -> Value,
    ) -> R<Value> {
        let x = self.get(v)?;
        Ok(f(&mut self.b, x))
    }

    /// A call to `#intrinsic "llvm.<name>"`: the operation it names (`None`: one this backend
    /// does not lower).
    pub(crate) fn llvm_intrinsic(
        &mut self,
        name: &str,
        op: Option<LlvmIntrinsic>,
        args: &[Value],
    ) -> R<Vec<Value>> {
        let Some(op) = op else {
            return Err(self.unsupported(format!("the intrinsic `llvm.{name}`")));
        };
        let operand = || {
            args.first()
                .copied()
                .ok_or_else(|| format!("`llvm.{name}` takes an argument"))
        };

        Ok(match op {
            LlvmIntrinsic::Trap => {
                self.trap_here();
                vec![]
            }
            LlvmIntrinsic::DebugTrap => {
                self.b.ins().debugtrap();
                vec![]
            }
            LlvmIntrinsic::Sqrt => vec![self.b.ins().sqrt(operand()?)],
            LlvmIntrinsic::Floor => vec![self.b.ins().floor(operand()?)],
            LlvmIntrinsic::Ceil => vec![self.b.ins().ceil(operand()?)],
            LlvmIntrinsic::Trunc => vec![self.b.ins().trunc(operand()?)],
            LlvmIntrinsic::FAbs => vec![self.b.ins().fabs(operand()?)],
            LlvmIntrinsic::Nearest => vec![self.b.ins().nearest(operand()?)],
            LlvmIntrinsic::CtPop => vec![self.b.ins().popcnt(operand()?)],
            LlvmIntrinsic::BitReverse => vec![self.b.ins().bitrev(operand()?)],
            LlvmIntrinsic::ByteSwap => vec![self.b.ins().bswap(operand()?)],
        })
    }
}
