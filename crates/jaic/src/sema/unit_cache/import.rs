//! `import_unit`: declare a unit from its records instead of parsing and resolving it
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! The unit's statements are read again one at a time from the byte ranges the records keep,
//! into this compile's own files, and declared by the code that declares them from source, so
//! what declaring does besides making the entity is done as it is for an uncached unit. An
//! entity whose answer the records hold in a form this part reads (an integer, boolean or
//! string constant) starts resolved; every other entity starts unresolved and resolves from its
//! syntax when something asks, as for an uncached unit.
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::export::unit_name;
use super::records::{
    Answer, EntityRecord, Outcome, ScopeSlot, ScopeStatement, SpanRecord, StatementKind, SymValue,
    TypeRef, UnitRecords,
};
use crate::filesystem::FileSystem;
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::sema::modules::module_listed;
use crate::sema::scope::{EntityId, EntityState, Resolved, ScopeKind};
use crate::sema::{
    Compiler, FileInfo, ModuleId, Result, ScopeId, SourcePath, Span, TypeId, Value, ast,
};

impl Compiler {
    /// Makes the module for the unit `records` describe, whose entry file is `entry`, and
    /// declares its statements. A later `#import` of `entry` finds the module.
    pub fn import_unit(&mut self, records: &UnitRecords, entry: &Path) -> Result<ModuleId> {
        let name = unit_name(entry);
        let Some(params) = self.unit_param_values(&records.unit.params) else {
            return crate::sema::err(
                crate::diagnostics::Code::InternalError,
                Span::NONE,
                "internal compiler error: a stored unit's parameters cannot be read back",
            );
        };
        let module = self.new_module(&name, Some(entry.to_path_buf()), params.clone());
        let key = (self.src.canon(entry), params);

        self.ns.module_cache.insert(key, module);
        self.import_files(module, Arc::new(records.clone()), entry)?;
        self.apply_program_params(module);
        Ok(module)
    }

    /// The records of the unit whose entry file is `entry`: from the store `-dev_unit_store`
    /// names, if there are any and they are the bytes of a unit of that name, or else from the
    /// process's [`UnitCache`](super::UnitCache) when the library is in the state it was made in.
    pub(in crate::sema) fn stored_unit(
        &mut self,
        entry: &Path,
        params: &[(Sym, Value, TypeId)],
    ) -> Option<Arc<UnitRecords>> {
        if self.options.unit_store.is_none() && self.options.unit_cache.is_none() {
            return None;
        }

        let unit = self.unit_path(entry);
        let key = self.unit_params(params)?;

        if let Some(store) = self.options.unit_store.as_deref() {
            let bytes = self.src.fs.read(&super::store_file(store, &unit, &key))?;
            let records = super::codec::decode(&bytes)?;

            return (records.unit.path == unit
                && records.unit.params == key
                && !records.files.is_empty())
            .then(|| Arc::new(records));
        }

        let cache = self.options.unit_cache.clone()?;
        let epoch = self.library_epoch()?;

        self.library_platform(entry)?;

        let found = cache.get(&self.unit_cache_key(&unit, &key), epoch);

        match found {
            super::Lookup::Records(records) => {
                self.count_use(|u| u.hit += 1);
                self.note_unit_files_read(&records, entry);
                Some(records)
            }
            super::Lookup::Refused => {
                self.count_use(|u| u.refused += 1);
                None
            }
            super::Lookup::Missing => {
                self.count_use(|u| u.miss += 1);
                None
            }
        }
    }

