//! Modules, scopes and entities: what names resolve against, and the work of filling them
//! (pending imports, `#poke_name`, `#add_context`, program parameters).

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use super::body_probe::{Probed, W};
use super::{ConstArg, EntityId, Module, ModuleId, ProcId, ScopeId, Value, decls, scope};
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

/// Modules, scopes and entities: what names resolve against, and the work of filling them.
pub struct Namespaces {
    /// Module instances, indexed by `ModuleId`.
    pub modules: Probed<Vec<Module>, { W::NsModules as usize }>,
    pub(in crate::sema) module_cache:
        Probed<HashMap<(PathBuf, Vec<ConstArg>), ModuleId>, { W::NsModuleCache as usize }>,
    pub(in crate::sema) module_failures:
        Probed<HashMap<ModuleId, Box<Diagnostic>>, { W::NsModuleFailures as usize }>,
    /// Scopes, indexed by `ScopeId`.
    pub scopes: Probed<super::chunked::Chunked<scope::Scope>, { W::NsScopes as usize }>,
    /// Entities, indexed by `EntityId`.
    pub entities: Probed<super::chunked::Chunked<scope::Entity>, { W::NsEntities as usize }>,
    /// Libraries declared with `#library` and `#system_library`, indexed by `LibraryId`.
    pub libraries: Probed<Vec<decls::LibraryInfo>, { W::NsLibraries as usize }>,
    /// The outermost scope, which every other scope ends in.
    pub root_scope: ScopeId,
    /// The `Preload` module, once it is loaded.
    pub preload: Option<ModuleId>,
    /// The `Runtime_Support` module, once it is loaded.
    pub runtime_support: Option<ModuleId>,
    /// `__jaic_check_failed` was looked up (`note_check_handler`).
    pub check_handler_resolved: bool,
    /// The procedure `__jaic_check_failed` names, for the owners that use it after the first.
    pub check_handler: Option<ProcId>,
    /// The module named `main`, which holds the program's own sources.
    pub main_module: Option<ModuleId>,
    /// `#add_context` declarations with their declaring scope, in load order.
    pub add_contexts: Probed<Vec<(Arc<ast::Decl>, ScopeId)>, { W::NsAddContexts as usize }>,
    /// `#poke_name Module name;` directives: (module expression, name, declaring file scope).
    pub pokes: Probed<Vec<(ast::Expr, Sym, ScopeId)>, { W::NsPokes as usize }>,
    /// Scopes holding the bindings that a polymorphic parameter's default is evaluated in.
    pub(in crate::sema) default_scopes:
        Probed<HashMap<(ScopeId, Vec<Value>), ScopeId>, { W::NsDefaultScopes as usize }>,
    /// Whether any `#placeholder` was declared: if none was, no set of names holds one.
    pub placeholders_declared: bool,
    /// Overload sets already checked for identical parameter lists.
    pub overload_sets_checked:
        Probed<HashSet<Vec<EntityId>>, { W::NsOverloadSetsChecked as usize }>,
    /// Imports that found no module: (importing module, wanted module). Metaprograms that
    /// intercept the workspace get a `FAILED_IMPORT` message for each.
    pub failed_imports: Probed<Vec<(String, String)>, { W::NsFailedImports as usize }>,
    /// Modules whose re-exports a `module_declarations` call is searching.
    pub reexport_visiting: Probed<Vec<ModuleId>, { W::NsReexportVisiting as usize }>,
    /// The procedure-level scope made over each scope for compile-time code, so that it cannot see runtime locals, by the scope it was made over.
    pub thunk_scopes: Probed<HashMap<ScopeId, ScopeId>, { W::NsThunkScopes as usize }>,
    /// Declarations the driver resolves even when unreferenced: `#program_export`
    /// procedures and `link_always` libraries.
    pub export_entities: Probed<Vec<EntityId>, { W::NsExportEntities as usize }>,
    /// Scopes with top-level items put back to waiting because they failed while
    /// procedure bodies were mid-lowering (retried by `expand_all`).
    pub deferred_pending: Probed<Vec<ScopeId>, { W::NsDeferredPending as usize }>,
    /// Module and file scopes that may still have top-level items to expand or imports to load.
    /// `expand_all` visits only these (in scope order) and drops the ones it finishes, so each
    /// round a metaprogram drives costs what is new rather than everything declared so far.
    pub unsettled: Probed<BTreeSet<ScopeId>, { W::NsUnsettled as usize }>,
    /// Entities below this index have had their named imports (`X :: #import`) resolved.
    pub named_imports_done: usize,
    /// The conditional item being expanded: what it declares takes its place in the source.
    pub expanding: Option<Expanding>,
    /// Program parameters set by imports (`#import "Basic"()(MEMORY_DEBUGGER = DEBUG)`), by
    /// module entry path: (name, value expression, scope it is evaluated in). Applied to
    /// the module's instance as soon as both exist, before anything reads the parameter.
    pub program_param_settings: Vec<(PathBuf, Sym, ast::Expr, ScopeId)>,
    /// The units declared from records, so that a file one loads later (from a conditional
    /// item) is declared from them too.
    pub(in crate::sema) replays: HashMap<ModuleId, crate::sema::unit_cache::Replay>,
}

impl Default for Namespaces {
    fn default() -> Self {
        Self {
            modules: Probed::default(),
            module_cache: Probed::default(),
            module_failures: Probed::default(),
            scopes: Probed::default(),
            entities: Probed::default(),
            libraries: Probed::default(),
            root_scope: ScopeId(0),
            preload: None,
            runtime_support: None,
            check_handler_resolved: false,
            check_handler: None,
            main_module: None,
            add_contexts: Probed::default(),
            pokes: Probed::default(),
            default_scopes: Probed::default(),
            placeholders_declared: false,
            overload_sets_checked: Probed::default(),
            failed_imports: Probed::default(),
            reexport_visiting: Probed::default(),
            thunk_scopes: Probed::default(),
            export_entities: Probed::default(),
            deferred_pending: Probed::default(),
            unsettled: Probed::default(),
            named_imports_done: 0,
            expanding: None,
            program_param_settings: Vec::default(),
            replays: HashMap::default(),
        }
    }
}
