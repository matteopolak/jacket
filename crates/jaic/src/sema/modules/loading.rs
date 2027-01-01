//! Reading source files, loading modules and strings, and creating modules.
use std::borrow::Cow;
use std::path::Path;

use super::filesystem::find_module_in;
use super::libraries::Libraries;
use super::parameters::{is_mark, sets_only};
use crate::diagnostics::Code;
use crate::ide::Recorder;
use crate::sema::Namespaces;
use crate::sema::SourceState;
use crate::sema::scope::{PendingState, ScopeKind};
use crate::sema::{
    Arc, BootstrapModule, Compiler, Diagnostic, FileId, FileInfo, HashSet, Module, ModuleId,
    PathBuf, Result, ScopeId, SourcePath, Span, Sym, TypeId, Value, ast, err,
};

/// A cached source request may be in a recursive load, complete, or failed.
/// Failure must never be mistaken for an already-loaded successful file.
pub(in crate::sema) enum FileLoadState {
    Loading,
    Ready,
    Failed(Box<Diagnostic>),
}

impl Compiler {
    pub(in crate::sema) fn read_source(&mut self, path: &Path, span: Span) -> Result<FileId> {
        self.note_library_file(path, None);

        // Read already, when an outline was made of it.
        let bytes = match self.src.outlines.text(path) {
            Some(bytes) => Cow::Borrowed(bytes),
            None => match self.src.fs.read(path) {
                Some(bytes) => Cow::Owned(bytes),
                None => return Err(Box::new(self.src.unreadable_file(path, span))),
            },
        };

        if let Some((text, lines)) = self.ed.kept_source(path, &bytes) {
            let file = crate::source::SourceFile::with_lines(path.into(), text, lines);
            return Ok(self.src.sources.add_file(file));
        }

        // `from_utf8` checks a word at a time; the lossy form walks every byte.
        // The parse trees kept for later compiles refer to this text (library bodies are parsed
        // from it on first use), so it is not made among this compile's own blocks.
        let text: Arc<str> = crate::placement::long_lived(|| match std::str::from_utf8(&bytes) {
            Ok(text) => text.into(),
            Err(_) => String::from_utf8_lossy(&bytes).into(),
        });
        let file = self.src.sources.add(path, text);
        let source = self.src.sources.get(file);

        self.ed.keep_source(path, &bytes, source);
        Ok(file)
    }

    /// Ties what the module cache writes to `path`, if it is a file of the library: what this
    /// compile makes from it is not used once the file has changed. `stamp` is what the file was
    /// before it was read, when it has been read already.
    pub(super) fn note_library_file(&mut self, path: &Path, stamp: Option<u64>) {
        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };
        let canonical = self.src.canon(path);

