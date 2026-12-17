//! Intrinsics: inline operations, C library and `libm` calls, atomics, machine routines and
//! `llvm.*` intrinsics.
use jaic::ir::{self, Intrinsic, LlvmIntrinsic, Val};
use jaic_native::machine_code;
use tpde_sys::jai::{self, Op, Ty};

use super::{Flow, Fx, R, Target, int_of, ty, unsupported};

impl Fx<'_, '_> {
    /// The constant value of IR value `v`, which the IR requires to be one.
    fn constant(&self, v: Val, what: &str) -> R<u64> {
        self.consts[v.0 as usize].ok_or_else(|| format!("{what} is not a constant").into())
    }

    /// A call of the machine-code helper `name` (`jaic_native::machine_code`).
    pub(super) fn call_code(
        &mut self,
        name: &str,
        code: &[u8],
        args: &[u32],
        result: Option<Ty>,
    ) -> Option<u32> {
        let sym = self.f.syms.machine_code(self.f.m, name, code);
        let results: &[Ty] = match &result {
            Some(t) => std::slice::from_ref(t),
            None => &[],
        };

        self.f
            .call(Target::Sym(sym), args, results, false)
            .first()
            .copied()
    }

    /// `cpuid` or `xgetbv`: the helper stores `count` 32-bit results in memory, read back here.
    fn call_code_out(
        &mut self,
        name: &str,
        code: &[u8],
        args: &[Val],
        count: u64,
    ) -> R<Vec<(u32, Ty)>> {
        let out = *self.helper_out.get_or_insert_with(|| self.f.slot(16, 4));
        let mut argv = Vec::with_capacity(args.len() + 1);

        for &a in args {
            argv.push(self.get_as(a, ir::Ty::I32)?);
        }

        argv.push(out);
        self.call_code(name, code, &argv, None);
        Ok((0..count)
            .map(|i| {
                let p = self.f.offset(out, 4 * i);
                (self.f.load(Ty::I32, p), Ty::I32)
            })
            .collect())
    }

    /// A C math library function of a float, by the float's class: `floor`, `floorf`...
    fn libm(&mut self, name: &str, args: &[u32], t: Ty) -> R<u32> {
        let name = match t {
            Ty::F64 => name.to_string(),
            Ty::F32 => format!("{name}f"),
            _ => return Err(format!("`{name}` of an integer").into()),
        };

        Ok(self.f.call_c(&name, args, Some(t)).expect("a result"))
    }

    /// `(a, b, c) -> a * b + c` with a single rounding, through the C library's `fma`.
    fn fma(&mut self, args: &[Val]) -> R<Vec<(u32, Ty)>> {
        let (a, t) = self.get(args[0])?;
        let (b, tb) = self.get(args[1])?;
        let (c, tc) = self.get(args[2])?;
        let b = self.f.coerce(b, tb, t);
        let c = self.f.coerce(c, tc, t);

        Ok(vec![(self.libm("fma", &[a, b, c], t)?, t)])
    }

    /// `(a, b) -> (high, low)`: the 128-bit product of two 64-bit integers, through the `__multi3`
    /// routine on the operands widened to 128 bits.
    fn mul_wide(&mut self, args: &[Val]) -> R<Vec<(u32, Ty)>> {
        let (x, tx) = self.get(args[0])?;
        let (y, ty_y) = self.get(args[1])?;
        let y = self.f.coerce(y, ty_y, tx);
        let sym = self.f.syms.helper(self.f.m, "__multi3");
        let zero = self.f.konst(Ty::I64, 0);
        let (x_hi, y_hi) = (zero, zero);
        let r = self.f.call(
            Target::Sym(sym),
            &[x, x_hi, y, y_hi],
            &[Ty::I64, Ty::I64],
            false,
        );

        Ok(vec![(r[1], Ty::I64), (r[0], Ty::I64)])
    }

