//! Modules, scopes and entities: what names resolve against, and the work of filling them
//! (pending imports, `#poke_name`, `#add_context`, program parameters).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use super::{
    ConstArg, EntityId, Module, ModuleId, ProcId, ScopeId, Span, Value, block_names, decls, scope,
};
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;

/// A conditional top-level item being expanded: the [`scope::Entity::order`] its declarations
/// take, and the scopes they go into.
#[derive(Clone, Copy)]
pub struct Expanding {
    pub order: u32,
    pub scope: ScopeId,
    pub file_scope: ScopeId,
    /// Set for the place of a statement being declared, clear for the expansion of a pending
    /// item: a statement of another scope declared inside the first still takes its own place.
    pub statement: bool,
}

impl Expanding {
    /// The place in the source of what is declared into `scope` now, when it is declared by
    /// the item.
    pub fn order_in(this: Option<Self>, scope: ScopeId) -> Option<u32> {
        this.filter(|e| e.scope == scope || e.file_scope == scope)
            .map(|e| e.order)
    }
}

/// Names with the value and type each stands for.
type Bindings = Vec<(crate::intern::Sym, Value, crate::types::TypeId)>;

/// Modules, scopes and entities: what names resolve against, and the work of filling them.
pub struct Namespaces {
    /// Names that a body block has used for a declaration outside it (`sema/block_names.rs`).
    pub(in crate::sema) outer_uses: block_names::OuterUses,
    /// The macro call that declared each local a macro put in its caller's scope.
    pub(in crate::sema) macro_declared: HashMap<scope::EntityId, Span>,
    /// Module instances, indexed by `ModuleId`.
    pub modules: Vec<Module>,
    pub(in crate::sema) module_cache: HashMap<(PathBuf, Vec<ConstArg>), ModuleId>,
    pub(in crate::sema) module_failures: HashMap<ModuleId, Box<Diagnostic>>,
    /// Scopes, indexed by `ScopeId`.
    pub scopes: super::chunked::Chunked<scope::Scope>,
    /// Entities, indexed by `EntityId`.
    pub entities: super::chunked::Chunked<scope::Entity>,
    /// Libraries declared with `#library` and `#system_library`, indexed by `LibraryId`.
    pub libraries: Vec<decls::LibraryInfo>,
    /// The outermost scope, which every other scope ends in.
    pub root_scope: ScopeId,
    /// The `Preload` module, once it is loaded.
    pub preload: Option<ModuleId>,
    /// The `Runtime_Support` module, once it is loaded.
    pub runtime_support: Option<ModuleId>,
    /// `__jaic_check_failed` was looked up (`note_check_handler`).
    pub check_handler_resolved: bool,
    /// The variables of each scope whose type is an enum of no name, which are few: the
    /// lookup of a bare name of their values reads only these.
    pub(in crate::sema) anonymous_enum_variables: HashMap<ScopeId, Vec<EntityId>>,
    /// The procedure `__jaic_check_failed` names, for the owners that use it after the first.
    pub check_handler: Option<ProcId>,
    /// The module named `main`, which holds the program's own sources.
    pub main_module: Option<ModuleId>,
    /// `#add_context` declarations with their declaring scope, in load order.
    pub add_contexts: Vec<(Arc<ast::Decl>, ScopeId)>,
    /// `#poke_name Module name;` directives: (module expression, name, declaring file scope).
    pub pokes: Vec<(ast::Expr, Sym, ScopeId)>,
    /// Scopes holding the bindings that a polymorphic parameter's default is evaluated in.
    pub(in crate::sema) default_scopes: HashMap<(ScopeId, Bindings), ScopeId>,
    /// Whether any `#placeholder` was declared: if none was, no set of names holds one.
    pub placeholders_declared: bool,
    /// Overload sets already checked for identical parameter lists.
    pub overload_sets_checked: HashSet<Vec<EntityId>>,
    /// While something is checked again (`unit_cache::Taken`): how many files there were when it
    /// was first asked for. A lookup does not see what the program's later files declare.
    pub(in crate::sema) files_then: Option<u32>,
    /// Imports that found no module: (importing module, wanted module). Metaprograms that
    /// intercept the workspace get a `FAILED_IMPORT` message for each.
    pub failed_imports: Vec<(String, String)>,
    /// Modules whose re-exports a `module_declarations` call is searching.
    pub reexport_visiting: Vec<ModuleId>,
    /// The procedure-level scope made over each scope for compile-time code, so that it cannot see runtime locals, by the scope it was made over.
    pub thunk_scopes: HashMap<ScopeId, ScopeId>,
    /// Declarations the driver resolves even when unreferenced: `#program_export`
    /// procedures and `link_always` libraries.
    pub export_entities: Vec<EntityId>,
    /// The scopes of a body whose attempt failed, that nothing refers to any more: the next attempt
    /// makes its own. What they declare is not checked as unreferenced. Those of files, structs of
    /// files and finished bodies that the attempt was the first to use are not among them.
    pub abandoned_scopes: HashSet<ScopeId>,
    /// Scopes with top-level items put back to waiting because they failed while
    /// procedure bodies were mid-lowering (retried by `expand_all`).
    pub deferred_pending: Vec<ScopeId>,
    /// Module and file scopes that may still have top-level items to expand or imports to load.
    /// `expand_all` visits only these (in scope order) and drops the ones it finishes, so each
    /// round a metaprogram drives costs what is new rather than everything declared so far.
    pub unsettled: BTreeSet<ScopeId>,
    /// The scope of each source file that has one, for naming a procedure by the file it is in.
    pub file_scopes: HashMap<super::FileId, ScopeId>,
    /// Entities below this index have had their named imports (`X :: #import`) resolved.
    pub named_imports_done: usize,
    /// The conditional item being expanded: what it declares takes its place in the source.
    pub expanding: Option<Expanding>,
    /// Program parameters set by imports (`#import "Basic"()(MEMORY_DEBUGGER = DEBUG)`), by
    /// module entry path: (name, value expression, scope it is evaluated in). Applied to
    /// the module's instance as soon as both exist, before anything reads the parameter.
    pub program_param_settings: Vec<(PathBuf, Sym, ast::Expr, ScopeId)>,
    /// Named imports written again in another file, still to be compared with the first.
    pub(in crate::sema) repeated_imports: Vec<super::modules::RepeatedImport>,
    /// The units declared from records, so that a file one loads later (from a conditional
    /// item) is declared from them too.
    pub(in crate::sema) replays: HashMap<ModuleId, crate::sema::unit_cache::Replay>,
}

