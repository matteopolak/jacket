//! Turning off a program's runtime checks after it was lowered.
//!
//! Lowering decides whether a body checks its array indices, casts and arithmetic. The program a
//! build writes can still be told to leave them out once lowering is done: a build profile
//! reaches the top-level program only when its code is generated (`docs/tools/build-profiles.md`),
//! after its compile-time code ran with every check on. Lowering records where each check is, and
//! [`turn_off`] removes the ones asked for, leaving the code the same as a body lowered without
//! them.
use super::{BlockId, Inst, Intrinsic, Program, Term};

/// A check that lowering puts in a block of its own, reached only when the check fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum CheckKind {
    /// `Build_Options.cast_bounds_check`: an integer cast whose value does not fit.
    Cast,
    /// `Build_Options.arithmetic_overflow_check`: a `+`, `-` or `*` whose result does not fit.
    Overflow,
}

/// Which checks [`turn_off`] removes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checks {
    /// `Intrinsic::BoundsCheck`.
    pub bounds: bool,
    /// `Func::null_checks`.
    pub null_pointer: bool,
    pub cast: bool,
    pub overflow: bool,
}

impl Checks {
    /// Whether any check is named.
    pub fn any(self) -> bool {
        self.bounds || self.null_pointer || self.cast || self.overflow
    }

    fn covers(self, kind: CheckKind) -> bool {
        match kind {
            CheckKind::Cast => self.cast,
            CheckKind::Overflow => self.overflow,
        }
    }
}

/// Removes the checks `off` names from every function of `program`. A branch to a failure block
/// becomes a jump past it, and the failure block is emptied, so nothing reaches its report.
pub fn turn_off(program: &mut Program, off: Checks) {
    for func in program.funcs.iter_mut().flatten() {
        if off.null_pointer {
            func.null_checks = false;
        }

        if off.bounds {
            for block in &mut func.blocks {
                block.insts.retain(|inst| {
                    !matches!(inst, Inst::Intrinsic(i) if matches!(i.op, Intrinsic::BoundsCheck))
                });
            }
        }

        let failures: Vec<BlockId> = func
            .check_failures
            .iter()
            .filter(|(_, kind)| off.covers(*kind))
            .map(|(block, _)| *block)
            .collect();

        if failures.is_empty() {
            continue;
        }

        for block in &mut func.blocks {
            if let Term::Branch {
                then_block,
                else_block,
                ..
            } = block.term
                && failures.contains(&then_block)
            {
                block.term = Term::Jump(else_block);
            }
        }

        for failure in failures {
            let block = &mut func.blocks[failure.0 as usize];

            block.insts.clear();
            block.term = Term::Unreachable;
        }

        func.check_failures.retain(|(_, kind)| !off.covers(*kind));
    }
}
