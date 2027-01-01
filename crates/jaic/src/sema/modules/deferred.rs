//! Imports of the library that wait for a name to need them.
//!
//! A library module imports what any of its procedures may use, and a program uses few of them:
//! loading every module they lead to is most of what a small program costs. An `#import` written in a
//! library file is therefore not loaded until a lookup asks for a name its module may declare, as
//! long as loading it would do nothing but declare names. An [`Outline`] of each file tells both,
//! without parsing it. A module that adds to the context, runs code or exports a symbol, and one
//! that imports such a module, is loaded with the others (`Compiler::expand_all`).
//!
//! The imports of the program itself are never deferred, and nothing is when something can see
//! which modules are loaded (`Compiler::may_defer_imports`).
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::Path;

use super::filesystem::import_entry;
use crate::ast::{self, UsingFilter};
use crate::fxhash::{HashMap, HashSet};
use crate::lexer::{ImportKind, Names, Outline, Read, name_key, reads_are_inert};
use crate::sema::scope::{EntityKind, ImportEntry};
use crate::sema::unit_cache::{unit_name, unit_name_print};
use crate::sema::{
    Arc, BootstrapModule, Compiler, DeadCode, EntityId, ModuleId, PathBuf, Result, ScopeId, Span,
    Sym,
};

/// The outlines of the library files met so far, and what they say of the modules they make up.
#[derive(Default)]
pub(in crate::sema) struct Outlines {
    files: HashMap<EntryPath, Option<Arc<OutlinedFile>>>,
    /// Whether loading a module (by its canonical entry file) only declares names. The flag tells
    /// an import with arguments, which makes an instance that may not be loaded yet, from one
    /// without.
    quiet: HashMap<ModuleKey, bool>,
    /// The modules imports name (`#import "Basic"`) that mean the same from every folder of the
    /// library.
    targets: HashMap<Arc<str>, Option<EntryPath>>,
    /// Whether each folder of the library met so far has modules of its own (`modules/`), which
    /// its files find first.
    own_modules: HashMap<PathBuf, bool>,
    /// The files whose names a module shows, filled in on first use.
    visible: RefCell<HashMap<EntryPath, Visible>>,
    /// The named imports (`X :: #import "Y"`) that wait for a use.
    named: BTreeSet<EntityId>,
    /// Whether imports of the library may wait (`Compiler::may_defer_imports`), as last asked.
    pub(in crate::sema) defers: bool,
    /// `expand_all` runs, which expands what a module it loads makes.
    pub(in crate::sema) expanding: bool,
    /// Everything is wanted now (`Compiler::load_waiting_imports`).
    all_wanted: bool,
    /// The other imports that wait, by the scope they are in and their place in it.
    unnamed: Vec<(ScopeId, usize)>,
    units: UnitNames,
    /// The modules loaded so far that `quiet` holds, and how many files they have. No body waits for
    /// one of those: the lookup that needs it loads it.
    loaded: HashSet<ModuleId>,
    loaded_files: usize,
    /// The modules loaded so far without arguments.
    plain: HashMap<EntryPath, ModuleId>,
}

/// How far loading had got before an import was resolved (`Compiler::before_loading`).
pub(in crate::sema) struct BeforeLoading {
    waited: bool,
    first_scope: ScopeId,
}

/// The modules that load quietly, by the name stored bodies have for each as a unit.
#[derive(Default)]
struct UnitNames {
    /// How many modules had an answer in `quiet`, and what units are stored under, when the names
    /// were made.
    made_from: (usize, String),
    entries: HashMap<Arc<str>, EntryPath>,
}

/// The canonical path of a library file. A table hashes and compares it as one piece of text, where
/// it takes a [`Path`] apart.
#[derive(Clone, Debug, Eq)]
pub(in crate::sema) struct EntryPath(Arc<Path>);

impl PartialEq for EntryPath {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_os_str() == other.0.as_os_str()
    }
}

impl std::hash::Hash for EntryPath {
    fn hash<H: std::hash::Hasher>(&self, hasher: &mut H) {
        hasher.write(self.0.as_os_str().as_encoded_bytes());
    }
}