impl Default for Namespaces {
    fn default() -> Self {
        Self {
            modules: Vec::default(),
            module_cache: HashMap::default(),
            module_failures: HashMap::default(),
            scopes: super::chunked::Chunked::default(),
            entities: super::chunked::Chunked::default(),
            libraries: Vec::default(),
            root_scope: ScopeId(0),
            preload: None,
            runtime_support: None,
            check_handler_resolved: false,
            anonymous_enum_variables: HashMap::default(),
            check_handler: None,
            main_module: None,
            add_contexts: Vec::default(),
            pokes: Vec::default(),
            default_scopes: HashMap::default(),
            placeholders_declared: false,
            overload_sets_checked: HashSet::default(),
            files_then: None,
            failed_imports: Vec::default(),
            reexport_visiting: Vec::default(),
            thunk_scopes: HashMap::default(),
            export_entities: Vec::default(),
            abandoned_scopes: HashSet::default(),
            deferred_pending: Vec::default(),
            unsettled: BTreeSet::default(),
            file_scopes: HashMap::default(),
            named_imports_done: 0,
            expanding: None,
            program_param_settings: Vec::default(),
            repeated_imports: Vec::default(),
            replays: HashMap::default(),
            outer_uses: block_names::OuterUses::default(),
            macro_declared: HashMap::default(),
        }
    }
}