    /// What a unit's records were made under: the target and the options the export compile
    /// read, the folders `#import` searches and the libraries it finds.
    pub(in crate::sema) fn unit_cache_key(
        &self,
        unit: &str,
        params: &[(String, super::records::SymValue)],
    ) -> String {
        let o = &self.options;
        // What the compile never changes is written once; the rest is read each time, because the
        // program's own `#run`s change it.
        let target = self.unit_key_target.get_or_init(|| {
            format!(
                "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                (o.os, o.cpu, o.host, o.abi),
                o.layout,
                (o.long_double, o.own_long_double, o.msvc),
                (o.import_paths.as_slice(), &o.preload, &o.preload_stdlib),
                (
                    o.runtime_support,
                    o.runtime_entry_point,
                    o.runtime_initialization
                ),
                o.backtrace_on_crash,
                (o.debug_info, o.keep_expression_types),
                (
                    &o.bindings,
                    self.replaced_library_modules(),
                    self.libraries().state(&*self.src.fs),
                ),
            )
        });

        // What the compile may change between calls, as a hash.
        let mut print = crate::fingerprint::Fingerprint::new("unit options");

        (
            o.temporary_storage_size,
            o.stack_trace,
            o.array_bounds_check,
            o.null_pointer_check,
            o.arithmetic_overflow_check,
            o.cast_bounds_check,
            o.dead_code,
            &o.entry_point,
            o.defer_library_bodies,
        )
            .hash(&mut print);

        let (remaps, provided) = self.import_rules();

        if !(remaps.is_empty() && provided.is_empty()) {
            format!("{remaps:?} {provided:?}").hash(&mut print);
        }

        format!("{unit}\0{params:?}\0{target}\0{:032x}", print.finish128())
    }

    /// The modules of the library that a folder searched before it has one of the same name as
    /// (up to case): the library's own files import that one.
    fn replaced_library_modules(&self) -> Vec<PathBuf> {
        let Some(root) = self.options.stdlib_root() else {
            return Vec::new();
        };
        let mut replaced = Vec::new();

        for dir in &*self.options.import_paths {
            if !dir.starts_with(root) {
                note_replaced(&*self.src.fs, dir, root, &mut replaced);
            }
        }

        replaced
    }

    /// Notes that `importer` imports `imported`, which may take it, and each module that imports
    /// it, out of what the state of the library says (`beyond_library`).
    pub(in crate::sema) fn note_import_beyond_library(
        &mut self,
        importer: ModuleId,
        imported: ModuleId,
    ) {
        if self.options.unit_cache.is_none() || self.pr.beyond_library.contains(&importer) {
            return;
        }

        let outside = self.pr.beyond_library.contains(&imported)
            || self.module_is_of_library(imported) == Some(false);

        if !outside || self.module_is_of_library(importer) != Some(true) {
            return;
        }

        let mut found = vec![importer];

        while let Some(module) = found.pop() {
            if !self.pr.beyond_library.insert(module) {
                continue;
            }

            for at in 0..self.ns.modules.len() {
                let by = ModuleId(at as u32);

                if self.ns.modules[at].imported.contains(&module)
                    && self.module_is_of_library(by) == Some(true)
                {
                    found.push(by);
                }
            }
        }
    }

    /// Whether `module` is one of the library, or `None` for one with no file of its own.
    fn module_is_of_library(&mut self, module: ModuleId) -> Option<bool> {
        let path = self.ns.modules[module.0 as usize].path.clone()?;
        let real = self.src.canon(&path);

        Some(self.library_platform(&real).is_some())
    }

    /// A compile that declared a unit from memory did not read its files, so the file system is
    /// asked about each: a file system that follows what was read (an editor's) then knows the
    /// compile depends on them.
    fn note_unit_files_read(&mut self, records: &UnitRecords, entry: &Path) {
        let dir = self.src.canon(entry.parent().unwrap_or(Path::new("")));

        for file in &records.files {
            let path = self.src.canon(&dir.join(&file.path));

            self.src.fs.stamp(&path);
        }
    }

    /// Declares the files of `records` into `module`: the entry file, then the files it loads
    /// where it loads them.
    pub(in crate::sema) fn import_files(
        &mut self,
        module: ModuleId,
        records: Arc<UnitRecords>,
        entry: &Path,
    ) -> Result<()> {
        let dir = self.src.canon(entry.parent().unwrap_or(Path::new("")));
        let done = vec![false; records.files.len()];
        let scopes = vec![None; records.files.len()];
        let paths = records
            .files
            .iter()
            .map(|f| self.src.canon(&dir.join(&f.path)))
            .collect();
        let mut declared: HashMap<SpanRecord, Vec<usize>> = HashMap::default();

        for (at, entity) in records.entities.iter().enumerate() {
            if let Some(range) = entity.declaration {
                declared.entry(range).or_default().push(at);
            }
        }

        let mut replay = Replay {
            records,
            module,
            paths,
            declared,
            done,
            scopes,
        };

        let result = self.replay_file(&mut replay, 0);

        self.ns.replays.insert(module, replay);
        result
    }

