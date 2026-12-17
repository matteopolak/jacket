//! The numbers inside a function that mean something outside it: the functions, globals and
//! foreign symbols it names and the files its line markers point at.
//!
//! They are dense numbers of one program, so a function kept for another compile has to have
//! each one written again. The matches here list every instruction, so an instruction that
//! gains such a number cannot be missed.
use super::func::Func;
use super::insts::{Callee, Inst};
use super::{ForeignId, FuncId, GlobalId};

/// One number of a function that names something outside it.
pub enum Ref<'a> {
    Func(&'a mut FuncId),
    Global(&'a mut GlobalId),
    Foreign(&'a mut ForeignId),
    /// An index into `Program::file_paths`.
    File(&'a mut u32),
}

impl Func {
    /// Calls `visit` with each outside number of the function, to read or write. Stops at the
    /// first `false` and answers it. A function with native debug information is not
    /// visited: its records name types by key, which this does not map, so it answers `false`.
    pub fn visit_refs(&mut self, mut visit: impl FnMut(Ref<'_>) -> bool) -> bool {
        if self.debug.is_some() {
            return false;
        }

        if !visit(Ref::File(&mut self.source_file)) {
            return false;
        }

        if let Some(trace) = &mut self.trace
            && !visit(Ref::File(&mut trace.file))
        {
            return false;
        }

        for block in &mut self.blocks {
            for inst in &mut block.insts {
                let kept = match inst {
                    Inst::GlobalAddr {
                        global, ..
                    } => visit(Ref::Global(global)),
                    Inst::FuncAddr {
                        func, ..
                    } => visit(Ref::Func(func)),
                    Inst::ForeignAddr {
                        foreign, ..
                    } => visit(Ref::Foreign(foreign)),
                    Inst::Call(call) => match &mut call.callee {
                        Callee::Func(f) => visit(Ref::Func(f)),
                        Callee::Foreign(f) => visit(Ref::Foreign(f)),
                        Callee::Indirect(..) => true,
                    },
                    Inst::Loc {
                        file, ..
                    } => visit(Ref::File(file)),
                    Inst::IConst {
                        ..
                    }
                    | Inst::FConst {
                        ..
                    }
                    | Inst::Bin {
                        ..
                    }
                    | Inst::Un {
                        ..
                    }
                    | Inst::Cmp {
                        ..
                    }
                    | Inst::Conv {
                        ..
                    }
                    | Inst::SlotAddr {
                        ..
                    }
                    | Inst::Load {
                        ..
                    }
                    | Inst::Store {
                        ..
                    }
                    | Inst::PtrAdd {
                        ..
                    }
                    | Inst::Copy {
                        ..
                    }
                    | Inst::Zero {
                        ..
                    }
                    | Inst::Intrinsic(_) => true,
                };

                if !kept {
                    return false;
                }
            }
        }

        true
    }
}
