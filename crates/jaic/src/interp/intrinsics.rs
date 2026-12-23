//! Compiler intrinsics and wide-float operations.
use super::rets::Rets;
use super::trap::null_access;
use super::{Interp, Res, host_insts, native};
use crate::ir::{self, CmpOp, Ty};

/// Whether `Interp::wide_int_fast` does the operation: everything but the conversions from and to floats.
pub(super) fn wide_int_is_fast(op: ir::WideIntOp) -> bool {
    !matches!(
        op,
        ir::WideIntOp::FromF64
            | ir::WideIntOp::FromF32
            | ir::WideIntOp::ToF64
            | ir::WideIntOp::ToF32
    )
}

impl Interp {
    pub(super) fn intrinsic(
        &mut self,
        op: ir::Intrinsic,
        a: &[u64],
        result_type: Option<Ty>,
    ) -> Res<Rets> {
        use ir::Intrinsic as I;
        let unary_float = |value: u64, narrow: fn(f32) -> f32, wide: fn(f64) -> f64| {
            if result_type == Some(Ty::F32) {
                narrow(f32::from_bits(value as u32)).to_bits() as u64
            } else {
                wide(f64::from_bits(value)).to_bits()
            }
        };

        Ok(match op {
            I::Memcpy | I::Memset | I::Memcmp | I::VolatileLoad | I::VolatileStore => {
                self.memory_intrinsic(op, a)?
            }
            I::CompareAndSwap
            | I::AtomicLoad(_)
            | I::AtomicStore(_)
            | I::AtomicRmw(..)
            | I::AtomicCas(..) => {
                let result = self.atomic_access(op, a)?;

                // Poll after the indivisible operation, so waiting cooperative
                // threads can make progress without weakening native atomicity.
                if self.multi && self.host.cooperative_threads() {
                    self.inline_poll();
                }

                result
            }
            I::DebugBreak => return self.trap("debug_break() was called"),
            I::Trap => {
                let reason = a.first().copied().and_then(ir::CheckReason::from_raw);
                return self.check_trap(reason, 0, 0);
            }
            I::BoundsCheck => {
                let (index, count) = (a[0] as i64, a[1] as i64);

                if index < 0 || index >= count {
                    return self.check_trap(ir::CheckReason::Bounds, a[0], a[1]);
                }

                Rets::default()
            }
            // Needs the program for its location: `step` handles it.
            I::CheckFailed => unreachable!("CheckFailed is handled by `step`"),
            I::FiberInit | I::FiberSwitch | I::FiberFree => {
                unreachable!("fibers are handled by `step`")
            }
            I::CompilerWrite => {
                let bytes = self.fetch(a[0], a[1] as usize)?;

                self.effects += 1;
                self.host.write(&bytes, a.get(2).is_some_and(|&v| v != 0));
                Rets::default()
            }
            I::Sqrt => Rets::one(unary_float(a[0], f32::sqrt, f64::sqrt)),
            I::Sin => Rets::one(unary_float(a[0], f32::sin, f64::sin)),
            I::Cos => Rets::one(unary_float(a[0], f32::cos, f64::cos)),
            I::Floor => Rets::one(unary_float(a[0], f32::floor, f64::floor)),
            I::Ceil => Rets::one(unary_float(a[0], f32::ceil, f64::ceil)),
            I::Round => Rets::one(unary_float(a[0], f32::round, f64::round)),
            I::Trunc => Rets::one(unary_float(a[0], f32::trunc, f64::trunc)),
            I::Fabs => Rets::one(unary_float(a[0], f32::abs, f64::abs)),
            I::Fma => Rets::one(if result_type == Some(Ty::F32) {
                f32::from_bits(a[0] as u32)
                    .mul_add(f32::from_bits(a[1] as u32), f32::from_bits(a[2] as u32))
                    .to_bits() as u64
            } else {
                f64::from_bits(a[0])
                    .mul_add(f64::from_bits(a[1]), f64::from_bits(a[2]))
                    .to_bits()
            }),
            // The instruction is native-code only: the caller computes it with ordinary operations.
            I::X86Sha(..) | I::ArmSha(_) => Rets::one(0),
            I::X86Inst(op, ty) => self.x86_inst(op, ty, a)?,
            I::ReturnAddress => Rets::one(0),
            I::CycleCounter => {
                self.effects += 1;
                Rets::one(host_insts::cycle_counter()?)
            }
            I::X86Timestamp {
                ..
            }
            | I::X86Random {
                ..
            }
            | I::X86Xgetbv
            | I::X86Fence(_)
            | I::X86Pause
            | I::X86Prefetch(_) => {
                self.effects += 1;
                let results = host_insts::execute(op, a)?;

                if op == I::X86Pause && self.multi && self.host.cooperative_threads() {
                    self.inline_poll();
                }

                results
            }
            I::CpuId => {
                self.effects += 1;
                #[cfg(target_arch = "x86_64")]
                {
                    // CPUID is mandatory on x86-64; the standard wrapper preserves ABI registers.
                    let info = std::arch::x86_64::__cpuid_count(a[0] as u32, a[1] as u32);

                    Rets::collect(
                        [info.eax, info.ebx, info.ecx, info.edx]
                            .into_iter()
                            .map(u64::from),
                    )
                }

                #[cfg(not(target_arch = "x86_64"))]
                return self.trap("CPUID execution requires an x86-64 interpreter host");
            }
            I::Syscall => {
                // The sandbox makes only system calls that map or release memory; any other
                // gets EPERM.
                let sandboxed = !self.host.native_linking();
                let ret = if sandboxed && !native::memory_only_syscall(a) {
                    None
                } else {
                    native::syscall(a)
                };

                match ret {
                    Some(ret) => Rets::one(ret as u64),
                    None if sandboxed => Rets::one(-1i64 as u64),
                    None => {
                        return self.trap(
                            "a `syscall` runs only on a Linux x86-64 host (compile-time execution here cannot make system calls)",
                        );
                    }
                }
            }
            I::BlackBox => Rets::one(a[0]),
            I::BlackBoxMemory => Rets::default(),
            I::Pause => {
                std::hint::spin_loop();

                if self.multi && self.host.cooperative_threads() {
                    self.inline_poll();
                }

                Rets::default()
            }
            I::Popcount => Rets::one(a[0].count_ones() as u64),
            I::Ctlz => {
                let bits = a[1] as u32;
                let lead = if a[0] == 0 {
                    64
                } else {
                    a[0].leading_zeros()
                };

                Rets::one((lead - (64 - bits)) as u64)
            }
            I::Cttz => Rets::one((a[0].trailing_zeros()).min(a[1] as u32) as u64),
            I::Bswap => Rets::one(a[0].swap_bytes() >> (64 - a[1] as u32)),
            I::IsCompileTime => Rets::one(self.compile_time as u64),
            I::DynamicSpecialize(site) => match self.specialized.take() {
                Some(ty) => Rets::one(ty),
                None => return self.request_specialization(site, a[0]),
            },
            I::SAddOverflow | I::SSubOverflow | I::SMulOverflow => {
                let bits = (a[2] as u32 * 8).min(64);
                let wide = |v: u64| ((v as i128) << (128 - bits)) >> (128 - bits);
                let (x, y) = (wide(a[0]), wide(a[1]));
                let r = match op {
                    I::SAddOverflow => x + y,
                    I::SSubOverflow => x - y,
                    _ => x * y,
                };
                let limit = 1i128 << (bits - 1);

                Rets::one((r < -limit || r >= limit) as u64)
            }
            I::MulWide => {
                let product = a[0] as u128 * a[1] as u128;

                Rets::from(vec![(product >> 64) as u64, product as u64])
            }
            I::UAddOverflow | I::USubOverflow | I::UMulOverflow => {
                let bits = (a[2] as u32 * 8).min(64);
                let keep = if bits == 64 {
                    u64::MAX
                } else {
                    (1u64 << bits) - 1
                };
                // Two 64-bit operands multiply to at most 128 bits, which `u128` holds exactly.
                let (x, y) = ((a[0] & keep) as u128, (a[1] & keep) as u128);
                let over = match op {
                    I::UAddOverflow => x + y > keep as u128,
                    I::USubOverflow => x < y,
                    _ => x * y > keep as u128,
                };

                Rets::one(over as u64)
            }
            I::Wide(op, fmt) => self.wide(op, fmt, a)?.into(),
            I::WideInt(op, signed) => self.wide_int(op, signed, a)?.into(),
            I::ByteLookup(width) => {
                let table = self.fetch(a[1], 16)?;
                let indices = self.fetch(a[2], width as usize)?;
                let out: Vec<u8> = indices
                    .iter()
                    .map(|&i| {
                        if i < 16 {
                            table[i as usize]
                        } else {
                            0
                        }
                    })
                    .collect();

                self.put(a[0], &out)?;
                Rets::default()
            }
            I::StringCompare(ctl, explicit) => {
                let mut x = [0u8; 16];
                let mut y = [0u8; 16];

                x.copy_from_slice(&self.fetch(a[0], 16)?);
                y.copy_from_slice(&self.fetch(a[1], 16)?);
                let r = ir::string_compare(ctl, explicit, &x, &y, a[2] as i32, a[3] as i32);
                Rets::from(vec![r.result as u64, r.b_ends as u64, r.a_ends as u64])
            }
            I::SignMask(width) => {
                // The bytes are read as a vector load reads them (`read_lanes`): a probe of
                // each page made this the most expensive step of a search.
                let mut bytes = [0u8; 64];
                let bytes = &mut bytes[..usize::from(width)];

                self.read_lanes(a[0], bytes)?;

                let mask = bytes
                    .iter()
                    .enumerate()
                    .fold(0u64, |mask, (i, b)| mask | u64::from(b >> 7) << i);

                Rets::one(mask)
            }
        })
    }