impl std::ops::Deref for EntryPath {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl<P: Into<Arc<Path>>> From<P> for EntryPath {
    fn from(path: P) -> Self {
        Self(path.into())
    }
}

type ModuleKey = (EntryPath, bool);

/// The files whose names a module shows. `None` when one of them was never outlined, which one
/// that was loaded from the start is not.
type Visible = Option<Arc<[Arc<OutlinedFile>]>>;

struct OutlinedFile {
    /// The text, when this compile read it for the outline. A worker that did keeps it with the parse.
    text: Option<Box<[u8]>>,
    acts: bool,
    /// See `Outline::reads` and `Outline::asserts_names`.
    reads: Vec<Read>,
    asserts_names: bool,
    checks_layouts: bool,
    names: Names,
    imports: Vec<OutlinedImport>,
    loads: Vec<EntryPath>,
}

struct OutlinedImport {
    module: ModuleKey,
    /// Its names become names of the module that imports it.
    reexported: bool,
}

impl OutlinedFile {
    /// Whether loading the file does something itself.
    fn acts(file: Option<&Self>) -> bool {
        file.is_none_or(|file| file.acts)
    }
}

impl Outlines {
    /// Whether an import waits for a use.
    fn any_waits(&self) -> bool {
        !self.named.is_empty() || !self.unnamed.is_empty()
    }

    /// Notes that the module `id`, whose canonical entry file is `entry`, is being loaded, with
    /// arguments or without.
    pub(in crate::sema) fn module_loads(&mut self, id: ModuleId, entry: &Path, arguments: bool) {
        let key = (entry.into(), arguments);

        if self.quiet.get(&key) == Some(&true) {
            self.loaded.insert(id);
        }

        if !arguments {
            self.plain.insert(key.0, id);
        }
    }

    /// Notes that `module` has another file.
    pub(in crate::sema) fn file_loads(&mut self, module: ModuleId) {
        self.loaded_files += usize::from(self.loaded.contains(&module));
    }

    /// How many of the modules and files loaded so far are ones that a use loads.
    pub(in crate::sema) fn loaded_on_use(&self) -> usize {
        self.loaded.len() + self.loaded_files
    }

    /// The library files that were read for their outline.
    fn paths(&self) -> impl Iterator<Item = &Path> {
        self.files.keys().map(|path| &**path)
    }

    /// The files whose names the module at `entry` shows: its own and those of the modules it
    /// re-exports.
    fn visible(&self, entry: &EntryPath) -> Visible {
        if let Some(files) = self.visible.borrow().get(entry) {
            return files.clone();
        }

        let mut seen: HashSet<EntryPath> = HashSet::default();
        let mut queue = vec![entry.clone()];
        let mut files = Vec::new();

        while let Some(path) = queue.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }

            let Some(Some(file)) = self.files.get(&path) else {
                return None;
            };

            queue.extend(file.loads.iter().cloned());
            queue.extend(
                file.imports
                    .iter()
                    .filter(|import| import.reexported)
                    .map(|import| import.module.0.clone()),
            );
            files.push(file.clone());
        }

        let files: Visible = Some(files.into());

        self.visible
            .borrow_mut()
            .insert(entry.clone(), files.clone());
        files
    }

    /// The text of the library file at the canonical `path`, when its outline was made from it.
    pub(super) fn text(&self, path: &Path) -> Option<&[u8]> {
        self.files.get(&path.into())?.as_ref()?.text.as_deref()
    }

    /// Whether the module at `entry` may show `name`.
    fn may_declare(&self, entry: &EntryPath, name: Sym) -> bool {
        let key = name_key(name.as_str());

        self.visible(entry)
            .is_none_or(|files| files.iter().any(|file| file.names.may_declare(key)))
    }
}

impl Compiler {
    /// Whether an import of the library may wait for a use: not when the editor, a tool or a
    /// metaprogram can see which modules are loaded, when every declaration is checked, or when an
    /// import can lead to another module than the one it names.
    pub(in crate::sema) fn may_defer_imports(&self) -> bool {
        if self.src.outlines.all_wanted
            || self.ed.is_live()
            || self.options.dead_code() == DeadCode::None
            || self.epochs.code_may_arrive
            || self.src.export_entry.is_some()
            || self.src.import_trace.keeps_going()
        {
            return false;
        }

        let (remapped, provided) = self.import_rules();

        remapped.is_empty() && provided.is_empty()
    }

    /// The files this compile read: its sources, and the library files whose text decided that no
    /// more is loaded. A file may come twice.
    pub fn read_files(&self) -> impl Iterator<Item = &Path> {
        self.src.sources.files().chain(self.src.outlines.paths())
    }

    /// Leaves import `index` of `scope` for the first lookup of a name it may bring in. `false`
    /// when it is to be loaded now.
    pub(in crate::sema) fn defer_import(&mut self, scope: ScopeId, index: usize) -> bool {
        let entry = &self.scope(scope).imports[index];

        if entry.deferred.is_some() {
            return true;
        }

        if entry.module.is_some()
            || entry.loading
            || matches!(
                entry.filter,
                UsingFilter::Map(_) | UsingFilter::Computed { .. }
            )
        {
            return false;
        }

        let (from, import) = (entry.from_scope, entry.import.clone());
        let Some(module) = self.quiet_target(from, &import) else {
            return false;
        };

        self.scope_mut(scope).imports[index].deferred = Some(module);
        self.src.outlines.unnamed.push((scope, index));
        true
    }

