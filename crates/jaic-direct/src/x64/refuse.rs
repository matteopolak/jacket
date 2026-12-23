//! What the x86-64 lowering leaves out, with the reason.
use jaic::ir::{Func, Inst, Intrinsic, WideIntArith, WideIntOp};
use jaic::target::{Target, TargetCpu, TargetOs};

use crate::check::{Refusal, Rule};


/// Why `inst` is not compiled, if it is not.
#[inline]
pub(super) fn inst(_func: &Func, inst: &Inst, target: Target) -> Option<Refusal> {
    let Inst::Intrinsic(call) = inst else {
        return None;
    };
    let why = match call.op {
        Intrinsic::WideInt(op, _)
            if !matches!(target.os, TargetOs::Linux | TargetOs::MacOS) && needs_routine(op) =>
        {
            "128-bit division and float conversions without `Runtime_Support`, on a target \
             whose toolchain has no runtime routines for them"
        }
        _ => return None,
    };

    Some(Refusal::new(
        Rule::WideInt,
        format!("{} ({why})", crate::check::inst_name(inst)),
    ))
}

/// The 128-bit operations that call routines of the C compiler's runtime library. Where the
/// toolchain lacks them (Windows, Android), sema calls `Runtime_Support`'s soft procedures
/// instead (`jaic::sema::wide`), so only a build without `Runtime_Support` gets here.
fn needs_routine(op: WideIntOp) -> bool {
    matches!(
        op,
        WideIntOp::Arith(WideIntArith::Div | WideIntArith::Rem)
            | WideIntOp::FromF64
            | WideIntOp::FromF32
            | WideIntOp::ToF64
            | WideIntOp::ToF32
    )
}

/// Why `func` as a whole is not compiled, if it is not.
pub(super) fn func(func: &Func, target: Target) -> Option<Refusal> {
    if target.cpu != TargetCpu::X64 {
        return Some(Refusal::fault("this target's calling convention"));
    }

    // Frame offsets are 32 bits; half their range is left for spills and outgoing arguments.
    (func.slots.iter().map(|s| s.size).sum::<u64>() >= 1 << 30)
        .then(|| Refusal::new(Rule::FrameSize, "a stack frame of 1 GiB or more on x86-64"))
}
