//! `export_unit`: declare one unit in a compile of its own and write its records
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! The export compile loads only the unit, with the target and options of the compile that asked,
//! and resolves every declaration of its module and file scopes. It checks no procedure bodies.
//! The records depend on the unit and those options alone, not on which program asked.
use std::collections::BTreeMap;
use std::path::Path;

use jaic_syntax::ast;

use super::records::{
    Answer, DiagnosticRecord, EntityRecord, EntityRef, FileRecord, FloatFlags, Outcome,
    ParamRecord, ScopeSlot, ScopeStatement, SignatureRecord, SpanRecord, StatementKind,
    StatementRecord, SymReloc, SymTarget, SymValue, TemplateKind, TemplateShape, UnitRecords,
    UnitRef,
};
use crate::diagnostics::{Diagnostic, Severity};
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::value::{PolyStructId, Value};
use crate::sema::{
    Compiler, ModuleId, Options, ProcId, ProgramSource, Reason, ScopeId, SharedFs, Span, TypeId,
};
use crate::types::TypeKind;

mod types;

/// Why a unit has no records.
#[derive(Debug)]
pub enum ExportError {
    /// The unit has an error outside any declaration (in its imports, an `#if` condition or a
    /// `#run` at top level), or could not be loaded.
    Unit(Box<Diagnostic>),
    /// Something in the unit cannot be written: it is marked `unserializable` and rerun.
    Unserializable {
        unit: String,
        detail: String,
    },
    /// The detector marked the unit for another reason.
    Rerun {
        unit: String,
        reasons: Vec<(Reason, String)>,
    },
    /// A kind of declaration the records cannot hold.
    Unsupported(String),
}

impl ExportError {
    /// Why the unit is not stored, in one line.
    pub fn describe(&self) -> String {
        match self {
            ExportError::Unit(d) => format!("an error outside any declaration: {}", d.message),
            ExportError::Unserializable {
                detail, ..
            } => format!("cannot be written: {detail}"),
            ExportError::Rerun {
                reasons, ..
            } => reasons
                .iter()
                .map(|(r, d)| format!("rerun {} ({d})", r.code()))
                .collect::<Vec<_>>()
                .join("; "),
            ExportError::Unsupported(what) => what.clone(),
        }
    }

    /// The lines `-cache_stats` prints for the unit when it would be rerun.
    pub fn reasons(&self) -> Option<Vec<String>> {
        let line = |reason: Reason, detail: &str, unit: &str| {
            format!("rerun {} ({detail}) {unit}", reason.code())
        };

        match self {
            ExportError::Unserializable {
                unit,
                detail,
            } => Some(vec![line(Reason::Unserializable, detail, unit)]),
            ExportError::Rerun {
                unit,
                reasons,
            } => Some(reasons.iter().map(|(r, d)| line(*r, d, unit)).collect()),
            _ => None,
        }
    }
}

/// Declares the unit whose entry file is `entry` in a `Compiler` of its own and returns its records.
pub fn export_unit(
    options: Options,
    fs: SharedFs,
    entry: &Path,
) -> Result<UnitRecords, ExportError> {
    export_unit_with(options, fs, entry, Vec::new())
}

/// `export_unit` for the instance of the unit that `params` configure.
pub fn export_unit_with(
    options: Options,
    fs: SharedFs,
    entry: &Path,
    params: Vec<(Sym, Value, TypeId)>,
) -> Result<UnitRecords, ExportError> {
    let mut compiler = Compiler::new(options, fs);

    compiler
        .begin_sources(&[ProgramSource::String(String::new())])
        .map_err(ExportError::Unit)?;
    compiler.src.export_entry = Some(compiler.src.canon(entry));
    let name = unit_name(entry);
    let module = compiler
        .load_module(&name, entry, params, Span::NONE)
        .map_err(ExportError::Unit)?;

    compiler.settle_parsed().map_err(ExportError::Unit)?;
    compiler.export_records(module, true)
}

impl Compiler {
    /// Makes the records of the library units this compile declared from source, from this
    /// compile: its modules are declared already, with what they load, so nothing is loaded
    /// again (a compile of each unit alone loads what the unit imports once more).
    ///
    /// `errors` are those of a compile that went on past them, as the editor's does: a module
    /// with one is not kept, since a compile replaying its records would not fail again.
    ///
    /// ```text
    /// let errors = check(&mut compiler);
    /// compiler.fill_unit_cache(&errors);
    /// ```
    pub fn fill_unit_cache(&mut self, errors: &[Diagnostic]) {
        self.mark_failed_units(errors);
        self.fill_units(true, None);
    }

    /// [`Self::fill_unit_cache`] writing what this compile resolved of each unit and no more: a
    /// name that nothing asked for has no answer in the records, and resolves from its syntax when
    /// a later compile asks, as it does without a cache. It costs little beyond the compile, so a
    /// build can keep the library as it goes.
    pub fn fill_unit_cache_as_resolved(&mut self, share: u64) {
        let loaded: usize = self.library_source_bytes();

        self.fill_units(false, Some(loaded / share.max(1) as usize));
    }