    pub(super) fn intrinsic(
        &mut self,
        op: Intrinsic,
        args: &[Val],
        want: &[ir::Ty],
    ) -> R<(Flow, Vec<(u32, Ty)>)> {
        let mut flow = Flow::Next;
        let out = match op {
            Intrinsic::Memcpy => {
                let (d, s, n) = (
                    self.get_i64(args[0])?,
                    self.get_i64(args[1])?,
                    self.get_i64(args[2])?,
                );

                self.f.call_c("memmove", &[d, s, n], Some(Ty::I64));
                vec![]
            }
            Intrinsic::Memset => {
                let d = self.get_i64(args[0])?;
                let byte = self.get_as(args[1], ir::Ty::I8)?;
                let byte = self.f.coerce(byte, Ty::I8, Ty::I32);
                let n = self.get_i64(args[2])?;

                self.f.call_c("memset", &[d, byte, n], Some(Ty::I64));
                vec![]
            }
            Intrinsic::Memcmp => {
                let (a, b, n) = (
                    self.get_i64(args[0])?,
                    self.get_i64(args[1])?,
                    self.get_i64(args[2])?,
                );
                let f = &mut self.f;
                let r = f
                    .call_c("memcmp", &[a, b, n], Some(Ty::I32))
                    .expect("a result");
                // Normalized to -1/0/1 as I16, like the interpreter.
                let zero = f.konst(Ty::I32, 0);
                let lt = f.cmp(jai::Cmp::SLt, Ty::I32, r, zero);
                let gt = f.cmp(jai::Cmp::SGt, Ty::I32, r, zero);
                let pos = f.conv(jai::Conv::ZExt, Ty::I8, Ty::I16, gt);
                let lt = f.conv(jai::Conv::ZExt, Ty::I8, Ty::I16, lt);
                let neg = f.un(jai::Un::Neg, Ty::I16, lt);

                vec![(f.bin(jai::Bin::Or, Ty::I16, pos, neg), Ty::I16)]
            }
            Intrinsic::AtomicLoad(_)
            | Intrinsic::AtomicStore(_)
            | Intrinsic::AtomicRmw(..)
            | Intrinsic::AtomicCas(..)
            | Intrinsic::CompareAndSwap => self.atomic(op, args, want)?,
            // Unoptimized code keeps every access as written.
            Intrinsic::VolatileLoad => {
                let t = ty(*want.first().ok_or("a load has no result")?)?;
                let p = self.get_i64(args[0])?;

                vec![(self.f.load(t, p), t)]
            }
            Intrinsic::VolatileStore => {
                let p = self.get_i64(args[0])?;
                let (v, t) = self.get(args[1])?;

                self.f.store(t, p, v);
                vec![]
            }
            Intrinsic::DebugBreak => {
                self.f.inst(Op::DebugTrap, 0, Ty::I64, &[], &[]);
                vec![]
            }
            Intrinsic::Trap => {
                if let Some(&reason) = args.first() {
                    let reason = self.constant(reason, "trap reason")?;
                    let zero = self.f.konst(Ty::I64, 0);

                    self.f.report(reason, zero, zero, true)?;
                }

                flow = Flow::Stop;
                vec![]
            }
            // `#dynamic_specialize` runs only at compile time.
            Intrinsic::DynamicSpecialize(_) => {
                flow = Flow::Stop;
                vec![]
            }
            Intrinsic::CheckFailed => {
                let reason = self.constant(args[0], "check reason")?;
                let (a, b) = (self.get_i64(args[1])?, self.get_i64(args[2])?);
                let fatal = self.constant(args[3], "check fatality")? != 0;

                self.f.report(reason, a, b, fatal)?;

                if fatal {
                    flow = Flow::Stop;
                }

                vec![]
            }
            Intrinsic::BoundsCheck => {
                // Unsigned: a negative index is out of range too.
                let (index, count) = (self.get_i64(args[0])?, self.get_i64(args[1])?);
                let line = u64::from(self.f.loc.1);

                self.f
                    .check(Op::CheckBounds, Ty::I64, &[index, count], line);
                vec![]
            }
            Intrinsic::CompilerWrite => {
                // (ptr, count, to_stderr): write(2) on fd 1 or 2.
                let (p, n) = (self.get_i64(args[0])?, self.get_i64(args[1])?);
                let (to_err, t) = self.get(args[2])?;
                let f = &mut self.f;
                let zero = f.konst(t, 0);
                let to_err = f.cmp(jai::Cmp::Ne, t, to_err, zero);
                let (two, one) = (f.konst(Ty::I32, 2), f.konst(Ty::I32, 1));
                let fd = f.select(Ty::I32, to_err, two, one);

                f.call_c("write", &[fd, p, n], Some(Ty::I64));
                vec![]
            }
            Intrinsic::Sqrt | Intrinsic::Fabs => {
                let (x, t) = self.get(args[0])?;
                let op = if op == Intrinsic::Sqrt {
                    jai::Un::Sqrt
                } else {
                    jai::Un::FAbs
                };

                vec![(self.f.un(op, t, x), t)]
            }
            Intrinsic::Floor
            | Intrinsic::Ceil
            | Intrinsic::Trunc
            | Intrinsic::Sin
            | Intrinsic::Cos
            | Intrinsic::Round => {
                let (x, t) = self.get(args[0])?;
                let name = match op {
                    Intrinsic::Floor => "floor",
                    Intrinsic::Ceil => "ceil",
                    Intrinsic::Trunc => "trunc",
                    Intrinsic::Sin => "sin",
                    Intrinsic::Cos => "cos",
                    _ => "round",
                };

                vec![(self.libm(name, &[x], t)?, t)]
            }
            Intrinsic::Fma => self.fma(args)?,
            Intrinsic::Popcount | Intrinsic::Ctlz | Intrinsic::Cttz | Intrinsic::Bswap => {
                let (x, t) = self.get(args[0])?;
                let op = match op {
                    Intrinsic::Popcount => jai::Un::PopCnt,
                    Intrinsic::Ctlz => jai::Un::Ctlz,
                    Intrinsic::Cttz => jai::Un::Cttz,
                    _ => jai::Un::BSwap,
                };

                vec![(self.f.un(op, t, x), t)]
            }
            Intrinsic::MulWide => self.mul_wide(args)?,
            Intrinsic::SAddOverflow
            | Intrinsic::UAddOverflow
            | Intrinsic::SSubOverflow
            | Intrinsic::USubOverflow
            | Intrinsic::SMulOverflow
            | Intrinsic::UMulOverflow => {
                let (x, t) = self.get(args[0])?;
                let (y, ty_y) = self.get(args[1])?;
                let y = self.f.coerce(y, ty_y, t);
                let sub = match op {
                    Intrinsic::SAddOverflow => jai::Overflow::SAdd,
                    Intrinsic::UAddOverflow => jai::Overflow::UAdd,
                    Intrinsic::SSubOverflow => jai::Overflow::SSub,
                    Intrinsic::USubOverflow => jai::Overflow::USub,
                    Intrinsic::SMulOverflow => jai::Overflow::SMul,
                    _ => jai::Overflow::UMul,
                };
                let value = self.f.new_val(t);
                let flag = self.f.new_val(Ty::I8);

                self.f
                    .inst(Op::Overflow, sub as u8, t, &[x, y], &[value, flag]);
                vec![(flag, Ty::I8)]
            }
            Intrinsic::CpuId => {
                self.call_code_out("jaic.cpuid", &machine_code::X64_CPUID, args, 4)?
            }
            Intrinsic::X86Xgetbv => {
                self.call_code_out("jaic.xgetbv", &machine_code::X64_XGETBV, args, 2)?
            }
            Intrinsic::CycleCounter
            | Intrinsic::X86Timestamp {
                aux: false,
            } => {
                let cycles =
                    self.call_code("jaic.cycles", &machine_code::X64_CYCLES, &[], Some(Ty::I64));

                vec![(cycles.expect("a result"), Ty::I64)]
            }
            op @ (Intrinsic::X86Timestamp {
                aux: true,
            }
            | Intrinsic::X86Random {
                ..
            }
            | Intrinsic::X86Fence(_)
            | Intrinsic::X86Prefetch(_)
            | Intrinsic::X86Sha(_)
            | Intrinsic::ArmSha(_)
            | Intrinsic::Pause
            | Intrinsic::X86Pause
            | Intrinsic::Syscall
            | Intrinsic::FiberSwitch
            | Intrinsic::FiberInit) => self.machine(op, args)?,
            Intrinsic::SignMask(width) => {
                // pmovmskb as integer arithmetic: per 8 bytes, the top bits masked out and
                // multiplied together into the top byte.
                let src = self.get_i64(args[0])?;
                let f = &mut self.f;
                let mut mask = f.konst(Ty::I64, 0);

                for k in 0..u64::from(width) / 8 {
                    let p = f.offset(src, 8 * k);
                    let word = f.load(Ty::I64, p);
                    let high = f.konst(Ty::I64, 0x8080_8080_8080_8080);
                    let tops = f.bin(jai::Bin::And, Ty::I64, word, high);
                    let gather = f.konst(Ty::I64, 0x0002_0408_1020_4081);
                    let bits = f.bin(jai::Bin::Mul, Ty::I64, tops, gather);
                    let shift = f.konst(Ty::I64, 56);
                    let bits = f.bin(jai::Bin::LShr, Ty::I64, bits, shift);
                    let at = f.konst(Ty::I64, 8 * k);
                    let bits = f.bin(jai::Bin::Shl, Ty::I64, bits, at);

                    mask = f.bin(jai::Bin::Or, Ty::I64, mask, bits);
                }

                vec![(mask, Ty::I64)]
            }
            Intrinsic::WideInt(op, signed) => self.wide_int(op, signed, args)?,
            Intrinsic::Wide(op, ir::WideFloat::X87) if op != ir::WideOp::ToF16 => {
                self.x87(op, args)?
            }
            Intrinsic::ByteLookup(width) => {
                // pshufb one byte at a time (baseline x86-64 has no SSSE3); every 16-byte block
                // of the indices looks up the one table.
                let (dst, table, indices) = (
                    self.get_i64(args[0])?,
                    self.get_i64(args[1])?,
                    self.get_i64(args[2])?,
                );
                let f = &mut self.f;

                for k in 0..u64::from(width) {
                    let at = f.offset(indices, k);
                    let index = f.load(Ty::I8, at);
                    let index = f.conv(jai::Conv::ZExt, Ty::I8, Ty::I64, index);
                    let fifteen = f.konst(Ty::I64, 15);
                    let low = f.bin(jai::Bin::And, Ty::I64, index, fifteen);
                    let entry = f.bin(jai::Bin::Add, Ty::I64, table, low);
                    let found = f.load(Ty::I8, entry);
                    let sixteen = f.konst(Ty::I64, 16);
                    let inside = f.cmp(jai::Cmp::ULt, Ty::I64, index, sixteen);
                    let zero = f.konst(Ty::I8, 0);
                    let out = f.select(Ty::I8, inside, found, zero);
                    let to = f.offset(dst, k);

                    f.store(Ty::I8, to, out);
                }

                vec![]
            }
            // Unoptimized code folds nothing, so the value is already opaque.
            Intrinsic::BlackBox => vec![self.get(args[0])?],
            Intrinsic::BlackBoxMemory | Intrinsic::FiberFree => vec![],
            Intrinsic::IsCompileTime => {
                let t = ty(want.first().copied().unwrap_or(ir::Ty::I8))?;
                vec![(self.f.konst(t, 0), t)]
            }
            _ => return Err(unsupported(format!("the intrinsic {op:?} yet"))),
        };

        Ok((flow, out))
    }

