//! What an instruction means for where the lowering may write the value it defines.

use jaic::ir::{BinOp, Inst};

/// Whether `inst` reads or writes memory or has another effect a load must not move across.
pub(super) fn writes(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::Store { .. }
            | Inst::Copy { .. }
            | Inst::Vector { .. }
            | Inst::Zero { .. }
            | Inst::Call(_)
            | Inst::Intrinsic(_)
    )
}

/// Whether the value `inst` defines may be written at its use instead.
pub(super) fn deferrable(inst: &Inst) -> bool {
    match inst {
        Inst::Bin {
            op, ..
        } => !matches!(op, BinOp::SDiv | BinOp::UDiv | BinOp::SRem | BinOp::URem),
        Inst::Un {
            ..
        }
        | Inst::Cmp {
            ..
        }
        | Inst::Conv {
            ..
        }
        | Inst::PtrAdd {
            ..
        } => true,
        Inst::Load {
            ..
        } => true,
        _ => false,
    }
}

pub(super) fn remat(inst: &Inst) -> bool {
    matches!(
        inst,
        Inst::IConst { .. }
            | Inst::FConst { .. }
            | Inst::SlotAddr { .. }
            | Inst::GlobalAddr { .. }
            | Inst::FuncAddr { .. }
            | Inst::ForeignAddr { .. }
    )
}