    /// The bytes of the library files this compile loaded.
    fn library_source_bytes(&mut self) -> usize {
        let files: Vec<_> = self
            .ns
            .modules
            .iter()
            .flat_map(|m| m.files.clone())
            .collect();

        files
            .into_iter()
            .filter_map(|f| self.src.sources.try_get(f).map(|s| s.text.len()))
            .sum()
    }

    /// Mark each module one of `errors` is in, for [`Self::cache_report`].
    fn mark_failed_units(&mut self, errors: &[Diagnostic]) {
        if errors.is_empty() {
            return;
        }

        let failed: Vec<ModuleId> = self
            .src
            .files
            .iter()
            .filter(|f| errors.iter().any(|e| e.span.file == f.id))
            .map(|f| f.module)
            .collect();

        for module in failed {
            self.meta
                .cache
                .mark(module, Reason::RunTrap, "the module has an error".into());
        }
    }

    fn fill_units(&mut self, complete: bool, mut budget: Option<usize>) {
        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };

        // A compile that takes nothing from the cache leaves the library to those that do.
        if self.its_work_is_listed() {
            return;
        }

        let epoch = self.library_epoch().unwrap_or(0);
        let modules: Vec<(ModuleId, LoadedUnit)> = self
            .ns
            .modules
            .iter()
            .enumerate()
            .filter_map(|(i, m)| Some((ModuleId(i as u32), (m.path.clone()?, m.params.clone()))))
            .collect();

        for (module, (entry, params)) in modules {
            let Some(key) = self.unit_params(&params) else {
                continue;
            };

            if self.library_platform(&entry).is_none() {
                continue;
            }

            let at = self.unit_cache_key(&self.unit_path(&entry), &key);

            if cache.knows(&at, epoch) {
                continue;
            }

            // Each build keeps what it can afford of the library, so no build is slowed by the
            // rest; the units it leaves are for the next.
            if let Some(left) = budget.as_mut() {
                let size: usize = self.ns.modules[module.0 as usize]
                    .files
                    .clone()
                    .into_iter()
                    .filter_map(|f| self.src.sources.try_get(f).map(|s| s.text.len()))
                    .sum();

                if size > *left {
                    continue;
                }

                *left -= size;
            }

            // Kept for the compiles that follow: made apart from this compile's own memory.
            match crate::placement::long_lived(|| self.export_records(module, complete)) {
                Ok(records) => {
                    cache.put(&at, epoch, std::sync::Arc::new(records));
                    self.count_use(|u| u.built += 1);
                }
                Err(e) => {
                    if matches!(
                        e,
                        ExportError::Rerun { .. } | ExportError::Unserializable { .. }
                    ) {
                        cache.refuse(&at, epoch);
                        self.count_use(|u| u.refused += 1);
                    }

                    self.unit_gaps.push((entry, e.describe()));
                }
            }
        }
    }
}

/// A unit a compile loaded: its entry file and the parameters it was loaded with.
pub type LoadedUnit = (std::path::PathBuf, Vec<(Sym, Value, TypeId)>);

/// The units a compile of `program` loads, each as its entry file and the parameters it was
/// loaded with: what a store needs to serve the next compile of a program like it.
pub fn loaded_units(
    options: Options,
    fs: SharedFs,
    program: &Path,
) -> Result<Vec<LoadedUnit>, ExportError> {
    let mut compiler = Compiler::new(options, fs);

    compiler
        .parse_sources(&[ProgramSource::File(program.to_path_buf())])
        .map_err(ExportError::Unit)?;
    compiler.settle_parsed().map_err(ExportError::Unit)?;

    Ok(compiler
        .ns
        .modules
        .iter()
        .filter_map(|m| Some((m.path.clone()?, m.params.clone())))
        .collect())
}

/// The records of a unit declared in a compile of its own from `records` (see
/// [`Compiler::import_unit`]) instead of from source. Equal to `records` when importing loses
/// nothing: it is how the round trip is checked.
pub fn reexport_unit(
    options: Options,
    fs: SharedFs,
    entry: &Path,
    records: &UnitRecords,
) -> Result<UnitRecords, ExportError> {
    let mut compiler = Compiler::new(options, fs);

    compiler
        .begin_sources(&[ProgramSource::String(String::new())])
        .map_err(ExportError::Unit)?;
    compiler.src.export_entry = Some(compiler.src.canon(entry));
    let module = compiler
        .import_unit(records, entry)
        .map_err(ExportError::Unit)?;

    compiler.settle_parsed().map_err(ExportError::Unit)?;
    compiler.export_records(module, true)
}