    /// `memcpy`, `memset`, `memcmp` and the volatile accesses: the intrinsics that read or write
    /// program memory through the program's own pointers.
    fn memory_intrinsic(&mut self, op: ir::Intrinsic, a: &[u64]) -> Res<Rets> {
        use ir::Intrinsic as I;
        Ok(match op {
            I::Memcpy => {
                if a[2] > 0 {
                    if a[0] < 4096 || a[1] < 4096 {
                        return self.null_trap("memcpy through a null pointer");
                    }

                    let Ok(len) = usize::try_from(a[2]) else {
                        return self.trap("memcpy length exceeds the host address space");
                    };

                    self.check_writable(a[0], len)?;

                    if self.near_note(a[1], a[2]) {
                        self.note_read(a[1], a[2]);
                    }

                    self.charge_bytes(a[2])?;
                    // Like a load or store, a copy goes through the program's pointers directly,
                    // so a bad one faults as it would natively.
                    self.memory()
                        .copy(self.host_addr(a[0]), self.host_addr(a[1]), len);
                }

                Rets::default()
            }
            I::Memset => {
                if a[2] > 0 {
                    if a[0] < 4096 {
                        return self.null_trap("memset through a null pointer");
                    }

                    let Ok(len) = usize::try_from(a[2]) else {
                        return self.trap("memset length exceeds the host address space");
                    };

                    self.check_writable(a[0], len)?;
                    self.charge_bytes(a[2])?;
                    self.memory().fill(self.host_addr(a[0]), a[1] as u8, len);
                }

                Rets::default()
            }
            I::Memcmp => {
                let Ok(n) = usize::try_from(a[2]) else {
                    return self.trap("memcmp length exceeds the host address space");
                };
                // An empty comparison may pass null pointers, which a slice must not hold.
                let r: i16 = if n == 0 {
                    0
                } else {
                    if a[0] < 4096 || a[1] < 4096 {
                        return self.null_trap("memcmp through a null pointer");
                    }

                    if n > isize::MAX as usize {
                        return self.trap("memcmp length exceeds the host address space");
                    }

                    let ordering =
                        self.memory()
                            .compare(self.host_addr(a[0]), self.host_addr(a[1]), n);

                    // Equal bytes are a read of a note among them; a difference means the code
                    // was after something else.
                    if ordering.is_eq() {
                        for at in [a[0], a[1]] {
                            if self.near_note(at, a[2]) {
                                self.note_read(at, a[2]);
                            }
                        }
                    }

                    match ordering {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    }
                };

                Rets::one(r as u16 as u64)
            }
            // Compile-time code reads and writes ordinary memory; an address that is not the
            // program's (a device register) traps, because there is no device to answer.
            I::VolatileLoad => {
                let width = a[1] as usize;
                let bytes = self.fetch(a[0], width)?;

                Rets::one(self.layout.read_uint(&bytes))
            }
            I::VolatileStore => {
                let width = a[2] as usize;
                let mut bytes = [0u8; 8];

                self.layout.write_uint(&mut bytes[..width], a[1]);
                self.put(a[0], &bytes[..width])?;
                Rets::default()
            }
            _ => unreachable!("not a memory intrinsic"),
        })
    }