    /// Leaves the named import `id` for the first use of its name. `false` when it is to be loaded
    /// now.
    pub(super) fn defer_named_import(&mut self, id: EntityId) -> bool {
        let waits = self.named_import_waits(id);

        if waits {
            self.src.outlines.named.insert(id);
        }

        waits
    }

    /// Whether the named import `id` is to be loaded by the first use of its name.
    fn named_import_waits(&mut self, id: EntityId) -> bool {
        let entity = self.entity(id);
        let EntityKind::Import(import) = &entity.kind else {
            return false;
        };
        let (from, import) = (entity.home, import.clone());

        self.quiet_target(from, &import).is_some()
    }

    /// The named import `id` is used now. Returns whether it waited for that, which one in a
    /// module that `expand_all` has not come to yet does too.
    pub(in crate::sema) fn named_import_used(&mut self, id: EntityId) -> bool {
        self.src.outlines.named.remove(&id)
            || (self.src.outlines.defers && self.named_import_waits(id))
    }

    /// Loads every import that waits, and lets none wait from now on. `false` when none did.
    pub(in crate::sema) fn load_waiting_imports(&mut self) -> Result<bool> {
        if !self.src.outlines.any_waits() {
            return Ok(false);
        }

        self.src.outlines.all_wanted = true;
        self.expand_all()?;
        Ok(true)
    }

    /// Loads what waited for a use.
    pub(super) fn load_deferred_imports(&mut self) -> Result<()> {
        for (scope, index) in std::mem::take(&mut self.src.outlines.unnamed) {
            self.import_module(scope, index)?;
        }

        for id in std::mem::take(&mut self.src.outlines.named) {
            self.resolve_entity(id)?;
        }

        Ok(())
    }

    /// The module of import `index` of `scope`, for a lookup of `name` in it: `Some(None)` when
    /// the import waits and its module does not show the name, so that the lookup goes on without
    /// it. `None` when the import does not wait.
    pub(in crate::sema) fn deferred_import_lacks(
        &self,
        scope: ScopeId,
        index: usize,
        name: Sym,
    ) -> bool {
        let entry = &self.scope(scope).imports[index];

        entry.deferred.as_ref().is_some_and(|module| {
            entry.module.is_none() && !self.src.outlines.may_declare(module, name)
        })
    }

    /// Whether `module` is one whose import may wait: loading it only declares names.
    pub(in crate::sema) fn waited_for_use(&self, module: ModuleId) -> bool {
        self.src.outlines.loaded.contains(&module)
    }

    /// Loads the module that stored bodies know as `unit`, when an import may still wait for it. One
    /// that is imported with arguments is not found.
    pub(in crate::sema) fn load_waiting_unit(&mut self, unit: &str) -> Option<ModuleId> {
        let made_from = (self.src.outlines.quiet.len(), self.unit_cache_key("", &[]));

        if self.src.outlines.units.made_from != made_from {
            let entries = self
                .src
                .outlines
                .quiet
                .iter()
                .filter(|((_, arguments), quiet)| **quiet && !arguments)
                .map(|((entry, _), _)| {
                    let full = self.unit_cache_key(&self.unit_path(entry), &[]);

                    (unit_name_print(&full), entry.clone())
                })
                .collect();

            self.src.outlines.units = UnitNames {
                made_from,
                entries,
            };
        }

        let entry = self.src.outlines.units.entries.get(unit)?.clone();
        let before = self.before_loading(true);
        let module = self
            .load_module_request(&unit_name(&entry), &entry, Vec::new(), Span::NONE, None)
            .ok()?;

        self.loaded(&before).ok()?;
        (self.module_unit_key(module).as_deref() == Some(unit)).then_some(module)
    }

    /// The module of `entry` if it is loaded, by another import when `entry` itself still waits.
    pub(in crate::sema) fn imported_module(&self, entry: &ImportEntry) -> Option<ModuleId> {
        entry.module.or_else(|| {
            self.src
                .outlines
                .plain
                .get(entry.deferred.as_ref()?)
                .copied()
        })
    }

    /// Whether the module that import `entry` waits for may show the members of a `using`.
    pub(in crate::sema) fn deferred_module_is_open(&self, module: &EntryPath) -> bool {
        self.src
            .outlines
            .visible(module)
            .is_none_or(|files| files.iter().any(|file| file.names.open))
    }