pub(super) fn unit_name(entry: &Path) -> String {
    let stem = entry.file_stem().map(|s| s.to_string_lossy().into_owned());

    match stem.as_deref() {
        Some("module") | None => entry
            .parent()
            .and_then(Path::file_name)
            .map_or_default(|n| n.to_string_lossy().into_owned()),
        Some(stem) => stem.to_owned(),
    }
}

/// What the writer knows while it turns answers into records.
struct Writer {
    unit: UnitRef,
    module: ModuleId,
    /// File ids of the unit in load order.
    files: Vec<crate::sema::FileId>,
    /// Declaring entity path and ordinal of each type a module-level entity names.
    types: HashMap<TypeId, (Vec<String>, u32)>,
    poly_structs: HashMap<PolyStructId, (Vec<String>, u32)>,
    procs: HashMap<ProcId, (Vec<String>, u32)>,
    nested: BTreeMap<Vec<String>, TypeId>,
    /// The paths in `nested` now or before: a type that names itself is written once.
    nested_seen: std::collections::BTreeSet<Vec<String>>,
    index: Option<DeclIndex>,
}

/// Which entity declares each type and polymorphic struct.
#[derive(Default)]
struct DeclIndex {
    /// The types in `types` whose entity writes the type, as against one that only names it.
    declaring: std::collections::BTreeSet<TypeId>,
    types: HashMap<TypeId, EntityId>,
    polys: HashMap<PolyStructId, EntityId>,
    /// Entities whose value is a struct or enum literal, by where the literal is written.
    by_span: HashMap<(crate::sema::FileId, u32, u32), EntityId>,
}

impl Compiler {
    fn export_records(
        &mut self,
        module: ModuleId,
        complete: bool,
    ) -> Result<UnitRecords, ExportError> {
        let report = self.cache_report();

        if let Some(unit) = report
            .iter()
            .find(|u| u.path == self.ns.modules[module.0 as usize].path)
            && !unit.reasons.is_empty()
        {
            return Err(ExportError::Rerun {
                unit: unit.name.clone(),
                reasons: unit.reasons.clone(),
            });
        }

        if self.pr.beyond_library.contains(&module) {
            return Err(ExportError::Unsupported(
                "an import from outside the library".into(),
            ));
        }

        let module_params = self.ns.modules[module.0 as usize].params.clone();
        let Some(params) = self.unit_params(&module_params) else {
            return Err(ExportError::Unsupported(
                "module parameters that are not a bool, a string, an integer, an enum member or a type".into(),
            ));
        };

        let data = &self.ns.modules[module.0 as usize];
        let entry = data.path.clone().unwrap_or_default();
        let dir = self.src.canon(entry.parent().unwrap_or(Path::new("")));
        let shown = self.unit_path(&entry);
        let unit = UnitRef {
            path: shown,
            params,
        };
        let files = data.files.clone();
        let module_scope = data.scope;
        let mut file_records = Vec::new();
        let unit_files: Vec<std::path::PathBuf> = files
            .iter()
            .map(|&f| {
                let path = self
                    .src
                    .sources
                    .try_get(f)
                    .map_or_default(|s| s.path.to_path().to_path_buf());

                self.src.canon(&path)
            })
            .collect();

        for (at, &file) in files.iter().enumerate() {
            let path = self
                .src
                .sources
                .try_get(file)
                .map_or_default(|f| f.path.to_path())
                .to_path_buf();
            let below = relative_to(&dir, &path);

            let statements = self.statement_records(file, &path, at, &unit_files)?;

            file_records.push(FileRecord {
                path: below,
                statements,
            });
        }

        // The scopes of the unit: the module's and one per file.
        let mut slots: HashMap<ScopeId, ScopeSlot> = HashMap::default();

        slots.insert(module_scope, ScopeSlot::Module);

        for info in &self.src.files {
            if info.module == module
                && let Some(at) = files.iter().position(|&f| f == info.id)
            {
                slots.insert(info.scope, ScopeSlot::File(at as u32));
            }
        }

        // The entities in declaration order, each with its ordinal among those of one name.
        // An entity of another kind (a `Name :: #import`, a module parameter, a placeholder) is
        // made again by declaring the statement that makes it.
        let mut ids: Vec<EntityId> = (0..self.ns.entities.len() as u32)
            .map(EntityId)
            .filter(|&id| {
                slots.contains_key(&self.entity(id).scope)
                    && matches!(self.entity(id).kind, EntityKind::Decl { .. })
            })
            .collect();

        ids.sort_by_key(|&id| {
            let e = self.entity(id);

            (slots[&e.scope], e.order, e.span.start, e.name.as_str())
        });
        let mut ordinals: HashMap<(ScopeSlot, &str), u32> = HashMap::default();
        let mut ranks: HashMap<ScopeSlot, u32> = HashMap::default();
        let mut ordered = Vec::new();

        for &id in &ids {
            let e = self.entity(id);
            let slot = slots[&e.scope];
            let counter = ordinals.entry((slot, e.name.as_str())).or_default();

            let rank = ranks.entry(slot).or_default();

            ordered.push((id, slot, *counter, *rank));
            *counter += 1;
            *rank += 1;
        }

        // Resolve everything first: resolving can make types and procedures the records name.
        let mut answers = Vec::new();

        for &(id, slot, ordinal, rank) in &ordered {
            let result = match self.entity(id).state.clone() {
                EntityState::Done(done) => Ok(done),
                EntityState::Failed(diagnostic) => Err(diagnostic),
                // A name nothing asked for is left to resolve when a compile does.
                _ if !complete => {
                    answers.push((id, slot, ordinal, rank, None));

                    continue;
                }
                _ => self.resolve_entity(id),
            };

            if let Ok(Resolved::Proc(pid)) = &result {
                let span = self.entity(id).span;

                if !self.proc(*pid).is_poly {
                    // A diagnostic here is a declaration that fails: the record holds it below.
                    let _ = self.signature(*pid, span);
                }
            }

            answers.push((id, slot, ordinal, rank, Some(result)));
        }

        let mut writer = Writer {
            unit,
            module,
            files,
            types: HashMap::default(),
            poly_structs: HashMap::default(),
            procs: HashMap::default(),
            nested: BTreeMap::new(),
            nested_seen: std::collections::BTreeSet::new(),
            index: None,
        };

        for (id, _, ordinal, _, result) in &answers {
            let name = self.entity(*id).name.as_str().to_owned();
            let at = (vec![name], *ordinal);

            match result {
                Some(Ok(Resolved::Const {
                    value: Value::Type(t),
                    ..
                })) => {
                    writer.types.entry(*t).or_insert(at);
                }
                Some(Ok(Resolved::Proc(p))) => {
                    writer.procs.entry(*p).or_insert(at);
                }
                Some(Ok(Resolved::PolyStruct(p))) => {
                    writer.poly_structs.entry(*p).or_insert(at);
                }
                _ => {}
            }
        }

        let mut entities = Vec::new();

        for (id, slot, ordinal, rank, result) in answers {
            let e = self.entity(id);
            let (name, exported, file_private, span) = (
                e.name.as_str().to_owned(),
                e.exported,
                e.file_private,
                e.span,
            );
            let outcome = match result {
                Some(Ok(done)) => self.outcome(&mut writer, id, done)?,
                Some(Err(diagnostic)) => {
                    Outcome::Failed(self.diagnostic_record(&writer, &diagnostic)?)
                }
                None => Outcome::Unrecorded,
            };

            let (declaration, index, untyped_const) =
                self.declaration_record(id, &file_records, &writer.files)?;

            entities.push(EntityRecord {
                name,
                scope: slot,
                exported,
                file_private,
                order: rank,
                ordinal,
                span: writer.span(span),
                declaration,
                index,
                untyped_const,
                own_type: self.entity(id).own_type,
                complement: self.entity(id).complement,
                written: self.entity(id).written.map(|n| self.ty.written.get(n)),
                outcome,
            });
        }

        let mut nested_types = Vec::new();

        while let Some((path, ty)) = writer.nested.pop_first() {
            let record = self.nominal_record(&mut writer, ty)?;

            nested_types.push((path, record));
        }

        Ok(UnitRecords {
            unit: writer.unit,
            files: file_records,
            entities,
            nested_types,
        })
    }