    /// `long double` operations in software (`crate::wide_float`), whatever the host.
    fn wide(&mut self, op: ir::WideOp, fmt: ir::WideFloat, a: &[u64]) -> Res<Vec<u64>> {
        use ir::WideOp as W;

        use crate::wide_float as w;
        // A `float16` takes 2 bytes of memory; the others 16. Memory holds them in the
        // target's byte order, `wide_float` in little-endian order.
        let size = fmt.size();
        let big = self.layout.endian == crate::layout::Endian::Big;
        let value = |s: &Self, addr: u64| -> Res<w::Bytes> {
            if addr < 4096 {
                return s.null_trap(null_access("read", addr));
            }

            let mut out = [0u8; 16];

            out[..size].copy_from_slice(&s.fetch(addr, size)?);

            if big {
                out[..size].reverse();
            }

            Ok(out)
        };
        let put_as = |s: &mut Self, addr: u64, mut v: w::Bytes, size: usize| -> Res<Vec<u64>> {
            if addr < 4096 {
                return s.null_trap(null_access("write", addr));
            }

            if big {
                v[..size].reverse();
            }

            if !s.write(addr, &v[..size]) {
                return Err(super::Trap::unwritable(addr, size).at(s.loc));
            }

            Ok(Vec::new())
        };
        let put = |s: &mut Self, addr: u64, v: w::Bytes| put_as(s, addr, v, size);

        match op {
            W::Arith(kind) => {
                let r = w::arith(fmt, kind, &value(self, a[1])?, &value(self, a[2])?);
                put(self, a[0], r)
            }
            W::Neg => {
                let r = w::neg(fmt, &value(self, a[1])?);
                put(self, a[0], r)
            }
            W::Cmp(cmp) => {
                use std::cmp::Ordering as O;
                let order = w::compare(fmt, &value(self, a[0])?, &value(self, a[1])?);
                let yes = match (cmp, order) {
                    (CmpOp::FNe, None) => true,
                    (_, None) => false,
                    (CmpOp::FEq, Some(o)) => o == O::Equal,
                    (CmpOp::FNe, Some(o)) => o != O::Equal,
                    (CmpOp::FLt, Some(o)) => o == O::Less,
                    (CmpOp::FLe, Some(o)) => o != O::Greater,
                    (CmpOp::FGt, Some(o)) => o == O::Greater,
                    (CmpOp::FGe, Some(o)) => o != O::Less,
                    _ => return self.trap("invalid long double comparison"),
                };

                Ok(vec![yes as u64])
            }
            W::FromF64 => put(self, a[0], w::from_f64(fmt, f64::from_bits(a[1]))),
            W::FromF32 => put(self, a[0], w::from_f32(fmt, f32::from_bits(a[1] as u32))),
            W::FromS64 => put(self, a[0], w::from_i64(fmt, a[1] as i64)),
            W::FromU64 => put(self, a[0], w::from_u64(fmt, a[1])),
            W::ToF64 => Ok(vec![w::to_f64(fmt, &value(self, a[0])?).to_bits()]),
            W::ToF32 => Ok(vec![w::to_f32(fmt, &value(self, a[0])?).to_bits() as u64]),
            W::ToS64 => Ok(vec![w::to_i64(fmt, &value(self, a[0])?) as u64]),
            W::ToU64 => Ok(vec![w::to_u64(fmt, &value(self, a[0])?)]),
            W::FromS128 => {
                let v = self.wide_word(a[1])? as i128;
                put(self, a[0], w::from_i128(fmt, v))
            }
            W::FromU128 => {
                let v = self.wide_word(a[1])?;
                put(self, a[0], w::from_u128(fmt, v))
            }
            W::ToS128 => {
                let v = w::to_i128(fmt, &value(self, a[1])?) as u128;
                self.put_wide_word(a[0], v)
            }
            W::ToU128 => {
                let v = w::to_u128(fmt, &value(self, a[1])?);
                self.put_wide_word(a[0], v)
            }
            W::ToF16 => {
                let v = w::convert(fmt, ir::WideFloat::Binary16, &value(self, a[1])?);
                put_as(self, a[0], v, 2)
            }
        }
    }