    /// The atomic intrinsics, on the integer class as wide as the memory.
    fn atomic(&mut self, op: Intrinsic, args: &[Val], want: &[ir::Ty]) -> R<Vec<(u32, Ty)>> {
        Ok(match op {
            Intrinsic::AtomicLoad(_) => {
                let t = ty(*want.first().ok_or("an atomic load has no result")?)?;
                let int = atomic_int(t.bits())?;
                let p = self.get_i64(args[0])?;
                let v = self.f.new_val(int);

                self.f.inst(Op::AtomicLoad, 0, int, &[p], &[v]);
                vec![(self.f.coerce(v, int, t), t)]
            }
            Intrinsic::AtomicStore(order) => {
                let p = self.get_i64(args[0])?;
                let (v, have) = self.get(args[1])?;
                let int = match args.get(2).and_then(|w| self.consts[w.0 as usize]) {
                    Some(bytes) => atomic_int(bytes as u32 * 8)?,
                    None => atomic_int(have.bits())?,
                };
                let v = self.f.coerce(v, have, int);
                let seq_cst = u8::from(order == ir::ORDER_SEQ_CST);

                self.f.inst(Op::AtomicStore, seq_cst, int, &[p, v], &[]);
                vec![]
            }
            Intrinsic::AtomicRmw(rmw, _) => {
                let t = ty(*want.first().ok_or("an atomic operation has no result")?)?;
                let int = atomic_int(t.bits())?;
                let p = self.get_i64(args[0])?;
                let (v, have) = self.get(args[1])?;
                let v = self.f.coerce(v, have, int);
                let previous = self.f.new_val(int);
                let sub = match rmw {
                    ir::AtomicOp::Xchg => jai::Atomic::Xchg,
                    ir::AtomicOp::Add => jai::Atomic::Add,
                    ir::AtomicOp::Sub => jai::Atomic::Sub,
                    ir::AtomicOp::And => jai::Atomic::And,
                    ir::AtomicOp::Or => jai::Atomic::Or,
                    ir::AtomicOp::Xor => jai::Atomic::Xor,
                };

                self.f
                    .inst(Op::AtomicRmw, sub as u8, int, &[p, v], &[previous]);
                vec![(self.f.coerce(previous, int, t), t)]
            }
            Intrinsic::AtomicCas(..) | Intrinsic::CompareAndSwap => {
                let p = self.get_i64(args[0])?;
                let (old, have_old) = self.get(args[1])?;
                let (new, have_new) = self.get(args[2])?;
                // `CompareAndSwap` is as wide as its operands.
                let t = match op {
                    Intrinsic::CompareAndSwap => have_old,
                    _ => ty(*want.get(1).ok_or("a compare-exchange has no value")?)?,
                };
                let int = atomic_int(t.bits())?;
                let old = self.f.coerce(old, have_old, int);
                let new = self.f.coerce(new, have_new, int);
                let previous = self.f.new_val(int);
                let swapped = self.f.new_val(Ty::I8);

                self.f
                    .inst(Op::CmpXchg, 0, int, &[p, old, new], &[previous, swapped]);
                vec![(swapped, Ty::I8), (self.f.coerce(previous, int, t), t)]
            }
            _ => unreachable!("dispatched only for the atomic intrinsics"),
        })
    }