    /// The top-level statements of one file, each by the range to parse it again from. Only
    /// declarations and scope statements are written: any other statement has effects the
    /// records do not replay yet, so the unit is not exported.
    fn statement_records(
        &mut self,
        file: crate::sema::FileId,
        path: &Path,
        at: usize,
        unit_files: &[std::path::PathBuf],
    ) -> Result<Vec<StatementRecord>, ExportError> {
        let target = self.library_platform(path);
        let text = self.src.sources.get(file).text.clone();
        let tree = match target {
            Some(target) => crate::parser::parse_file_for_target(file, &text, target),
            None => crate::parser::parse_file(file, &text),
        }
        .map_err(|d| ExportError::Unit(Box::new(d)))?;
        let mut out = Vec::new();

        // `#target_features` is the standard library's own, and no library is told otherwise; any
        // other leniency is reported when its file is read, which a stored unit would not do.
        if let Some(found) = tree
            .lenient
            .iter()
            .find(|l| l.kind != crate::diagnostics::Code::TargetFeatures)
        {
            let (line, _) = self.src.sources.get(file).line_col(found.span.start);

            return Err(ExportError::Unsupported(format!(
                "a construct the parser reads only leniently ({:?}) at {}:{line}",
                found.kind,
                path.display()
            )));
        }

        // Where the statement before ended: a range starts there, because the span of a
        // statement can start after a keyword that belongs to it (`using`).
        let mut previous_end = 0;

        let mut flat = Vec::new();

        splice_decided_ifs(&tree.stmts, 0, &mut flat);

        for (stmt, nested) in flat {
            let after = std::mem::replace(&mut previous_end, stmt.span.end as usize);
            let kind = match &stmt.kind {
                ast::StmtKind::Decl(decl) => {
                    if decl.using && decl.names.iter().any(|n| n.name.as_str() == "_") {
                        return Err(ExportError::Unsupported("`using _ ::`".into()));
                    }

                    StatementKind::Declaration
                }
                ast::StmtKind::Scope(kind) => StatementKind::Scope(match kind {
                    ast::ScopeKind::File => ScopeStatement::File,
                    ast::ScopeKind::Export => ScopeStatement::Export,
                    ast::ScopeKind::Module => ScopeStatement::Module,
                }),
                ast::StmtKind::Empty => continue,
                ast::StmtKind::Assert(..) => StatementKind::Checked,
                ast::StmtKind::Load {
                    path: loaded, ..
                } => {
                    let full = path.parent().unwrap_or(Path::new("")).join(&**loaded);
                    let full = self.src.canon(&full);

                    match unit_files.iter().position(|p| *p == full) {
                        Some(index) => StatementKind::Load(index as u32),
                        None => {
                            return Err(ExportError::Unsupported(
                                "a `#load` of a file the unit did not load".into(),
                            ));
                        }
                    }
                }
                _ => StatementKind::Directive,
            };

            // The statement's span stops before its `;`: the range to read it again takes it.
            let (mut start, mut end) = (stmt.span.start as usize, stmt.span.end as usize);

            // Blanks and block comments may sit between the statement and its `;`.
            loop {
                let rest = &text[end..];

                if rest.starts_with([' ', '\t']) {
                    end += 1;
                } else if rest.starts_with("/*")
                    && let Some(close) = rest.find("*/")
                {
                    end += close + 2;
                } else {
                    break;
                }
            }

            if text[end..].starts_with(';') {
                end += 1;
            } else {
                end = stmt.span.end as usize;
            }

            // The notes written after the statement (after its `;` too) belong to it.
            let own_notes = match &stmt.kind {
                ast::StmtKind::Decl(decl) | ast::StmtKind::AddContext(decl) => Some(&decl.notes),
                _ => None,
            };

            for note in stmt.notes.iter().chain(own_notes.into_iter().flatten()) {
                end = end.max(note.span.end as usize);
            }

            previous_end = end;

            let mut stub = None;
            // Before anything prints the statement, which reads values the parser left pending.
            let shape = (kind == StatementKind::Declaration)
                .then(|| crate::parser::stub_shape(stmt, &text))
                .flatten();

            if matches!(kind, StatementKind::Declaration | StatementKind::Directive) {
                // Read again, it must be the statement the file has. Starting at the statement
                // spares the comments before it; a keyword that belongs to it (`using`) needs
                // the range to start at the keyword.
                let tight =
                    crate::parser::parse_decl_range_in(file, &text, start..end, target, nested);

                if !matches!(&tight, Ok(again) if crate::parser::same_ranges(again, stmt)) {
                    start = using_start(&text, start).unwrap_or_else(|| after.min(start));
                }

                let read = if start == stmt.span.start as usize {
                    tight
                } else {
                    crate::parser::parse_decl_range_in(file, &text, start..end, target, nested)
                };

                match read {
                    Ok(again) if crate::parser::same_ranges(&again, stmt) => {
                        stub =
                            shape.filter(|shape| stub_reads_as(file, &text, target, stmt, shape));
                    }
                    Ok(_) => {
                        return Err(ExportError::Unsupported(
                            "a statement that reads differently from its range".into(),
                        ));
                    }
                    Err(error) => return Err(ExportError::Unit(Box::new(error))),
                }
            }

            out.push(StatementRecord {
                range: SpanRecord {
                    file: at as u32,
                    start: start as u32,
                    end: end as u32,
                },
                kind,
                nested,
                stub,
            });
        }

        Ok(out)
    }

