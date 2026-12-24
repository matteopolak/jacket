//! Counters and flags that say how far checking has got: what may change a cached failure
//! (`lower_epoch`), and which phase of deferred expansion is running.

/// Counters and flags that say how far checking has got, in particular what may change a cached failure.
#[derive(Default)]
pub struct Epochs {
    /// Bumped each time checking reads something the compile target decides (`OS`, `CPU`, a
    /// type's size) or a constant made from one. An expression whose check moved it can have
    /// another value on another target.
    pub(in crate::sema) target_reads: u64,
    /// Whether the last `#if` condition evaluated read the target or the build.
    pub(crate) condition_read_target: bool,
    /// The declarations whose value was made from a target read: reading one counts as one.
    pub(in crate::sema) target_made: crate::fxhash::HashSet<crate::sema::EntityId>,
    /// Bumped each time checking takes what compile-time code gave, or a constant made from it.
    pub(in crate::sema) run_reads: u64,
    /// The declarations made from what compile-time code gave: reading one counts as such a run.
    pub(in crate::sema) run_made: crate::fxhash::HashSet<crate::sema::EntityId>,
    /// Bumped whenever a name, import, `using` or expanded item becomes visible in a scope
    /// that is not a body's own (`Scope::namespace_changed`): part of `lower_epoch`.
    pub(in crate::sema) namespace_generation: u64,
    /// Like `namespace_generation`, for module, file and root scopes only: where a name that
    /// is not declared yet can be declared. A pending item waiting for such a name is tried
    /// again only after this changes, and the name lookups of module and file scopes
    /// (`NameCaches`) hold until it does: a struct gaining members does not change what a
    /// module sees.
    pub(in crate::sema) declaration_generation: u64,
    /// Lookups that reached an undefined `#placeholder`: a pending top-level item whose
    /// expansion did so waits (a metaprogram may define it later) until `finish_program`.
    pub placeholder_misses: u64,
    /// Lookups that reached something still being computed (a signature, entity or layout in
    /// progress): a failure that did so may succeed once that finishes, so it is not memoized.
    pub in_progress_misses: u64,
    /// The modules of the items being expanded right now, outermost first.
    pub expanding: Vec<crate::sema::ModuleId>,
    /// Set once an item has waited on a constant that was still being computed
    /// (`Pending::blocked`): until then no lookup that finds nothing has a cycle to report.
    pub(in crate::sema) items_blocked: bool,
    /// Entities being resolved right now (nested): a conditional item whose condition names one
    /// of them fails as circular only because the outer resolution has not finished.
    pub resolving_depth: u32,
    /// `using,map` mappers running right now (nested): an item expanded meanwhile can need
    /// names that exist only once the mapper is done, and fails only because of that.
    pub mapping_imports: u32,
    /// Set while `expand_all` retries deferred items: failures are then final.
    pub retrying_pending: bool,
    /// Set while the plain `#if` pass expands an item: lookups then leave other pending items
    /// alone, so evaluating `OS` cannot run a sibling `using x: T` or `#insert` early.
    pub lookup_without_expansion: bool,
    /// Set when a metaprogram intercepts this workspace: it may still add code, so a
    /// `#if #exists(name)` of a name nothing declares yet waits for it (`placeholders_final`).
    pub code_may_arrive: bool,
    /// Set when a metaprogram may read what this workspace checked and ran: the contents of its
    /// `TYPECHECKED` messages or a performance report. What the module cache spares the compiler
    /// would be missing there, so nothing is taken from it (`library_epoch`).
    pub checking_is_reported: bool,
    /// Set as the `#exists` of a name nothing declares is decided: nothing else can progress,
    /// so it is `false` instead of waiting for a metaprogram.
    pub exists_decided: bool,
    /// Set during the evaluation of a scope-level `#if` condition.
    pub in_static_condition: bool,
    /// Set by `finish_program`: pending items no longer wait for placeholders.
    pub placeholders_final: bool,
}
