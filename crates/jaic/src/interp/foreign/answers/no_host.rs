//! A host without native calls: nothing is ever reached this way.
use crate::interp::rets::Rets;
use crate::interp::{Interp, Res};
use crate::ir::{ForeignId, Program};

/// Nothing is answered here.
#[derive(Clone, Copy)]
pub(in crate::interp) enum Answered {}

impl Answered {
    pub(in crate::interp) fn from_name(_symbol: &str) -> Option<Answered> {
        None
    }
}

impl Interp {
    pub(in crate::interp::foreign) fn library_data(&mut self, _symbol: &str) -> Option<u64> {
        None
    }

    pub(in crate::interp::foreign) fn answer_library_call(
        &mut self,
        program: &Program,
        id: ForeignId,
        _args: &[u64],
    ) -> Res<Rets> {
        self.foreign_c_library_trap(program, id)
            .map(|_| Rets::from(vec![]))
    }

    pub(in crate::interp::foreign) fn hand_errno_to_host(&mut self, _program: &Program) {
    }

    pub(in crate::interp::foreign) fn take_errno_from_host(&mut self, _program: &Program) {
    }
}