    /// The statement that declares entity `id`, its position among that statement's names, and
    /// whether it is an untyped constant.
    fn declaration_record(
        &self,
        id: EntityId,
        files: &[FileRecord],
        ids: &[crate::sema::FileId],
    ) -> Result<(Option<SpanRecord>, u32, bool), ExportError> {
        let e = self.entity(id);
        let EntityKind::Decl {
            decl,
            index,
        } = &e.kind
        else {
            return Ok((None, 0, e.untyped_const));
        };

        // A member alias of a `using` enum is made by the enum's declaration.
        if decl.span == e.span {
            return Ok((None, *index as u32, e.untyped_const));
        }

        for (at, file) in files.iter().enumerate() {
            for stmt in &file.statements {
                let r = stmt.range;

                if stmt.kind == StatementKind::Declaration
                    && ids.get(at) == Some(&decl.span.file)
                    && r.start <= decl.span.start
                    && decl.span.end <= r.end
                {
                    return Ok((Some(r), *index as u32, e.untyped_const));
                }
            }
        }

        // Made by a statement that is not a declaration (an `#if`'s branch): declaring that
        // statement makes it again.
        Ok((None, *index as u32, e.untyped_const))
    }

    fn unserializable(&mut self, writer: &Writer, detail: String) -> ExportError {
        self.meta
            .cache
            .mark(writer.module, Reason::Unserializable, detail.clone());
        ExportError::Unserializable {
            unit: self.ns.modules[writer.module.0 as usize].name.clone(),
            detail,
        }
    }