    /// The entry file of the module that `import`, written in `from`, names, when the import is
    /// the library's and loading the module only declares names.
    fn quiet_target(&mut self, from: ScopeId, import: &ast::Import) -> Option<EntryPath> {
        let file = self.scope_file(from);

        // A program in the library's folder (a test of a module) is a program all the same.
        if Some(self.scope(from).module) == self.ns.main_module || !self.is_library_file(file) {
            return None;
        }

        let dir = self.file_dir(file);
        let entry = self.outlined_target(&import.source, &dir)?;
        let key = (entry, !import.params.is_empty());

        // One that is loaded already costs nothing to resolve.
        (!self.is_loaded_plainly(&key) && self.is_quiet(&key)).then_some(key.0)
    }

    /// The canonical entry file `source` names from `dir`, a folder of the library.
    fn outlined_target(&mut self, source: &ast::ImportSource, dir: &Path) -> Option<EntryPath> {
        let ast::ImportSource::Module(name) = source else {
            let entry = import_entry(
                &*self.src.fs,
                self.options.import_paths(),
                self.options.package_imports(),
                source,
                dir,
            )?;

            return Some(self.src.canon(&entry).into());
        };

        if BootstrapModule::named(name) == Some(BootstrapModule::RuntimeSupport) {
            let runtime = &self.ns.modules[self.ns.runtime_support?.0 as usize];

            return Some(self.src.canon(runtime.path.as_ref()?).into());
        }

        let known = self.src.outlines.own_modules.get(dir).copied();
        let own = known.unwrap_or_else(|| self.src.fs.is_dir(&dir.join("modules")));

        if known.is_none() {
            self.src.outlines.own_modules.insert(dir.to_path_buf(), own);
        }

        let shared = !own && self.options.package_imports().is_empty();

        if shared && let Some(target) = self.src.outlines.targets.get(name) {
            return target.clone();
        }

        let target: Option<EntryPath> = self
            .find_module(name, dir)
            .map(|entry| self.src.canon(&entry).into());

        if shared {
            self.src
                .outlines
                .targets
                .insert(name.clone(), target.clone());
        }

        target
    }

    /// Whether loading the module `root` only declares names, in it and in the modules it leads to.
    fn is_quiet(&mut self, root: &ModuleKey) -> bool {
        if let Some(&quiet) = self.src.outlines.quiet.get(root) {
            return quiet;
        }

        // Everything the module leads to that has no answer yet, with who asked for it.
        let mut importers: HashMap<ModuleKey, Vec<ModuleKey>> = HashMap::default();
        let mut queue = vec![root.clone()];
        let mut loud = Vec::new();

        importers.insert(root.clone(), Vec::new());

        while let Some(module) = queue.pop() {
            if self.is_loaded_plainly(&module) {
                continue;
            }

            let mut files = vec![module.0.clone()];
            let mut reads = Vec::new();
            let mut at = 0;

            while at < files.len() {
                let file = self.outlined_file(&files[at].clone());

                at += 1;

                if OutlinedFile::acts(file.as_deref()) {
                    loud.push(module.clone());
                }

                let Some(file) = file else {
                    continue;
                };

                // An assert on a parameter's default says nothing of other arguments.
                if module.1 && file.asserts_names {
                    loud.push(module.clone());
                }

                // Layout checks do not wait then (`parks_layout_assert`).
                if file.checks_layouts && self.src.sources.may_export_typed_code() {
                    loud.push(module.clone());
                }

                reads.extend(file.reads.iter().cloned());

                for load in &file.loads {
                    if !files.contains(load) {
                        files.push(load.clone());
                    }
                }

                for import in &file.imports {
                    match self.src.outlines.quiet.get(&import.module) {
                        Some(true) => {}
                        Some(false) => loud.push(module.clone()),
                        None => importers
                            .entry(import.module.clone())
                            .or_insert_with(|| {
                                queue.push(import.module.clone());
                                Vec::new()
                            })
                            .push(module.clone()),
                    }
                }
            }

            if !reads.is_empty() && !self.module_reads_are_inert(&files, &reads) {
                loud.push(module.clone());
            }
        }

        while let Some(module) = loud.pop() {
            if let Some(by) = importers.remove(&module) {
                self.src.outlines.quiet.insert(module, false);
                loud.extend(by);
            }
        }

        self.src
            .outlines
            .quiet
            .extend(importers.into_keys().map(|module| (module, true)));
        self.src.outlines.quiet[root]
    }

