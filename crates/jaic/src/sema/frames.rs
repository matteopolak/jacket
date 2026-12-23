//! What lowering keeps for each loop, `#insert` replacement and `defer` around a statement.
use super::lower::MacroFrame;
use super::{Arc, ScopeId, Span, Sym, TypeId, ast, ir};
use crate::ir::Val;
use crate::types::ArrayKind;

#[derive(Clone)]
pub struct LoopFrame {
    pub label: Option<Sym>,
    pub break_block: ir::BlockId,
    pub continue_block: ir::BlockId,
    /// Defer depth at loop entry.
    pub defer_depth: CleanupMark,
    /// What `remove` does in this loop.
    pub remove: LoopRemove,
}

#[derive(Clone)]
pub enum LoopRemove {
    /// A `for` over a resizable array or an array view: the address of the container, the index
    /// slot, the element type, whether the loop runs in reverse, how the array holds its
    /// length, and the slot that says this iteration has removed its element.
    Array(Val, Val, TypeId, bool, ArrayKind, Val),
    /// `remove` is an error in this loop; the message says why.
    Unsupported(String),
}

/// What `break`, `continue` and `remove` aimed at an inserted for-loop body become.
#[derive(Clone)]
pub struct InsertReplacements {
    /// Index in `FnCtx::loops` of the body's loop frame.
    pub loop_index: usize,
    /// Scope of the `#insert` (the macro), where replacements are checked.
    pub scope: ScopeId,
    /// The expansions the `#insert` is written in, which `return` and a backtick in a
    /// replacement refer to, and `FnCtx::caller_code_macros` there.
    pub macros: Vec<MacroFrame>,
    pub caller_code_macros: Option<usize>,
    pub break_: Option<ast::Expr>,
    pub continue_: Option<ast::Expr>,
    pub remove: Option<ast::Expr>,
}

#[derive(Clone)]
pub struct CleanupMark {
    pub(super) position: Arc<std::sync::atomic::AtomicUsize>,
    pub(super) serial: usize,
}

impl CleanupMark {
    pub fn position(&self) -> usize {
        self.position.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// How much a scope has declared: the names of the program's entities and its `using`s.
#[derive(Clone, Copy)]
pub struct NameMark {
    pub entities: usize,
    pub usings: usize,
}

#[derive(Clone)]
pub enum DeferAction {
    /// The statement, and what its scope held where the `defer` is written: it cannot see
    /// what is declared below it.
    Statement(ast::Stmt, NameMark),
    RestoreContext {
        previous: Option<Val>,
        saved_slot: Val,
    },
}

#[derive(Clone)]
pub struct DeferEntry {
    pub action: DeferAction,
    pub active: Option<Val>,
    pub lifetime_site: Option<Span>,
    pub scope: ScopeId,
    /// For a `` `defer `` in a macro: the caller's scope, where backtick names in the
    /// deferred code resolve once the macro has returned.
    pub caller_scope: Option<ScopeId>,
}