    /// What the records keep of a resolved entity: its answer, or that it is left to resolve
    /// from source (a module, a library, a foreign declaration).
    fn outcome(
        &mut self,
        w: &mut Writer,
        id: EntityId,
        done: Resolved,
    ) -> Result<Outcome, ExportError> {
        // What a unit's records say of a procedure is what its declaration says, not what the
        // compile that declared it went on to do with it (a foreign one that was called has a
        // target by then): the same records come from a compile of the unit alone.
        let foreign = match &done {
            Resolved::Module(_) | Resolved::Library(_) => true,
            // A `#code` value is a piece of the unit's syntax: it comes from the source again.
            Resolved::Const {
                value: Value::Code(_),
                ..
            } => true,
            Resolved::Global {
                storage, ..
            } => !matches!(storage, crate::ir::Storage::Data(_)),
            _ => false,
        };

        // What compile-time code gave holds only where no variable had changed: it is asked for
        // again, and the run answered from the cache where that holds.
        if foreign || self.epochs.run_made.contains(&id) {
            return Ok(Outcome::Unrecorded);
        }

        Ok(Outcome::Resolved(self.answer(w, id, done)?))
    }

    fn answer(
        &mut self,
        w: &mut Writer,
        id: EntityId,
        done: Resolved,
    ) -> Result<Answer, ExportError> {
        match done {
            Resolved::Const {
                value: Value::Type(t),
                ..
            } if self.is_nominal(t) => {
                let record = self.nominal_record(w, t)?;

                Ok(Answer::Type(record))
            }
            Resolved::Const {
                value,
                ty,
            } => Ok(Answer::Const {
                value: self.sym_value(w, &value)?,
                ty: self.type_ref(w, ty)?,
            }),
            Resolved::Proc(pid) => {
                let info = self.proc(pid);

                if info.is_poly || info.is_macro {
                    let kind = if info.is_macro {
                        TemplateKind::Macro
                    } else {
                        TemplateKind::Proc
                    };

                    return Ok(self.template(w, id, kind));
                }

                let span = self.entity(id).span;
                let sig = self.signature(pid, span).map_err(ExportError::Unit)?;
                let mut params = Vec::new();

                for p in &sig.params {
                    params.push(ParamRecord {
                        name: p.name.map(|n| n.as_str().to_owned()),
                        ty: self.type_ref(w, p.ty)?,
                        default: p.default.as_ref().and_then(|d| w.span(d.span)),
                        variadic: p.variadic,
                        using: p.using,
                        discard: p.discard,
                        span: w.span(p.span),
                    });
                }

                let mut returns = Vec::new();

                for &r in &sig.returns {
                    returns.push(self.type_ref(w, r)?);
                }

                Ok(Answer::Proc(SignatureRecord {
                    params,
                    returns,
                    return_names: sig
                        .return_names
                        .iter()
                        .map(|n| n.map(|n| n.as_str().to_owned()))
                        .collect(),
                    ty: self.type_ref(w, sig.ty)?,
                    has_context: sig.has_context,
                    c_call: sig.c_call,
                    c_varargs: sig.c_varargs,
                }))
            }
            Resolved::ProcSet(set) => {
                let mut refs = Vec::new();

                for p in set {
                    refs.push(self.proc_ref(w, p)?);
                }

                Ok(Answer::ProcSet(refs))
            }
            Resolved::Global {
                storage: crate::ir::Storage::Data(g),
                ty,
            } => {
                let global = &self.out.program.globals[g.0 as usize];

                let init = global.init.clone();
                let pointers = global.relocs.clone();
                let mut relocs = Vec::new();

                for r in &pointers {
                    relocs.push(SymReloc {
                        offset: r.offset,
                        target: self.reloc_target(w, r.target)?,
                        addend: r.addend,
                    });
                }

                Ok(Answer::Global {
                    ty: self.type_ref(w, ty)?,
                    init,
                    relocs,
                })
            }
            Resolved::Global {
                ..
            } => Err(ExportError::Unsupported("foreign globals".into())),
            Resolved::PolyStruct(_) => Ok(self.template(w, id, TemplateKind::Struct)),
            Resolved::Module(_) => Err(ExportError::Unsupported("module aliases".into())),
            Resolved::Library(_) => Err(ExportError::Unsupported("libraries".into())),
        }
    }

    fn template(&self, w: &Writer, id: EntityId, kind: TemplateKind) -> Answer {
        let span = match &self.entity(id).kind {
            EntityKind::Decl {
                decl, ..
            } => decl.span,
            _ => self.entity(id).span,
        };

        Answer::Template(TemplateShape {
            kind,
            declaration: w.span(span).unwrap_or(SpanRecord {
                file: 0,
                start: 0,
                end: 0,
            }),
        })
    }