    /// The `s128` or `u128` at `addr`, in the target's byte order.
    fn wide_word(&self, addr: u64) -> Res<u128> {
        if addr < 4096 {
            return self.null_trap(null_access("read", addr));
        }

        let mut bytes = [0u8; 16];

        bytes.copy_from_slice(&self.fetch(addr, 16)?);
        Ok(crate::int128::from_bytes(
            bytes,
            self.layout.endian == crate::layout::Endian::Big,
        ))
    }

    /// Store `v` as the `s128` or `u128` at `addr`.
    fn put_wide_word(&mut self, addr: u64, v: u128) -> Res<Vec<u64>> {
        if addr < 4096 {
            return self.null_trap(null_access("write", addr));
        }

        let bytes = crate::int128::to_bytes(v, self.layout.endian == crate::layout::Endian::Big);

        if !self.write(addr, &bytes) {
            return Err(super::Trap::unwritable(addr, 16).at(self.loc));
        }

        Ok(Vec::new())
    }

    /// `wide_int` for the operations `wide_int_is_fast` names, on a target that keeps its numbers in the host's
    /// byte order: the operands are read and written as two 64-bit words, with no list of results. The value of
    /// a comparison, an overflow test or a narrowing is the result, and `0` when there is none.
    pub(super) fn wide_int_fast(
        &mut self,
        op: ir::WideIntOp,
        signed: bool,
        a: [u64; 3],
    ) -> Res<u64> {
        use ir::WideIntOp as W;

        use crate::int128 as i;

        if self.swap_bytes || self.layout.endian == crate::layout::Endian::Big {
            return Ok(self.wide_int(op, signed, &a)?.first().copied().unwrap_or(0));
        }

        match op {
            W::Arith(kind) => {
                let (x, y) = (self.read_wide(a[1])?, self.read_wide(a[2])?);
                let Some(r) = i::arith(kind, signed, x, y) else {
                    return self
                        .check_trap(ir::CheckReason::DivideByZero, 0, 0)
                        .map(|()| 0);
                };

                self.write_wide(a[0], r)?;
            }
            W::Shl => self.write_wide(a[0], i::shl(self.read_wide(a[1])?, a[2]))?,
            W::Shr => self.write_wide(a[0], i::shr(signed, self.read_wide(a[1])?, a[2]))?,
            W::Neg => self.write_wide(a[0], self.read_wide(a[1])?.wrapping_neg())?,
            W::Not => self.write_wide(a[0], !self.read_wide(a[1])?)?,
            W::Cmp(cmp) => {
                use std::cmp::Ordering as O;
                let order = i::compare(signed, self.read_wide(a[0])?, self.read_wide(a[1])?);
                let yes = match cmp {
                    CmpOp::Eq => order == O::Equal,
                    CmpOp::Ne => order != O::Equal,
                    CmpOp::SLt | CmpOp::ULt => order == O::Less,
                    CmpOp::SLe | CmpOp::ULe => order != O::Greater,
                    CmpOp::SGt | CmpOp::UGt => order == O::Greater,
                    CmpOp::SGe | CmpOp::UGe => order != O::Less,
                    _ => return self.trap("invalid 128-bit integer comparison"),
                };

                return Ok(u64::from(yes));
            }
            W::Overflows(kind) => {
                return Ok(u64::from(i::overflows(
                    kind,
                    signed,
                    self.read_wide(a[0])?,
                    self.read_wide(a[1])?,
                )));
            }
            W::FromS64 => self.write_wide(a[0], a[1] as i64 as i128 as u128)?,
            W::FromU64 => self.write_wide(a[0], u128::from(a[1]))?,
            W::ToI64 => return Ok(self.read_wide(a[0])? as u64),
            _ => unreachable!("`wide_int_is_fast` rules the other operations out"),
        }

        Ok(0)
    }

