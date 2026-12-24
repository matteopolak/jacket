//! What compile-time code has done in this compile: the interpreter it runs in, the top-level
//! `#run`s and `#assert`s and how many have run, and the values frozen out of it.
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
    pub interp: Interp,
    /// While run calls are recorded: the span each `#run` executes under, to the `#run`'s own.
    pub(crate) plain_runs: crate::fxhash::HashMap<crate::source::Span, crate::source::Span>,
    /// The code each `#run,host` executes, which asks the real processor what it is.
    pub(crate) host_runs: crate::fxhash::HashSet<crate::source::Span>,
    /// Interpreter address of the compile-time `#Context`.
    pub context: Option<u64>,
    /// The global behind `context`, which has room for `#add_context`s met after it was made.
    pub context_global: Option<ir::GlobalId>,
    /// The `#Context`'s defaults are being computed for `context`. Code they run (a default
    /// `*global` is run to get its address) runs with no context, as early bootstrap code does.
    pub(crate) context_building: bool,
    /// The temporary storage of compile-time runs.
    pub(crate) temporary: super::temporary::Temporary,
    /// The polymorphic procedure an editor is sketching (`ide::sketch`).
    pub(crate) sketched: Option<crate::ide::sketch::Sketched>,
    /// Where the program was given a line or column number of its own source (`#location`,
    /// `#line`, an exported node's place), for `Compiler::ide_location_read_from`.
    pub(crate) located: crate::fxhash::HashSet<crate::source::Span>,
    /// Compile-time code run so far, of any kind.
    pub(crate) executions: u64,
    /// What `compile_time_state_changed` found, and the count of `executions` it holds for.
    pub(crate) state_changed: Option<(u64, bool)>,
    /// How many runs started where a global was changed, and whether one made a constant.
    pub(crate) changed_runs: u64,
    pub(crate) constant_from_changed: bool,
    /// The code found to be nothing an answer cannot be kept for (`run_reached_is_known`).
    pub(in crate::sema) cleared: super::unit_cache::Cleared,
    /// Compile-time runs that ended in a trap so far.
    pub traps: u64,
    /// Top-level `#run` expressions and the scope each is evaluated in.
    pub top_level_runs: Vec<(ast::Expr, ScopeId)>,
    /// Top-level `#assert`s.
    pub asserts: Vec<TopLevelAssert>,
    /// The layout `#assert`s of library files that wait for the type they measure, by the file
    /// scope and the name of that type (`Compiler::parks_layout_assert`). They join `asserts` when
    /// the declaration of the name is resolved.
    pub(crate) parked_asserts: HashMap<(ScopeId, crate::intern::Sym), Vec<TopLevelAssert>>,
    /// How many of `top_level_runs`/`asserts` already executed.
    pub(crate) runs_done: usize,
    pub(crate) asserts_done: usize,
    /// Interpreter blocks already copied into globals while freezing one compile-time value,
    /// by `(address, bytes)`: pointer cycles (`n.next = n`) refer back instead of recursing.
    pub(crate) frozen: HashMap<(u64, u64), ir::GlobalId>,
    /// The compiler plain `#run` executes in when this one cross-compiles (`sema::host_twin`).
    pub(crate) twin: super::host_twin::TwinSlot,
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
            interp: (Interp::native(layout)),
            plain_runs: crate::fxhash::HashMap::default(),
            host_runs: crate::fxhash::HashSet::default(),
            context: None,
            context_global: None,
            context_building: false,
            temporary: super::temporary::Temporary::default(),
            sketched: None,
            located: crate::fxhash::HashSet::default(),
            executions: 0,
            state_changed: None,
            changed_runs: 0,
            constant_from_changed: false,
            cleared: super::unit_cache::Cleared::default(),
            traps: 0,
            top_level_runs: Vec::default(),
            asserts: Vec::default(),
            parked_asserts: HashMap::default(),
            runs_done: 0,
            asserts_done: 0,
            frozen: HashMap::default(),
            twin: super::host_twin::TwinSlot::default(),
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

impl super::Compiler {
    /// Note that the program was given the line or column of `span`, in an editor's compile.
    pub(crate) fn note_located(&mut self, span: crate::source::Span) {
        if self.ed.facts().is_some() {
            self.ct.located.insert(span);
        }
    }
}