    fn is_nominal(&self, t: TypeId) -> bool {
        matches!(
            self.ty.types.kind(t),
            TypeKind::Struct(_) | TypeKind::Enum(_) | TypeKind::Distinct(_)
        )
    }

    /// What a pointer in a constant points at: the descriptor of a type or the code of a
    /// procedure. Anything else (a global, a foreign symbol) has no name that reads back the same.
    fn reloc_target(
        &mut self,
        w: &mut Writer,
        target: crate::ir::RelocTarget,
    ) -> Result<SymTarget, ExportError> {
        use crate::ir::RelocTarget;

        match target {
            RelocTarget::Global(g) => {
                if let Some((bytes, _)) = self.out.strings.iter().find(|(_, global)| **global == g)
                {
                    return Ok(SymTarget::String(bytes.to_vec()));
                }

                let data = &self.out.program.globals[g.0 as usize];

                // The array a literal made: it has no name, its bytes are all it is.
                if data.name == "array_literal" {
                    let (bytes, align, found) =
                        (data.init.clone(), data.align, data.relocs.clone());
                    let mut relocs = Vec::new();

                    for r in found {
                        relocs.push(SymReloc {
                            offset: r.offset,
                            target: self.reloc_target(w, r.target)?,
                            addend: r.addend,
                        });
                    }

                    return Ok(SymTarget::Data {
                        bytes,
                        align,
                        relocs,
                    });
                }

                let ty = self
                    .ty
                    .infos
                    .iter()
                    .find_map(|(t, global)| (*global == g).then_some(*t))
                    .ok_or_else(|| {
                        let name = self.out.program.globals[g.0 as usize].name.clone();

                        self.unserializable(
                            w,
                            format!("a constant pointing at the global `{name}`"),
                        )
                    })?;

                Ok(SymTarget::TypeInfo(self.type_ref(w, ty)?))
            }
            RelocTarget::Func(f) => {
                let proc = self.pr.func_procs.get(&f).copied().ok_or_else(|| {
                    self.unserializable(w, "a constant pointing at generated code".into())
                })?;

                Ok(SymTarget::Proc(self.proc_ref(w, proc)?))
            }
            RelocTarget::Foreign(_) => {
                Err(self.unserializable(w, "a constant pointing at a foreign symbol".into()))
            }
        }
    }

    fn proc_ref(&mut self, w: &mut Writer, p: ProcId) -> Result<EntityRef, ExportError> {
        if let Some((path, ordinal)) = w.procs.get(&p) {
            return Ok(w.entity(path.clone(), *ordinal));
        }

        // A procedure of another unit is named by the declaration that makes it, as a type is.
        let declared = (0..self.ns.entities.len())
            .map(|i| EntityId(i as u32))
            .find(|&id| {
                matches!(&self.entity(id).state,
                    EntityState::Done(Resolved::Proc(found)) if *found == p)
            });

        declared
            .and_then(|id| self.entity_ref_of(w, id))
            .ok_or_else(|| {
                ExportError::Unsupported(format!(
                    "a procedure `{}` not declared at the top of a unit",
                    self.proc(p).name.as_str()
                ))
            })
    }

    fn sym_value(&mut self, w: &mut Writer, value: &Value) -> Result<SymValue, ExportError> {
        Ok(match value {
            Value::Int(v) => SymValue::Int(*v),
            Value::Float(v, p) => SymValue::Float(
                v.to_bits(),
                FloatFlags {
                    defaults_to_float64: p.defaults_to_float64,
                    requires_float64: p.requires_float64,
                    requires_float64_for_digits: p.requires_float64_due_to_significant_digits,
                },
            ),
            Value::Bool(v) => SymValue::Bool(*v),
            Value::String(v) => SymValue::String(v.to_vec()),
            Value::Type(t) => SymValue::Type(self.type_ref(w, *t)?),
            Value::Null => SymValue::Null,
            Value::Void => SymValue::Void,
            Value::Proc(p) => SymValue::Proc(self.proc_ref(w, *p)?),
            Value::Bytes(a) => {
                if a.relocs.is_empty() {
                    SymValue::Bytes(a.bytes.clone())
                } else {
                    let mut relocs = Vec::new();

                    for r in &a.relocs {
                        relocs.push(SymReloc {
                            offset: r.offset,
                            target: self.reloc_target(w, r.target)?,
                            addend: r.addend,
                        });
                    }

                    SymValue::Pointers(a.bytes.clone(), relocs)
                }
            }
            Value::Code(_) => return Err(self.unserializable(w, "a `Code` value".into())),
            Value::Scope(_) => return Err(self.unserializable(w, "a `Scope` value".into())),
        })
    }