    /// Declares the file at `path` of `module` from the records the module was imported from, if
    /// there are any and they have the file: a file a conditional item loads, after the unit
    /// was imported. `None` when the file is to be read from source.
    pub(in crate::sema) fn replay_loaded(
        &mut self,
        path: &Path,
        module: ModuleId,
    ) -> Option<Result<()>> {
        let mut replay = self.ns.replays.remove(&module)?;
        let result = replay
            .paths
            .iter()
            .position(|p| p == path)
            .map(|at| self.replay_file(&mut replay, at));

        self.ns.replays.insert(module, replay);
        result
    }

    /// Declares file `at` of the unit as a load of it would: its scope, then its statements in
    /// order, a `#load` declaring the file it names in its place.
    fn replay_file(&mut self, replay: &mut Replay, at: usize) -> Result<()> {
        if std::mem::replace(&mut replay.done[at], true) {
            return Ok(());
        }

        let records = Arc::clone(&replay.records);
        let record = &records.files[at];
        let module = replay.module;
        let module_scope = self.ns.modules[module.0 as usize].scope;
        let path = replay.paths[at].clone();
        let canonical = path.clone();

        self.src.file_by_path.insert(
            (canonical, module),
            crate::sema::modules::FileLoadState::Ready,
        );
        let file = self.read_source(&path, Span::NONE)?;
        let file_scope = self.new_scope(ScopeKind::File, Some(module_scope), module, Some(file));

        replay.scopes[at] = Some(file_scope);
        self.src.add_file(FileInfo {
            id: file,
            path: SourcePath::File(path.clone()),
            module,
            scope: file_scope,
        });
        self.ns.modules[module.0 as usize].files.push(file);

        let text = self.src.sources.get(file).text.clone();
        let target = self.library_platform(&path);
        let mut vis = ast::ScopeKind::Export;
        let stubs = target.map(|t| crate::parser::StubSource::new(text.clone(), file, t));

        for statement in &record.statements {
            let range = statement.range.start as usize..statement.range.end as usize;
            // The place the statement has in the unit's source, as declaring it from source gives.
            let order = self.statement_order(module_scope, 0);

            match statement.kind {
                StatementKind::Scope(kind) => {
                    vis = match kind {
                        ScopeStatement::File => ast::ScopeKind::File,
                        ScopeStatement::Export => ast::ScopeKind::Export,
                        ScopeStatement::Module => ast::ScopeKind::Module,
                    };
                }
                StatementKind::Checked => {}
                StatementKind::Load(index) => self.replay_file(replay, index as usize)?,
                StatementKind::Declaration | StatementKind::Directive => {
                    let stmt = match (&statement.stub, &stubs) {
                        (Some(shape), Some(source)) => crate::parser::stub_stmt(source, shape),
                        _ => crate::parser::parse_decl_range_in(
                            file,
                            &text,
                            range,
                            target,
                            statement.nested,
                        )
                        .map_err(Box::new)?,
                    };

                    self.in_statement(order, module_scope, file_scope, |c| {
                        c.declare_stmt(module_scope, file_scope, &stmt, vis)
                    })?;

                    if statement.kind == StatementKind::Declaration {
                        for &at in replay.declared.get(&statement.range).into_iter().flatten() {
                            self.preset_entity(&records.entities[at], module_scope, &replay.scopes);
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Gives the entity `record` describes its answer, when the record holds one this part
    /// reads. The entity is found by name, ordinal and where it sits; one that is not where the
    /// record says (or whose declaration is not the one recorded) stays unresolved.
    fn preset_entity(
        &mut self,
        record: &EntityRecord,
        module_scope: ScopeId,
        files: &[Option<ScopeId>],
    ) {
        let scope = match record.scope {
            ScopeSlot::Module => module_scope,
            ScopeSlot::File(at) => match files[at as usize] {
                Some(scope) => scope,
                None => return,
            },
        };
        let Some(id) = self
            .scope_names(scope, Sym::intern(&record.name))
            .and_then(|ids| ids.get(record.ordinal as usize).copied())
        else {
            return;
        };

        if !self.is_recorded_decl(id, record) {
            return;
        }

        let Outcome::Resolved(Answer::Const {
            value,
            ty,
        }) = &record.outcome
        else {
            return;
        };
        let (Some(value), Some(ty)) = (scalar_value(value), scalar_type(ty)) else {
            return;
        };

        self.entity_mut(id).untyped_const = record.untyped_const;
        self.entity_mut(id).own_type = record.own_type;
        self.entity_mut(id).complement = record.complement;
        self.entity_mut(id).written = record.written.map(|n| self.ty.written.add(n));
        self.entity_mut(id).state = EntityState::Done(Resolved::Const {
            value,
            ty,
        });
    }

    /// Whether entity `id` is the one `record` names: the same name span and the same place in
    /// its declaration, and a declaration with nothing a resolution would do besides answer.
    fn is_recorded_decl(&self, id: EntityId, record: &EntityRecord) -> bool {
        let e = self.entity(id);
        let crate::sema::scope::EntityKind::Decl {
            decl,
            index,
        } = &e.kind
        else {
            return false;
        };

        *index as u32 == record.index
            && decl.notes.is_empty()
            // Converting an untyped float to a declared `float32` can warn, which presetting
            // would skip: such a constant resolves from source.
            && (decl.ty.is_none() || !matches!(record.outcome, Outcome::Resolved(Answer::Const { value: SymValue::Float(..), .. })))
            && record
                .span
                .is_some_and(|s| s.start == e.span.start && s.end == e.span.end)
    }
}

/// The compile-time value for a record this part reads: an integer, float, boolean or string.
fn scalar_value(value: &SymValue) -> Option<Value> {
    match value {
        SymValue::Int(v) => Some(Value::Int(*v)),
        SymValue::Bool(v) => Some(Value::Bool(*v)),
        SymValue::Float(bits, flags) => Some(Value::Float(
            f64::from_bits(*bits),
            crate::lexer::FloatLiteralPrecision {
                defaults_to_float64: flags.defaults_to_float64,
                requires_float64: flags.requires_float64,
                requires_float64_due_to_significant_digits: flags.requires_float64_for_digits,
            },
        )),
        SymValue::String(v) => Some(Value::String(v.as_slice().into())),
        _ => None,
    }
}

fn scalar_type(ty: &TypeRef) -> Option<TypeId> {
    match ty {
        TypeRef::Bool => Some(TypeId::BOOL),
        TypeRef::Float {
            bits: 32,
        } => Some(TypeId::F32),
        TypeRef::Float {
            bits: 64,
        } => Some(TypeId::F64),
        TypeRef::String => Some(TypeId::STRING),
        TypeRef::Int {
            bits,
            signed,
        } if matches!(bits, 8 | 16 | 32 | 64) => Some(crate::types::Types::int(*bits, *signed)),
        _ => None,
    }
}

/// What replaying a unit's files keeps between them.
pub(in crate::sema) struct Replay {
    records: Arc<UnitRecords>,
    module: ModuleId,
    /// The canonical path of each file.
    paths: Vec<std::path::PathBuf>,
    /// The entities each declaration statement makes, by where it is written.
    declared: HashMap<SpanRecord, Vec<usize>>,
    /// Which files were declared, and the scope of each.
    done: Vec<bool>,
    scopes: Vec<Option<ScopeId>>,
}

/// Adds to `replaced` each module below `dir` that the library has too, below its folder
/// `library`, as the path there.
fn note_replaced(fs: &dyn FileSystem, dir: &Path, library: &Path, replaced: &mut Vec<PathBuf>) {
    let own = fs.list_dir(dir);

    if own.is_empty() {
        return;
    }

    for (entry, is_dir) in fs.list_dir(library) {
        for (name, own_is_dir) in &own {
            let stem = |name: &str| name.strip_suffix(".jai").unwrap_or(name).to_lowercase();

            if stem(name) != stem(&entry) {
                continue;
            }

            let at = library.join(&entry);

            if module_listed(fs, dir, name, *own_is_dir).is_some() {
                replaced.push(at.clone());
            }

            // The name of a module may have a `/`.
            if is_dir && *own_is_dir {
                note_replaced(fs, &dir.join(name), &at, replaced);
            }
        }
    }
}
