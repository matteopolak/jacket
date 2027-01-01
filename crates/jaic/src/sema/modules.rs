//! Source loading: files, `#load`, `#import`, module instances and the
//! declaration pass that enters top-level statements into scopes.
mod declare;
mod deferred;
mod filesystem;
mod imports;
mod libraries;
mod library_help;
mod loading;
mod not_found;
mod parameters;
mod repeated_imports;
use std::path::Path;

pub(super) use self::declare::file_scope_for_eval;
pub(super) use self::deferred::{EntryPath, Outlines};
pub(super) use self::filesystem::module_listed;
pub use self::filesystem::{
    BootstrapModule, FileSystem, NativeFs, PackageImports, SharedFs, VirtualFs, content_stamp,
    find_module_in, import_entry,
};
pub use self::libraries::Libraries;
pub(super) use self::loading::FileLoadState;
pub(super) use self::parameters::INFERRED_PARAM;
pub(super) use self::parameters::ParameterContract;
pub(super) use self::repeated_imports::RepeatedImport;
use super::scope::{EntityKind, EntityState, ScopeKind};
use super::{Compiler, EntityId, ModuleId, PathBuf, Result, ScopeId, Span, ast};
use crate::diagnostics::Code;
use crate::paths::normalize;
use crate::sema::SourceState;

impl Compiler {
    /// Load the module of import `index` in `scope`. An import whose arguments read a
    /// `#placeholder` that is not defined yet stays unloaded: a metaprogram may still add the
    /// definition, and `finish_program` reports the placeholder when no more code can arrive.
    fn import_module_or_wait(&mut self, scope: ScopeId, index: usize) -> Result<()> {
        let misses = self.epochs.placeholder_misses;

        match self.import_module(scope, index) {
            Err(error)
                if error.code == Code::PlaceholderNeverDefined
                    && self.epochs.waits_for_placeholder(misses) =>
            {
                Ok(())
            }
            result => result.map(|_| ()),
        }
    }

    /// Load every module reachable through imports and expand all pending
    /// top-level items, until nothing changes.
    pub fn expand_all(&mut self) -> Result<()> {
        let outer = std::mem::replace(&mut self.src.outlines.expanding, true);
        let result = self.expand_until_settled();

        self.src.outlines.expanding = outer;
        result
    }

