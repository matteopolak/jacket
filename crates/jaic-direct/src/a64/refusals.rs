//! What arm64 refuses about calls and signatures: results it has no registers for, and a callee's
//! signature, which needs the whole program.
use std::sync::atomic::{AtomicU8, Ordering};

use jaic::abi::{Arch, SigPlan};
use jaic::ir::{Callee, Inst, Program, Sig};
use jaic::target::Target;

use crate::abi::{CallPlan, RetPlan};
use crate::check::{Refusal, Rule};

/// Why arm64 cannot pass a call of signature `sig`, if it cannot.
pub fn refuses_sig(sig: &Sig, target: Target) -> Option<String> {
    let plan = plan_of(sig, target);

    // A backstop: `jaic::abi` gives arm64 no result piece without a register (x87, `V2F32`).
    if plan.ret == RetPlan::X87 {
        return Some("a result piece AAPCS64 has no register for".into());
    }

    None
}

/// Why arm64 cannot compile a function of signature `sig`, if it cannot.
pub(super) fn refuses_definition(sig: &Sig, target: Target) -> Option<String> {
    refuses_sig(sig, target)
}

/// The AAPCS64 plan of `sig` on `target`.
pub(crate) fn plan_of(sig: &Sig, target: Target) -> CallPlan {
    let arch = target.arch().unwrap_or(Arch::Aarch64);
    let layout = target.data_layout();

    crate::abi::call_conv(arch, target.is_apple()).plan(sig, &SigPlan::new(sig, arch, &layout))
}

/// Whether each callee's signature passed [`refuses_sig`], so a program's many calls of one
/// function plan its signature once: per function, then per foreign symbol (0: not asked yet, 1:
/// it passes, 2: it is refused).
pub struct Asked {
    funcs: Vec<AtomicU8>,
    foreigns: Vec<AtomicU8>,
}

impl Asked {
    /// Nothing asked yet about `program`'s callees.
    pub fn new(program: &Program) -> Self {
        Asked {
            funcs: (0..program.funcs.len()).map(|_| AtomicU8::new(0)).collect(),
            foreigns: (0..program.foreigns.len())
                .map(|_| AtomicU8::new(0))
                .collect(),
        }
    }

    /// `refuses_sig(sig, target)`, remembered in `table` at `at` when `at` is in it. The scan runs on
    /// several threads; a slot only ever goes from 0 to the answer for its own signature, so a race
    /// at worst plans a signature twice.
    fn ask(table: &[AtomicU8], at: usize, sig: &Sig, target: Target) -> Option<String> {
        let slot = table.get(at);

        if slot.is_some_and(|slot| slot.load(Ordering::Relaxed) == 1) {
            return None;
        }

        let why = refuses_sig(sig, target);

        if let Some(slot) = slot {
            slot.store(
                if why.is_some() {
                    2
                } else {
                    1
                },
                Ordering::Relaxed,
            );
        }

        why
    }
}

/// What arm64 cannot compile about a call in `program`, beyond the instruction itself: the
/// callee's signature, remembering in `asked` which callees' signatures pass.
pub fn program_refusal(
    program: &Program,
    inst: &Inst,
    target: Target,
    asked: &Asked,
) -> Option<Refusal> {
    match inst {
        Inst::Call(call) => {
            let sig = match &call.callee {
                Callee::Func(id) => program.func_sig(*id)?,
                Callee::Foreign(id) => &program.foreigns[id.0 as usize].sig,
                Callee::Indirect(_, sig) => sig,
            };

            if let Callee::Foreign(id) = &call.callee {
                let symbol = &program.foreigns[id.0 as usize].symbol;

                if symbol.starts_with("llvm.") && jaic::ir::LlvmIntrinsic::parse(symbol).is_none() {
                    return Some(Refusal::new(
                        Rule::LlvmIntrinsic,
                        format!(
                            "{} (the LLVM intrinsic `{symbol}`, which only LLVM compiles)",
                            crate::check::inst_name(inst)
                        ),
                    ));
                }
            }

            let why = match &call.callee {
                Callee::Func(id) => Asked::ask(&asked.funcs, id.0 as usize, sig, target),
                Callee::Foreign(id) => Asked::ask(&asked.foreigns, id.0 as usize, sig, target),
                Callee::Indirect(..) => refuses_sig(sig, target),
            };

            why.map(|why| Refusal::fault(format!("{} ({why})", crate::check::inst_name(inst))))
        }
        _ => None,
    }
}
