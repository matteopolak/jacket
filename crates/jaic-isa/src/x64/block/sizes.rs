//! The operand size of a line that does not write one.
use crate::x64::{Instruction, Op, Sem, XOp, sizes};

/// The size of a line that says none and has no variable to say it: 8 bytes, or what the
/// instruction takes where it takes no 8 (`stmxcsr [p]`).
pub(super) fn default_size(instruction: &'static Instruction) -> u16 {
    let taken = || {
        instruction
            .encodings()
            .flat_map(|enc| sizes(instruction.sem(), enc))
    };

    if taken().any(|&size| size == 8) {
        8
    } else {
        taken().copied().max().unwrap_or(8)
    }
}

/// The operands whose program variables set the operation's size.
pub(super) fn sizes_from(sem: Sem) -> std::ops::Range<usize> {
    match sem {
        Sem::Core(Op::Lea | Op::Shift(_) | Op::Bt(_)) | Sem::Scalar(XOp::RotateCarry(_)) => 0..1,
        Sem::Scalar(XOp::DoubleShift(_) | XOp::Rorx) => 0..2,
        Sem::Scalar(XOp::Crc32) => 1..2,
        _ => 0..usize::MAX,
    }
}