    /// Whether what loading the module of `files` asks of names that the file asking does not
    /// declare is answered by constants of the module that run nothing.
    fn module_reads_are_inert(&mut self, files: &[EntryPath], reads: &[Read]) -> bool {
        let Some(target) = self.library_platform(&files[0]) else {
            return false;
        };
        // A file a worker outlined is not kept with its outline.
        let texts: Option<Vec<Cow<'_, [u8]>>> = files
            .iter()
            .map(|file| match self.src.outlines.text(file) {
                Some(text) => Some(Cow::Borrowed(text)),
                None => self.src.fs.read(file).map(Cow::Owned),
            })
            .collect();
        let Some(texts) = texts else {
            return false;
        };
        let texts: Vec<&[u8]> = texts.iter().map(|text| &**text).collect();

        reads_are_inert(&texts, target, reads)
    }

    /// Whether an import of `module` without arguments finds it loaded (or being loaded): what
    /// loading it does has been done.
    fn is_loaded_plainly(&self, (entry, arguments): &ModuleKey) -> bool {
        !arguments
            && self
                .src
                .outlines
                .plain
                .get(entry)
                .is_some_and(|&id: &ModuleId| !self.ns.module_failures.contains_key(&id))
    }

    /// The outline of the library file at the canonical `path`, or `None` when it is not one that
    /// can be read.
    fn outlined_file(&mut self, path: &EntryPath) -> Option<Arc<OutlinedFile>> {
        if let Some(known) = self.src.outlines.files.get(path) {
            return known.clone();
        }

        let file = self.outline(path).map(Arc::new);

        self.src.outlines.files.insert(path.clone(), file.clone());
        file
    }

    fn outline(&mut self, path: &Path) -> Option<OutlinedFile> {
        let target = self.library_platform(path)?;

        let ahead = self.src.ahead.as_ref();
        let (text, outline, names) = if let Some(made) = ahead.and_then(|it| it.outline(path)) {
            self.note_library_file(path, made.library_stamp);
            (None, made.outline, made.names)
        } else {
            self.note_library_file(path, None);

            let text = self.src.fs.read(path)?.into_boxed_slice();
            let (outline, names) = Outline::of(&text, target);

            (Some(text), outline, names)
        };
        let dir = path.parent().unwrap_or(Path::new(""));
        let mut imports = Vec::with_capacity(outline.imports.len());

        for import in &outline.imports {
            let name = (*import.path).into();
            let source = match import.kind {
                ImportKind::Module => ast::ImportSource::Module(name),
                ImportKind::File => ast::ImportSource::File(name),
                ImportKind::Dir => ast::ImportSource::Dir(name),
            };

            imports.push(OutlinedImport {
                module: (self.outlined_target(&source, dir)?, import.arguments),
                reexported: import.reexported,
            });
        }

        let loads = outline
            .loads
            .iter()
            .map(|load| self.src.canon(&dir.join(&**load)).into())
            .collect();

        Some(OutlinedFile {
            text,
            acts: outline.acts,
            reads: outline.reads,
            asserts_names: outline.asserts_names,
            checks_layouts: outline.checks_layouts,
            names,
            imports,
            loads,
        })
    }

    /// What `loaded` has to know about the time before an import is resolved. `waited` says whether
    /// it was left for a use.
    pub(in crate::sema) fn before_loading(&self, waited: bool) -> BeforeLoading {
        BeforeLoading {
            waited,
            first_scope: self.next_scope(),
        }
    }

    /// Finishes what resolving an import loaded.
    ///
    /// It makes the first of the two passes of `expand_all` over the new scopes, except that no
    /// import is loaded: a lookup that cannot run code finds the names under a plain `#if` only once
    /// it is expanded, and passes over an import only once that is known to wait. An import that did
    /// not wait and is loaded while `expand_all` runs is left to that.
    pub(in crate::sema) fn loaded(&mut self, before: &BeforeLoading) -> Result<()> {
        let outlines = &self.src.outlines;

        if !outlines.defers || (outlines.expanding && !before.waited) {
            return Ok(());
        }

        let probing = std::mem::replace(&mut self.epochs.lookup_without_expansion, false);
        let result = self.expand_plain_ifs_of(before.first_scope);

        self.epochs.lookup_without_expansion = probing;
        result
    }

    fn expand_plain_ifs_of(&mut self, first: ScopeId) -> Result<()> {
        let mut next = first.0;

        while let Some(scope) = self.ns.unsettled.range(ScopeId(next)..).next().copied() {
            next = scope.0 + 1;
            self.validate_parameter_contracts(self.scope(scope).module)?;
            self.expand_plain_ifs(scope)?;

            for index in 0..self.scope(scope).imports.len() {
                self.defer_import(scope, index);
            }
        }

        Ok(())
    }
}