    /// The `s128` or `u128` at `addr` on a target with the host's byte order, as two words.
    fn read_wide(&self, addr: u64) -> Res<u128> {
        Ok(u128::from(self.load(Ty::I64, addr)?) | u128::from(self.load(Ty::I64, addr + 8)?) << 64)
    }

    fn write_wide(&self, addr: u64, v: u128) -> Res<()> {
        self.store(Ty::I64, addr, v as u64)?;
        self.store(Ty::I64, addr + 8, (v >> 64) as u64)
    }

    /// `s128` and `u128` operations (`crate::int128`), whatever the host.
    fn wide_int(&mut self, op: ir::WideIntOp, signed: bool, a: &[u64]) -> Res<Vec<u64>> {
        use ir::WideIntOp as W;

        use crate::int128 as i;

        match op {
            W::Arith(kind) => {
                let (x, y) = (self.wide_word(a[1])?, self.wide_word(a[2])?);
                let Some(r) = i::arith(kind, signed, x, y) else {
                    return self.check_trap(ir::CheckReason::DivideByZero, 0, 0);
                };

                self.put_wide_word(a[0], r)
            }
            W::Shl => {
                let x = self.wide_word(a[1])?;
                self.put_wide_word(a[0], i::shl(x, a[2]))
            }
            W::Shr => {
                let x = self.wide_word(a[1])?;
                self.put_wide_word(a[0], i::shr(signed, x, a[2]))
            }
            W::Neg => {
                let x = self.wide_word(a[1])?;
                self.put_wide_word(a[0], x.wrapping_neg())
            }
            W::Not => {
                let x = self.wide_word(a[1])?;
                self.put_wide_word(a[0], !x)
            }
            W::Cmp(cmp) => {
                use std::cmp::Ordering as O;
                let order = i::compare(signed, self.wide_word(a[0])?, self.wide_word(a[1])?);
                let yes = match cmp {
                    CmpOp::Eq => order == O::Equal,
                    CmpOp::Ne => order != O::Equal,
                    CmpOp::SLt | CmpOp::ULt => order == O::Less,
                    CmpOp::SLe | CmpOp::ULe => order != O::Greater,
                    CmpOp::SGt | CmpOp::UGt => order == O::Greater,
                    CmpOp::SGe | CmpOp::UGe => order != O::Less,
                    _ => return self.trap("invalid 128-bit integer comparison"),
                };

                Ok(vec![yes as u64])
            }
            W::Overflows(kind) => {
                let (x, y) = (self.wide_word(a[0])?, self.wide_word(a[1])?);
                Ok(vec![i::overflows(kind, signed, x, y) as u64])
            }
            W::FromS64 => self.put_wide_word(a[0], a[1] as i64 as i128 as u128),
            W::FromU64 => self.put_wide_word(a[0], u128::from(a[1])),
            W::ToI64 => Ok(vec![self.wide_word(a[0])? as u64]),
            W::FromF64 => self.put_wide_word(a[0], i::from_f64(signed, f64::from_bits(a[1]))),
            W::FromF32 => {
                let x = f64::from(f32::from_bits(a[1] as u32));
                self.put_wide_word(a[0], i::from_f64(signed, x))
            }
            W::ToF64 => Ok(vec![i::to_f64(signed, self.wide_word(a[0])?).to_bits()]),
            W::ToF32 => Ok(vec![u64::from(
                i::to_f32(signed, self.wide_word(a[0])?).to_bits(),
            )]),
        }
    }
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use crate::ir::{Intrinsic, WideFloat, WideOp};
    use crate::target::{Target, TargetCpu, TargetOs};