        if self.library_platform(&canonical).is_some()
            && let Some(stamp) = stamp.or_else(|| cache.library_stamp(&canonical))
        {
            cache.note_library_file(&canonical, stamp);
        }
    }

    /// Distribution boundary for library-owned helpers, checked before cache hits.
    /// Canonical paths cover relative traversal and native filesystem aliases alike.
    fn check_source_access(&self, path: &Path, span: Span) -> Result<()> {
        if span == Span::NONE
            && (self.ed.is_selected_entry(&self.src.canon(path))
                || self.src.export_entry.as_deref() == Some(&*self.src.canon(path)))
        {
            return Ok(());
        }

        let Some(stdlib) = self.options.stdlib_root() else {
            return Ok(());
        };
        let internal = self.src.canon(&stdlib.join("internal"));

        if !self.src.canon(path).starts_with(&internal) {
            return Ok(());
        }

        let origin = self.src.source_origin(span.file);
        let from_library = self.src.generated.contains(&origin)
            // The declarations of a library jacket builds name the types of the system by the modules behind the public
            // ones, as the standard library does, so that a program can have a `Windows` module of its own.
            || self
                .src
                .sources
                .try_get(origin)
                .is_some_and(|source| self.is_library_path(&self.src.canon(&source.path.to_path())));

        if from_library {
            return Ok(());
        }

        crate::sema::err_help(
            Code::ModuleStandardLibraryInternal,
            span,
            "standard-library internal sources are private",
            "import a public library module instead, such as `#import \"Basic\";`",
        )
    }

    /// `#load` in code a procedure body inserts: the file joins the module, as it does at file
    /// scope, with its path relative to the file the code came from. Loading is idempotent, so a
    /// body checked again (once per instance, say) finds the file already loaded.
    pub(in crate::sema) fn load_from_body(
        &mut self,
        scope: ScopeId,
        path: &str,
        span: Span,
    ) -> Result<()> {
        let module = self.scope(scope).module;
        let full = self.file_dir(self.scope_file(scope)).join(path);

        self.load_file(&full, module, span)
    }

    /// Load a file into `module`, declaring its top-level statements. A file the module already
    /// loaded, or is loading, is skipped.
    pub fn load_file(&mut self, path: &Path, module: ModuleId, span: Span) -> Result<()> {
        self.check_source_access(path, span)?;
        let path = self.src.canon(path);

        self.src.import_trace.edge(span, path.clone());
        let key = (path.clone(), module);

        if let Some(state) = self.src.file_by_path.get(&key) {
            return match state {
                FileLoadState::Loading | FileLoadState::Ready => Ok(()),
                FileLoadState::Failed(error) => Err(error.clone()),
            };
        }

        self.src
            .file_by_path
            .insert(key.clone(), FileLoadState::Loading);
        let result = self.load_file_inner(&path, module, span);
        let state = match &result {
            Ok(()) => FileLoadState::Ready,
            Err(error) => FileLoadState::Failed(error.clone()),
        };

        self.src.file_by_path.insert(key, state);
        result
    }

    fn load_file_inner(&mut self, path: &Path, module: ModuleId, span: Span) -> Result<()> {
        self.check_not_stopped(span)?;

        if let Some(replayed) = self.replay_loaded(path, module) {
            return replayed;
        }

        let parsing = crate::progress::enter(crate::progress::Phase::Parsing);

        if self.ed.allows_parse_ahead()
            && let Some(prepared) = self.src.ahead.as_ref().and_then(|a| a.claim(path))
        {
            self.note_library_file(path, prepared.library_stamp());

            let (text, tree) = prepared.into_parts();
            let file = self.src.sources.add(path, text);
            let (ast, lexed) = tree.finish(file);

            drop(parsing);
            crate::progress::file_loaded();

            let declared = self.declare_loaded(path, module, file, &ast);

            if let Some(lexed) = lexed {
                self.marks_keep_lexed(file, lexed);
            }

            self.marks_keep(file, ast);

            return declared;
        }

        let file = self.read_source(path, span)?;
        let text = self.src.sources.get(file).text.clone();
        let platform = self.library_platform(path);
        let shared;
        let mut own = None;
        let ast = if let Some(parsed) = self.ed.parse(path, file, platform, &text) {
            shared = parsed;
            &shared.file
        } else {
            let parsed = match platform {
                Some(target) => crate::parser::parse_file_for_target(file, &text, target),
                // A program's own file, when the lint rules want it again afterwards.
                None => match self.marks_parse(file, &text) {
                    Some(parsed) => parsed,
                    None => crate::parser::parse_file(file, &text),
                },
            }
            .map_err(Box::new)?;

            if let Some(ahead) = self.src.ahead.as_ref() {
                ahead.discover(&parsed, path);
            }

            own.insert(parsed)
        };

        drop(parsing);
        crate::progress::file_loaded();
        let declared = self.declare_loaded(path, module, file, ast);

        if let Some(own) = own {
            self.marks_keep(file, own);
        }

        declared
    }

    /// Enter the parsed file `file` (read from `path`) into `module`.
    fn declare_loaded(
        &mut self,
        path: &Path,
        module: ModuleId,
        file: FileId,
        ast: &ast::File,
    ) -> Result<()> {
        let module_scope = self.ns.modules[module.0 as usize].scope;
        let file_scope = self.new_scope(ScopeKind::File, Some(module_scope), module, Some(file));

        self.src.add_file(FileInfo {
            id: file,
            path: SourcePath::File(path.to_path_buf()),
            module,
            scope: file_scope,
        });
        self.ns.modules[module.0 as usize].files.push(file);
        self.report_parsed_leniencies(module, &ast.lenient);
        self.declare_stmts(module_scope, file_scope, &ast.stmts, ast::ScopeKind::Export)?;
        Ok(())
    }

    /// The canonical folders of the standard library and of the libraries jacket builds (`libraries.rs`).
    fn library_roots(&self) -> &[PathBuf] {
        self.src.library_roots.get_or_init(|| {
            self.options
                .stdlib_root()
                .map(Path::to_path_buf)
                .into_iter()
                .chain(self.libraries().folders())
                .map(|dir| self.src.canon(&dir))
                .collect()
        })
    }

    /// Whether the file at the canonical `path` is the standard library's or a library's that jacket builds.
    pub(in crate::sema) fn is_library_path(&self, path: &Path) -> bool {
        self.library_roots()
            .iter()
            .any(|root| path.starts_with(root))
    }

    /// The platform to read `path` for when it belongs to the library, whose dead
    /// file-level `#if` branches are then skipped while parsing. User code is parsed in full, so
    /// a syntax error in code the target does not build is still reported.
    pub(in crate::sema) fn library_platform(
        &mut self,
        path: &Path,
    ) -> Option<crate::parser::PlatformTarget> {
        if !self.is_library_path(path) {
            return None;
        }

        Some(crate::parser::PlatformTarget {
            os: crate::target::os_member(self.options.os()),
            cpu: crate::target::cpu_member(self.options.cpu()),
            architecture: crate::target::architecture_member(
                self.options.cpu(),
                self.options.layout().ptr_bytes() as u32,
            ),
        })
    }

    /// Returns the directory of the file that the source `file` came from, for relative paths. Empty when the path has no parent.
    pub fn file_dir(&self, file: FileId) -> PathBuf {
        let path = self
            .src
            .sources
            .get(self.src.source_origin(file))
            .path
            .to_path();
        path.parent().map_or_default(Path::to_path_buf)
    }

    /// Whether the file of `span` lies in the folder of `module`, at any depth: the module's own
    /// tools and tests. A module that is a single file, or has none, has no folder.
    pub(in crate::sema) fn in_module_folder(&self, span: Span, module: ModuleId) -> bool {
        let Some(entry) = &self.ns.modules[module.0 as usize].path else {
            return false;
        };

        if entry.file_name() != Some("module.jai".as_ref()) {
            return false;
        }

        let file = self.src.source_origin(span.file);
        let Some(path) = self.src.sources.get(file).path.as_file() else {
            return false;
        };
        let entry = self.src.canon(entry);

        // By whole components of the real paths: `Foo_Bar/` is not in `Foo/`.
        entry
            .parent()
            .is_some_and(|folder| self.src.canon(path).starts_with(folder))
    }

    /// Create a module and load its entry file.
    pub fn load_module(
        &mut self,
        name: &str,
        entry: &Path,
        params: Vec<(Sym, Value, TypeId)>,
        span: Span,
    ) -> Result<ModuleId> {
        self.load_module_request(name, entry, params, span, None)
    }

    pub(super) fn load_module_request(
        &mut self,
        name: &str,
        entry: &Path,
        params: Vec<(Sym, Value, TypeId)>,
        span: Span,
        import: Option<&ast::Import>,
    ) -> Result<ModuleId> {
        self.check_source_access(entry, span)?;

        if self.src.import_trace.keeps_going() {
            self.src.import_trace.edge(span, self.src.canon(entry));
        }

        // Jai identifies an instance by the argument list as written. Reordering
        // named arguments creates another instance, even when the effective values match.
        // Keep positional names and explicit/default argument differences in the key too.
        let key = (self.src.canon(entry), params.clone());

        if let Some(&id) = self.ns.module_cache.get(&key) {
            if let Some(import) = import {
                self.validate_or_queue_import_groups(id, import)?;
            }

            return self.ns.module_load_result(id);
        }

        // Program parameters (`#import "Basic"()(MEMORY_DEBUGGER=true)`) configure the
        // one instance every importer shares.
        if !params.is_empty()
            && let Some(id) = self.program_instance(&key.0, &params, span, import)?
        {
            return self.ns.module_load_result(id);
        }

        // A plain `#import "M"` joins an instance already configured elsewhere
        // (`#import "Basic"()(MEMORY_DEBUGGER=true)` in the program applies to all), but not
        // one whose ordinary parameters were set: that is another instance of the module.
        if params.is_empty()
            && let Some(id) = self
                .ns
                .module_cache
                .iter()
                .filter(|((path, _), _)| *path == key.0)
                .map(|(_, &id)| id)
                .filter(|id| {
                    let m = &self.ns.modules[id.0 as usize];
                    sets_only(&m.params, &m.program_params)
                })
                .min_by_key(|id| id.0)
        {
            return self.ns.module_load_result(id);
        }

        let stored = self.stored_unit(entry, &params);
        let id = ModuleId(self.ns.modules.len() as u32);
        let scope = self.new_scope(ScopeKind::Module, Some(self.ns.root_scope), id, None);

        crate::progress::module_created();
        self.src
            .outlines
            .module_loads(id, &key.0, !key.1.is_empty());
        self.ns.modules.push(Module {
            loading: true,
            argument_span: span,
            argument_imports: import.cloned().map(Arc::new).into_iter().collect(),
            arguments_validated: false,
            name: name.to_string(),
            path: Some(entry.to_path_buf()),
            scope,
            params,
            param_entities: Vec::new(),
            statements: 0,
            program_params: Vec::new(),
            parameter_contracts: Vec::new(),
            exported_usings: Vec::new(),
            exported_using_imports: Vec::new(),
            member_using_imports: Vec::new(),
            using_modules: Vec::new(),
            imported: Vec::new(),
            files: Vec::new(),
        });
        self.ns.module_cache.insert(key, id);
        let loaded = crate::memory_limit::track_units(|| match stored {
            Some(records) => self.import_files(id, records, entry),
            None => self.load_file(entry, id, span),
        });

        self.ns.modules[id.0 as usize].loading = false;

        if let Err(error) = loaded {
            self.ns.module_failures.insert(id, error.clone());
            return Err(error);
        }

        self.apply_program_params(id);

        if self
            .scope(scope)
            .pending
            .iter()
            .all(|p| p.state == PendingState::Done)
            && let Err(error) = self.validate_module_arguments(id, span)
        {
            self.ns.module_failures.insert(id, error.clone());
            return Err(error);
        }

        Ok(id)
    }

    /// Bind each written argument to one declared slot. Library provenance does
    /// not relax this contract; excess positions and duplicate bindings are errors.
    pub(in crate::sema) fn validate_module_arguments(
        &mut self,
        id: ModuleId,
        span: Span,
    ) -> Result<()> {
        let module = &self.ns.modules[id.0 as usize];

        if module.arguments_validated {
            return Ok(());
        }

        // The import that wrote the arguments; `span` may be the `#module_parameters` that
        // asked.
        let span = if module.argument_span == Span::NONE {
            span
        } else {
            module.argument_span
        };
        let mut used = HashSet::default();

        for (name, ..) in &module.params {
            if is_mark(*name) {
                continue;
            }

            let position = if let Some(position) = name.as_str().strip_prefix('$') {
                position
                    .parse::<usize>()
                    .ok()
                    .filter(|&p| p < module.param_entities.len())
            } else {
                module
                    .param_entities
                    .iter()
                    .position(|&id| self.entity(id).name == *name)
            };
            let Some(position) = position else {
                return err(
                    Code::ModuleParameterInvalid,
                    span,
                    format!("argument `{name}` is not a parameter of this module"),
                );
            };

            if !used.insert(position) {
                return err(
                    Code::ModuleParameterInvalid,
                    span,
                    format!(
                        "module parameter `{}` is supplied more than once",
                        self.entity(module.param_entities[position]).name
                    ),
                );
            }
        }

        self.ns.modules[id.0 as usize].arguments_validated = true;
        Ok(())
    }

    /// Find `Name.jai` or `Name/module.jai` on the import path (and next to `from_dir`).
    pub fn find_module(&self, name: &str, from_dir: &Path) -> Option<PathBuf> {
        // The public protocol name denotes the selected bootstrap even when a local
        // module happens to have that name. Otherwise its types and storage diverge.
        if BootstrapModule::named(name) == Some(BootstrapModule::Preload)
            && let Some(preload) = &self.options.preload()
        {
            return Some(preload.clone());
        }

        find_module_in(
            &*self.src.fs,
            self.options.import_paths(),
            self.options.package_imports(),
            name,
            from_dir,
        )
        .or_else(|| self.built_library(name, from_dir))
    }

    /// A library jacket builds, found after the import path.
    fn built_library(&self, name: &str, from_dir: &Path) -> Option<PathBuf> {
        self.libraries().find(&*self.src.fs, name, from_dir)
    }

    pub(in crate::sema) fn libraries(&self) -> Libraries<'_> {
        Libraries {
            bindings: self.options.bindings(),
            stdlib: self.options.stdlib_root(),
            target: self.options.target(),
        }
    }

    /// Where the runtime's entry file is, on the import path.
    pub fn runtime_support_entry(&self) -> Option<PathBuf> {
        self.find_module(BootstrapModule::RuntimeSupport.name(), Path::new(""))
    }

    /// A fresh module with no files yet.
    pub fn new_module(
        &mut self,
        name: &str,
        path: Option<PathBuf>,
        params: Vec<(Sym, Value, TypeId)>,
    ) -> ModuleId {
        let id = ModuleId(self.ns.modules.len() as u32);
        let scope = self.new_scope(ScopeKind::Module, Some(self.ns.root_scope), id, None);

        self.ns.modules.push(Module {
            loading: false,
            argument_span: Span::NONE,
            argument_imports: Vec::new(),
            arguments_validated: false,
            name: name.into(),
            path,
            scope,
            params,
            param_entities: Vec::new(),
            statements: 0,
            program_params: Vec::new(),
            parameter_contracts: Vec::new(),
            exported_usings: Vec::new(),
            exported_using_imports: Vec::new(),
            member_using_imports: Vec::new(),
            using_modules: Vec::new(),
            imported: Vec::new(),
            files: Vec::new(),
        });
        id
    }

    /// Add source text (an `#import,string` or a workspace build string) as a
    /// file of `module`. `label` names it in diagnostics, written inside angle brackets.
    pub fn load_string(&mut self, label: &str, source: &str, module: ModuleId) -> Result<()> {
        let scope = self.ns.modules[module.0 as usize].scope;
        self.load_string_in_scope(label, source, scope)
    }

    pub(in crate::sema) fn load_string_in_scope(
        &mut self,
        label: &str,
        source: &str,
        target: ScopeId,
    ) -> Result<()> {
        self.load_string_from(label, source, target, false)
    }

    /// `load_string_in_scope`; `generated` says jaic wrote the text itself, which lets it import the
    /// standard library's internal modules.
    pub(in crate::sema) fn load_string_from(
        &mut self,
        label: &str,
        source: &str,
        target: ScopeId,
        generated: bool,
    ) -> Result<()> {
        self.ct.interp.invalidate_callable_inspections();
        let module = self.scope(target).module;
        let name = SourcePath::virtual_source(label);
        let file = self.src.sources.add(name.clone(), source.into());

        if generated {
            self.src.generated.insert(file);
        }

        let mut origin_scope = Some(target);

        while let Some(scope) = origin_scope {
            if let Some(origin) = self.scope(scope).file {
                let source = self.src.source_origin(origin);

                self.src.origins.insert(file, source);

                break;
            }

            origin_scope = self.scope(scope).parent;
        }

        let ast = crate::parser::parse_file(file, source).map_err(Box::new)?;

        self.diag.dependencies.source_scopes.insert(file, target);
        let file_scope = self.new_scope(ScopeKind::File, Some(target), module, Some(file));

        self.src.add_file(FileInfo {
            id: file,
            path: name,
            module,
            scope: file_scope,
        });
        self.ns.modules[module.0 as usize].files.push(file);
        self.declare_stmts(target, file_scope, &ast.stmts, ast::ScopeKind::Export)?;
        Ok(())
    }
}

impl Namespaces {
    pub(super) fn module_load_result(&self, id: ModuleId) -> Result<ModuleId> {
        match self.module_failures.get(&id) {
            Some(error) => Err(error.clone()),
            None => Ok(id),
        }
    }
}

impl SourceState {
    fn source_origin(&self, file: FileId) -> FileId {
        self.origins.get(&file).copied().unwrap_or(file)
    }
}
