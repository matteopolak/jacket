//! What compile-time code has done in this compile: the interpreter it runs in, the top-level
//! `#run`s and `#assert`s and how many have run, and the values frozen out of it.
use super::body_probe::{Probed, W};
use crate::ast;
use crate::fxhash::HashMap;
use crate::interp::Interp;
use crate::ir;
use crate::sema::{Compiler, ScopeId};

/// The bytes a build's `#Context` may grow to (`context_size_max`'s default). The compile-time
/// context is allocated this large, so an `#add_context` met while it is in use fits in place.
pub(super) const CONTEXT_CAPACITY: u64 = 4096;

/// A top-level `#assert`, shared with the file's tree, and the scope it is checked in.
pub(super) type TopLevelAssert = (std::sync::Arc<ast::AssertStmt>, ScopeId);

/// What compile-time code has done in this compile.
pub struct CompileTime {
    /// The interpreter compile-time code runs in.
    pub interp: Probed<Interp, { W::CtInterp as usize }>,
    /// Interpreter address of the compile-time `#Context`.
    pub context: Option<u64>,
    /// The global behind `context`, which has room for `#add_context`s met after it was made.
    pub context_global: Option<ir::GlobalId>,
    /// The `#Context`'s defaults are being computed for `context`. Code they run (a default
    /// `*global` is run to get its address) runs with no context, as early bootstrap code does.
    pub(crate) context_building: bool,
    /// The global behind compile-time temporary storage. It starts empty in the program, so a
    /// pointer into it is frozen by copying what it points at, not by relocating to the global.
    pub(crate) temporary_buffer: Option<ir::GlobalId>,
    /// Compile-time code run so far, of any kind.
    pub(crate) executions: u64,
    /// Compile-time runs that ended in a trap so far.
    pub traps: u64,
    /// Top-level `#run` expressions and the scope each is evaluated in.
    pub top_level_runs: Probed<Vec<(ast::Expr, ScopeId)>, { W::CtTopLevelRuns as usize }>,
    /// Top-level `#assert`s.
    pub asserts: Probed<Vec<TopLevelAssert>, { W::CtAsserts as usize }>,
    /// How many of `top_level_runs`/`asserts` already executed.
    pub(crate) runs_done: usize,
    pub(crate) asserts_done: usize,
    /// Interpreter blocks already copied into globals while freezing one compile-time value,
    /// by `(address, bytes)`: pointer cycles (`n.next = n`) refer back instead of recursing.
    pub(crate) frozen: Probed<HashMap<(u64, u64), ir::GlobalId>, { W::CtFrozen as usize }>,
    /// The compiler plain `#run` executes in when this one cross-compiles (`sema::host_twin`).
    pub(crate) twin: Probed<super::host_twin::TwinSlot, { W::CtTwin as usize }>,
    /// Expressions left to check until the check's time limit is asked again
    /// (`Compiler::check_expr`).
    pub(crate) expr_polls: u8,
    /// The `#dynamic_specialize`s in lowered code, by the site number their instruction carries.
    pub(crate) specializations: Vec<super::dynamic_specialize::Specialization>,
}

impl CompileTime {
    /// No compile-time code has run yet; the interpreter's memory is laid out as `layout`.
    pub fn new(layout: crate::layout::DataLayout) -> Self {
        Self {
            interp: Probed::new(Interp::native(layout)),
            context: None,
            context_global: None,
            context_building: false,
            temporary_buffer: None,
            executions: 0,
            traps: 0,
            top_level_runs: Probed::default(),
            asserts: Probed::default(),
            runs_done: 0,
            asserts_done: 0,
            frozen: Probed::default(),
            twin: Probed::default(),
            expr_polls: 0,
            specializations: Vec::new(),
        }
    }
}

impl Drop for Compiler {
    /// Jai threads started by compile-time code may still run, in frames that borrow the
    /// program, sources and types: stop and join them before any field is dropped.
    fn drop(&mut self) {
        self.ct.interp.shutdown();
    }
}
