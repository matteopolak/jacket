//! x86-64 instructions with no TPDE equivalent, and fiber stacks: each is a call to a small
//! machine-code helper shared with the other backends.
use jaic::fiber;
use jaic::ir::{self, Intrinsic, Val};
use jaic_native::machine_code;
use tpde_sys::jai::{self, Ty};

use super::{Fx, R, ty};

impl Fx<'_, '_> {
    pub(super) fn machine(&mut self, op: Intrinsic, args: &[Val]) -> R<Vec<(u32, Ty)>> {
        Ok(match op {
            // No SHA extension instruction here: the caller computes it with ordinary operations.
            Intrinsic::Pause | Intrinsic::X86Pause => {
                self.call_code("jaic.pause", &machine_code::X64_PAUSE, &[], None);
                vec![]
            }
            Intrinsic::X86Sha(_) | Intrinsic::ArmSha(_) => vec![(self.f.konst(Ty::I8, 0), Ty::I8)],
            Intrinsic::X86Timestamp {
                aux: true,
            } => {
                let out = *self.helper_out.get_or_insert_with(|| self.f.slot(16, 4));
                let code = machine_code::x64_rdtscp(false);
                let stamp = self.call_code("jaic.rdtscp", &code, &[out], Some(Ty::I64));
                let aux = self.f.load(Ty::I32, out);

                vec![(stamp.expect("a result"), Ty::I64), (aux, Ty::I32)]
            }
            Intrinsic::X86Random {
                seed,
                width,
            } => {
                let t = ty(width)?;
                let bits = t.bits() as u8;
                let name = format!(
                    "jaic.{}{bits}",
                    if seed {
                        "rdseed"
                    } else {
                        "rdrand"
                    }
                );
                let out = *self.helper_out.get_or_insert_with(|| self.f.slot(16, 4));
                let code = machine_code::x64_random(seed, bits, false);
                let value = self.call_code(&name, &code, &[out], Some(t));
                let carry = self.f.load(Ty::I8, out);

                vec![(value.expect("a result"), t), (carry, Ty::I8)]
            }
            Intrinsic::X86Fence(kind) => {
                let name = match kind {
                    ir::X86Fence::Load => "jaic.lfence",
                    ir::X86Fence::Store => "jaic.sfence",
                    ir::X86Fence::Full => "jaic.mfence",
                };

                self.call_code(name, &machine_code::x64_fence(kind), &[], None);
                vec![]
            }
            Intrinsic::X86Prefetch(hint) => {
                let name = match hint {
                    ir::X86Prefetch::T0 => "jaic.prefetcht0",
                    ir::X86Prefetch::T1 => "jaic.prefetcht1",
                    ir::X86Prefetch::T2 => "jaic.prefetcht2",
                    ir::X86Prefetch::NonTemporal => "jaic.prefetchnta",
                };
                let address = self.get_i64(args[0])?;

                self.call_code(
                    name,
                    &machine_code::x64_prefetch(hint, false),
                    &[address],
                    None,
                );
                vec![]
            }
            Intrinsic::Syscall => {
                // The helper loads the number and the arguments from consecutive words.
                let words = self.f.slot(8 * args.len() as u64, 8);

                for (i, &a) in args.iter().enumerate() {
                    let word = self.get_i64(a)?;
                    let at = self.f.offset(words, 8 * i as u64);

                    self.f.store(Ty::I64, at, word);
                }

                let code = machine_code::x64_syscall(false);
                let r = self.call_code("jaic.syscall", &code, &[words], Some(Ty::I64));

                vec![(r.expect("a result"), Ty::I64)]
            }
            Intrinsic::FiberSwitch => {
                let (from, to) = (self.get_i64(args[0])?, self.get_i64(args[1])?);

                self.call_code(
                    "jaic.fiber_switch",
                    &fiber::code::X86_64_SWITCH,
                    &[from, to],
                    None,
                );
                vec![]
            }
            Intrinsic::FiberInit => {
                // The prepared stack's pointer and bounds go in the `Fiber_Context`; the first
                // switch to it enters `entry(data)`.
                let fiber_ctx = self.get_i64(args[0])?;
                let low = self.get_i64(args[1])?;
                let size = self.get_i64(args[2])?;
                let (entry, data) = (self.get_i64(args[3])?, self.get_i64(args[4])?);
                let high = self.f.bin(jai::Bin::Add, Ty::I64, low, size);
                let sp = self.call_code(
                    "jaic.fiber_prepare",
                    &fiber::code::X86_64_PREPARE,
                    &[high, entry, data],
                    Some(Ty::I64),
                );
                let at = fiber::offsets(8);

                for (offset, value) in [
                    (at.sp, sp.expect("a result")),
                    (at.stack_low, low),
                    (at.stack_high, high),
                    (at.stack_dealloc, low),
                ] {
                    let p = self.f.offset(fiber_ctx, offset);

                    self.f.store(Ty::I64, p, value);
                }

                vec![]
            }
            _ => unreachable!("not a machine-code intrinsic: {op:?}"),
        })
    }
}