    fn diagnostic_record(
        &mut self,
        w: &Writer,
        d: &Diagnostic,
    ) -> Result<DiagnosticRecord, ExportError> {
        if d.details.is_some() {
            return Err(self.unserializable(w, "a diagnostic with suggestions".into()));
        }

        Ok(DiagnosticRecord {
            code: format!("{:?}", d.code),
            warning: d.severity == Severity::Warning,
            message: d.message.clone(),
            span: w.span(d.span),
            label: d.label.as_ref().map(ToString::to_string),
            notes: d
                .notes
                .iter()
                .map(|(s, text)| (w.span(*s), text.clone()))
                .collect(),
            help: d.help.clone(),
        })
    }
}

impl Writer {
    fn queue_nested(&mut self, path: &[String], t: TypeId) {
        if self.nested_seen.insert(path.to_vec()) {
            self.nested.insert(path.to_vec(), t);
        }
    }
}

impl Writer {
    fn span(&self, span: Span) -> Option<SpanRecord> {
        let file = self.files.iter().position(|&f| f == span.file)?;

        Some(SpanRecord {
            file: file as u32,
            start: span.start,
            end: span.end,
        })
    }

    fn entity(&self, path: Vec<String>, ordinal: u32) -> EntityRef {
        EntityRef {
            unit: self.unit.clone(),
            path,
            ordinal,
        }
    }
}

/// `path` as written from the folder `dir`, with `..` for each folder it has to leave.
pub(in crate::sema) fn relative_to(dir: &Path, path: &Path) -> String {
    let (from, to): (Vec<_>, Vec<_>) = (dir.components().collect(), path.components().collect());
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); from.len() - common];

    parts.extend(
        to[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

/// Where the `using` that precedes the declaration starting at `start` begins, if one does.
///
/// The span of a `using` declaration starts after the keyword. The text between this and the
/// statement before may hold statements the file's parse left out (an `#if` of another platform),
/// so a range for the declaration starts at its own keyword.
///
/// ```ignore
/// assert_eq!(using_start("a :: 1;\nusing B :: enum u8 {}", 16), Some(8));
/// assert_eq!(using_start("a :: 1;\nB :: 2;", 8), None);
/// ```
fn using_start(text: &str, start: usize) -> Option<usize> {
    let before = text[..start].trim_end();
    let keyword = before.strip_suffix("using")?;

    // `reusing`, `using_x` and the like are other names.
    let word = keyword
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || c == '_');

    (!word).then_some(keyword.len())
}

/// Whether a stub made from `shape` reads the same as the statement `stmt` does.
fn stub_reads_as(
    file: crate::sema::FileId,
    text: &std::sync::Arc<str>,
    target: Option<crate::parser::PlatformTarget>,
    stmt: &ast::Stmt,
    shape: &crate::parser::StubShape,
) -> bool {
    let Some(target) = target else {
        return false;
    };
    let source = crate::parser::StubSource::new(std::sync::Arc::clone(text), file, target);

    // Compared whole: a stub is made in the state of its own place, and its bodies stand where
    // they do but not in the state the file's parse read them in.
    crate::parser::same_shape(&crate::parser::stub_stmt(&source, shape), stmt)
}

/// `stmts` with each `#if` the parser decided from the platform (its condition is a constant)
/// replaced by the statements of the branch it took (each with how many branches deep it is),
/// so a unit never reads the other branch again. A branch that holds anything but declarations and `#assert`s stays an `#if`.
fn splice_decided_ifs<'a>(
    stmts: &'a [ast::Stmt],
    nested: u16,
    out: &mut Vec<(&'a ast::Stmt, u16)>,
) {
    for stmt in stmts {
        match decided_branch(stmt) {
            Some(branch) => splice_decided_ifs(branch, nested + 1, out),
            None => out.push((stmt, nested)),
        }
    }
}

/// The branch `stmt` takes, when it is an `#if` on a constant whose branch holds only
/// declarations and `#assert`s (and `#if`s like it). A branch with a `#load` is not one: a
/// compile declares a plain `#if` after the rest of its file, so the file the branch loads is read
/// (and numbered) after the files the later statements load, and a replay that loaded it where
/// the `#if` stands would number the files differently. It stays an `#if`, which a replay
/// expands as a compile does (`replay_loaded`).
fn decided_branch(stmt: &ast::Stmt) -> Option<&[ast::Stmt]> {
    let ast::StmtKind::StaticIf(boxed) = &stmt.kind else {
        return None;
    };
    let ast::ExprKind::Bool(taken) = boxed.cond.kind else {
        return None;
    };
    let branch = if taken {
        &boxed.then_branch
    } else {
        &boxed.else_branch
    };
    let plain = branch.iter().all(|s| {
        matches!(
            s.kind,
            ast::StmtKind::Decl(_) | ast::StmtKind::Empty | ast::StmtKind::Assert(..)
        ) || decided_branch(s).is_some()
    });

    plain.then_some(branch.as_slice())
}