    /// A call to `#intrinsic "llvm.<name>"`: the operation it names (`None`: one this backend
    /// does not lower).
    pub(super) fn llvm_intrinsic(
        &mut self,
        name: &str,
        op: Option<LlvmIntrinsic>,
        results: &[Val],
        args: &[Val],
    ) -> R<Flow> {
        let Some(op) = op else {
            return Err(unsupported(format!("the intrinsic `llvm.{name}`")));
        };

        if op == LlvmIntrinsic::Trap {
            return Ok(Flow::Stop);
        }

        let out = if op == LlvmIntrinsic::DebugTrap {
            self.f.inst(Op::DebugTrap, 0, Ty::I64, &[], &[]);
            None
        } else {
            let &x = args
                .first()
                .ok_or_else(|| format!("`llvm.{name}` takes an argument"))?;
            let (x, t) = self.get(x)?;

            Some(match op {
                LlvmIntrinsic::Sqrt => (self.f.un(jai::Un::Sqrt, t, x), t),
                LlvmIntrinsic::FAbs => (self.f.un(jai::Un::FAbs, t, x), t),
                LlvmIntrinsic::Floor => (self.libm("floor", &[x], t)?, t),
                LlvmIntrinsic::Ceil => (self.libm("ceil", &[x], t)?, t),
                LlvmIntrinsic::Trunc => (self.libm("trunc", &[x], t)?, t),
                LlvmIntrinsic::Nearest => (self.libm("nearbyint", &[x], t)?, t),
                LlvmIntrinsic::CtPop => (self.f.un(jai::Un::PopCnt, t, x), t),
                LlvmIntrinsic::ByteSwap => (self.f.un(jai::Un::BSwap, t, x), t),
                LlvmIntrinsic::BitReverse => {
                    return Err(unsupported("the intrinsic `llvm.bitreverse`"));
                }
                LlvmIntrinsic::Trap | LlvmIntrinsic::DebugTrap => {
                    unreachable!("handled above")
                }
            })
        };

        if let (Some(&r), Some((v, t))) = (results.first(), out) {
            self.set(r, v, t);
        }

        Ok(Flow::Next)
    }
}

/// The integer class an atomic access of `bits` works on.
fn atomic_int(bits: u32) -> R<Ty> {
    match bits {
        8 | 16 | 32 | 64 => Ok(int_of(bits)),
        _ => Err(format!("an atomic access of {bits} bits").into()),
    }
}