    /// The interpreter keeps a float in memory in the program's byte order, as the code compiled
    /// for that target (native `fp128` and `half`, or `Runtime_Support`'s soft numbers) reads it.
    #[test]
    fn wide_floats_are_stored_in_the_programs_byte_order() {
        for (cpu, big) in [(TargetCpu::PowerPc64, true), (TargetCpu::X64, false)] {
            let layout = Target::new(TargetOs::Linux, cpu).data_layout();
            let mut interp = super::super::Interp::native(layout);
            let mut memory = [0u8; 32];
            let (quad, half) = (memory.as_mut_ptr() as u64, memory.as_mut_ptr() as u64 + 16);

            for (fmt, at) in [(WideFloat::Binary128, quad), (WideFloat::Binary16, half)] {
                interp
                    .intrinsic(
                        Intrinsic::Wide(WideOp::FromF64, fmt),
                        &[at, 1.0f64.to_bits()],
                        None,
                    )
                    .unwrap();
            }

            let back = interp
                .intrinsic(
                    Intrinsic::Wide(WideOp::ToF64, WideFloat::Binary128),
                    &[quad],
                    None,
                )
                .unwrap();
            let (mut one, mut half_one) = (vec![0u8; 14], vec![0x00, 0x3c]);

            one.extend([0xff, 0x3f]);

            if big {
                one.reverse();
                half_one.reverse();
            }

            assert_eq!(memory[..16], one[..], "{cpu:?}");
            assert_eq!(memory[16..18], half_one[..], "{cpu:?}");
            assert_eq!(back.into_vec(), [1.0f64.to_bits()], "{cpu:?}");
        }
    }