    fn expand_until_settled(&mut self) -> Result<()> {
        // What the library imports only for its names waits for a use of one.
        let defers = self.may_defer_imports();

        self.src.outlines.defers = defers;

        if !defers {
            self.load_deferred_imports()?;
        }

        // First the plain `#if`s and imports everywhere (they decide which files and
        // `#add_context`s exist), then everything else.
        // Only unsettled module and file scopes are visited, in scope order (scopes made on the
        // way are visited too); a scope whose items and imports are all done has nothing to do.
        let mut next = 0;

        while let Some(sid) = self.ns.unsettled.range(ScopeId(next)..).next().copied() {
            next = sid.0 + 1;
            self.check_not_stopped(crate::sema::Span::NONE)?;
            self.validate_parameter_contracts(self.scope(sid).module)?;
            self.expand_plain_ifs(sid)?;

            for i in 0..self.scope(sid).imports.len() {
                if !defers || !self.defer_import(sid, i) {
                    self.import_module_or_wait(sid, i)?;
                }
            }
        }

        let mut next = 0;

        loop {
            while let Some(sid) = self.ns.unsettled.range(ScopeId(next)..).next().copied() {
                next = sid.0 + 1;
                self.check_not_stopped(crate::sema::Span::NONE)?;
                self.validate_parameter_contracts(self.scope(sid).module)?;

                if !self.waits_for_expansion(sid) {
                    self.expand_pending(sid)?;
                }

                for i in 0..self.scope(sid).imports.len() {
                    if !defers || !self.defer_import(sid, i) {
                        self.import_module_or_wait(sid, i)?;
                    }
                }

                if self.settled(sid) {
                    self.ns.unsettled.remove(&sid);
                }
            }

            // Named imports (`X :: #import`) load eagerly too, so every module's
            // `#add_context` is known before the Context type is laid out. The mark moves past
            // an import only once it resolved: one that failed (in a nested call whose caller
            // went on) is tried, and reports its error, again.
            let mut index = self.ns.named_imports_done;
            // An import whose own arguments are being evaluated (`W :: #import "M"(DIR = #run
            // f())`, where `f` needs Context) is skipped like an unnamed import that is loading,
            // and the mark stays before it so a later pass loads it.
            let mut skipped = None;

            while index < self.ns.entities.len() {
                let id = EntityId(index as u32);
                let e = self.entity(id);

                // So is one whose arguments run code while a declaration is being resolved (the
                // Context is wanted by a `#modify` that runs while `V3 :: V(3)` resolves): the run
                // may need that declaration, and fails partway through if it does.
                let waits = matches!(&e.kind, EntityKind::Import(import)
                    if self.epochs.resolving_depth > 0 && arguments_run_code(import));

                if matches!(e.state, EntityState::Resolving) || waits {
                    skipped.get_or_insert(index);
                    index += 1;

                    continue;
                }

                // A value the parser left for later is never a library.
                let required_library = match &e.kind {
                    EntityKind::Decl {
                        decl, ..
                    } => matches!(
                        decl.value.get_parsed().map(|value| &value.kind),
                        Some(ast::ExprKind::UnknownDirective(directive))
                            if directive.kind.is_library()
                                && directive.flags.iter().any(|flag| flag.name.as_str() == "link_always")
                    ),
                    _ => false,
                };

                // Required library metadata must exist before a #run native
                // lookup, just like unnamed link_always declarations. Resolving
                // a literal library name does not lower exports or freeze Context.
                if (matches!(e.kind, EntityKind::Import(_)) || required_library)
                    && matches!(
                        self.scope(e.scope).kind,
                        ScopeKind::Module | ScopeKind::File
                    )
                    && !(defers && self.defer_named_import(id))
                {
                    let misses = self.epochs.in_progress_misses;

                    match self.resolve_entity(id) {
                        // The import's arguments read a constant whose `#run` is what asked for
                        // this pass (it needs Context): that run finishes first, and a later
                        // pass loads the import, extending the open Context with its members.
                        Err(error)
                            if error.code == Code::CircularDependency
                                && self.epochs.in_progress_misses != misses =>
                        {
                            skipped.get_or_insert(index);
                        }
                        result => {
                            result?;
                        }
                    }
                }

                index += 1;
                self.ns.named_imports_done =
                    self.ns.named_imports_done.max(skipped.unwrap_or(index));
            }

            // Deferred items wait until no body is mid-lowering (an outer `expand_all`).
            let lowering = self.pr.lowering_depth > 0;

            if !self.ns.deferred_pending.is_empty() && !lowering {
                let deferred = std::mem::take(&mut self.ns.deferred_pending);

                self.diag.deferred_errors.clear();
                let retrying = std::mem::replace(&mut self.epochs.retrying_pending, true);
                let result = deferred
                    .into_iter()
                    .try_for_each(|sid| self.expand_pending(sid));

                self.epochs.retrying_pending = retrying;
                result?;

                continue;
            }

            // Resolving a named import may have loaded a module: its scopes come next.
            if self.ns.unsettled.range(ScopeId(next)..).next().is_none() {
                let mut index = 0;

                while index < self.ns.modules.len() {
                    if !self.ns.modules[index].loading {
                        self.validate_module_arguments(ModuleId(index as u32), Span::NONE)?;
                        self.validate_parameter_contracts(ModuleId(index as u32))?;
                    }

                    index += 1;
                }

                // A contract may import its declaring interface or a hook type.
                // Newly registered scopes must participate in normal expansion.
                if self.ns.unsettled.range(ScopeId(next)..).next().is_some() {
                    continue;
                }

                return Ok(());
            }
        }
    }
}

impl SourceState {
    /// `self.fs.canonical(path)`, remembered for the rest of the run: the standard library's
    /// modules are named over and over, and every uncached answer is a `realpath` walk. A
    /// regular file is resolved from its folder's real path and the folder's listing, so a
    /// folder is walked once however many files it holds.
    pub(super) fn canon(&self, path: &Path) -> PathBuf {
        if let Some(real) = self.canon_cache.get(path) {
            return real;
        }

        if let Some(real) = self.canon_in_listed_dir(path) {
            self.canon_cache.remember(path, real.clone());
            return real;
        }

        self.canon_walked(path).unwrap_or_else(|| normalize(path))
    }

    /// The remembered real path of `path`, else what the file system works out by walking it.
    fn canon_walked(&self, path: &Path) -> Option<PathBuf> {
        if let Some(real) = self.canon_cache.get(path) {
            return Some(real);
        }

        let real = self.fs.canonical_exact(path)?;

        self.canon_cache.remember(path, real.clone());
        Some(real)
    }

    /// The real path of `path` when it is a regular file the file system lists in its folder,
    /// spelled as listed.
    fn canon_in_listed_dir(&self, path: &Path) -> Option<PathBuf> {
        let name = path.file_name()?;
        let dir = path.parent().filter(|dir| !dir.as_os_str().is_empty())?;
        let dir = self.canon_walked(dir)?;
        let mut listings = self.dir_files.borrow_mut();
        let listing = listings.entry(dir.clone()).or_insert_with(|| {
            self.fs
                .plain_files(&dir)
                .map(|names| names.into_iter().collect())
        });

        listing.as_ref()?.contains(name).then(|| dir.join(name))
    }
}

/// Whether an import's arguments run code (`#import "M"(TEXT = #run f())`).
fn arguments_run_code(import: &ast::Import) -> bool {
    let mut found = false;

    for arg in &import.params {
        ast::walk::walk_node(
            ast::walk::Node::Expr(&arg.value),
            &mut Vec::new(),
            &mut |node, _| {
                found |= matches!(
                    node.expr().map(|e| &e.kind),
                    Some(ast::ExprKind::Run { .. })
                );
                !found
            },
        );
    }

    found
}