    macro_rules! check {
        ($name:ident, $t:ty, $signed:expr) => {
            fn $name(interp: &mut super::super::Interp) {
                let edges: [$t; 8] = [
                    <$t>::MIN,
                    <$t>::MIN.wrapping_add(1),
                    <$t>::MAX,
                    <$t>::MAX - 1,
                    0,
                    1,
                    <$t>::MAX / 2,
                    <$t>::MAX / 2 + 1,
                ];
                let width = std::mem::size_of::<$t>() as u64;
                let (add, sub, mul) = if $signed {
                    (
                        Intrinsic::SAddOverflow,
                        Intrinsic::SSubOverflow,
                        Intrinsic::SMulOverflow,
                    )
                } else {
                    (
                        Intrinsic::UAddOverflow,
                        Intrinsic::USubOverflow,
                        Intrinsic::UMulOverflow,
                    )
                };

                for x in edges {
                    for y in edges {
                        // A signed operand reaches the intrinsic sign-extended, as a register holds it.
                        let (ax, ay) = if $signed {
                            (x as i64 as u64, y as i64 as u64)
                        } else {
                            (x as u64, y as u64)
                        };

                        for (op, want) in [
                            (add, x.checked_add(y).is_none()),
                            (sub, x.checked_sub(y).is_none()),
                            (mul, x.checked_mul(y).is_none()),
                        ] {
                            let got = interp
                                .intrinsic(op, &[ax, ay, width], None)
                                .unwrap()
                                .into_vec();

                            assert_eq!(got, [want as u64], "{op:?} {x} {y} at {width} bytes");
                        }
                    }
                }
            }
        };
    }

    check!(check_u8, u8, false);
    check!(check_u16, u16, false);
    check!(check_u32, u32, false);
    check!(check_u64, u64, false);
    check!(check_i8, i8, true);
    check!(check_i16, i16, true);
    check!(check_i32, i32, true);
    check!(check_i64, i64, true);

    /// Each overflow intrinsic agrees with the host's checked arithmetic at every width, at the
    /// edge values: the extremes, zero and one. The product of two maximal 64-bit unsigned
    /// operands does not fit in 128 bits signed, so it must not be formed there.
    #[test]
    fn overflow_intrinsics_match_checked_arithmetic_at_the_edges() {
        let mut interp = super::super::Interp::native(Target::host().data_layout());

        check_u8(&mut interp);
        check_u16(&mut interp);
        check_u32(&mut interp);
        check_u64(&mut interp);
        check_i8(&mut interp);
        check_i16(&mut interp);
        check_i32(&mut interp);
        check_i64(&mut interp);
    }
}
