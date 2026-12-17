//! `export_unit`: declare one unit in a compile of its own and write its records
//! ([module cache](../../../../../docs/compiler/module-cache.md#step-a-writing-and-loading-a-unit)).
//!
//! The export compile loads only the unit, with the target and options of the compile that asked,
//! and resolves every declaration of its module and file scopes. It checks no procedure bodies.
//! The records depend on the unit and those options alone, not on which program asked.
use std::collections::BTreeMap;
use std::path::Path;

use jaic_syntax::ast;

use super::records::{
    Answer, ArrayShape, DiagnosticRecord, EntityRecord, EntityRef, FieldRecord, FileRecord,
    FloatFlags, Outcome, ParamRecord, ProcShape, ScopeSlot, ScopeStatement, SignatureRecord,
    SpanRecord, StatementKind, StatementRecord, SymReloc, SymTarget, SymValue, TemplateKind,
    TemplateShape, TypeRecord, TypeRef, UnitRecords, UnitRef, WideFloatKind,
};
use crate::diagnostics::{Diagnostic, Severity};
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::value::{PolyStructId, Value};
use crate::sema::{
    Compiler, ModuleId, Options, ProcId, ProgramSource, Reason, ScopeId, SharedFs, Span, TypeId,
};
use crate::types::{ArrayKind, TypeKind};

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
    /// A kind of declaration later parts of step (a) write.
    Unsupported(String),
}

impl ExportError {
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
    compiler.export_records(module)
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
    compiler.export_records(module)
}

/// The key a module's parameters make in a unit's name: only values that read back as the
/// same value and type can be part of one: a bool or a string (untyped, as a literal gives
/// them, or typed: they have one type either way) and an `s64`.
pub(super) fn param_key(params: &[(Sym, Value, TypeId)]) -> Option<Vec<(String, SymValue)>> {
    params
        .iter()
        .map(|(name, value, ty)| {
            let value = match (value, *ty) {
                (Value::Bool(v), TypeId::BOOL | TypeId::VOID) => SymValue::Bool(*v),
                (Value::String(v), TypeId::STRING | TypeId::VOID) => SymValue::String(v.to_vec()),
                (Value::Int(v), TypeId::S64) => SymValue::Int(*v),
                _ => return None,
            };

            Some((name.as_str().to_owned(), value))
        })
        .collect()
}

/// The parameters `key` stands for.
pub(super) fn param_values(key: &[(String, SymValue)]) -> Option<Vec<(Sym, Value, TypeId)>> {
    key.iter()
        .map(|(name, value)| {
            let (value, ty) = match value {
                SymValue::Bool(v) => (Value::Bool(*v), TypeId::BOOL),
                SymValue::String(v) => (Value::String(v.as_slice().into()), TypeId::STRING),
                SymValue::Int(v) => (Value::Int(*v), TypeId::S64),
                _ => return None,
            };

            Some((Sym::intern(name), value, ty))
        })
        .collect()
}

pub(super) fn unit_name(entry: &Path) -> String {
    let stem = entry.file_stem().map(|s| s.to_string_lossy().into_owned());

    match stem.as_deref() {
        Some("module") | None => entry
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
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
    fn export_records(&mut self, module: ModuleId) -> Result<UnitRecords, ExportError> {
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

        let data = &self.ns.modules[module.0 as usize];

        let Some(params) = param_key(&data.params) else {
            return Err(ExportError::Unsupported(
                "module parameters that are not a bool, a string or an `s64`".into(),
            ));
        };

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
                    .map(|s| s.path.to_path().to_path_buf())
                    .unwrap_or_default();

                self.src.canon(&path)
            })
            .collect();

        for (at, &file) in files.iter().enumerate() {
            let path = self
                .src
                .sources
                .try_get(file)
                .map(|f| f.path.to_path())
                .unwrap_or_default()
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
                _ => self.resolve_entity(id),
            };

            if let Ok(Resolved::Proc(pid)) = &result {
                let span = self.entity(id).span;

                if !self.proc(*pid).is_poly {
                    // A diagnostic here is a declaration that fails: the record holds it below.
                    let _ = self.signature(*pid, span);
                }
            }

            answers.push((id, slot, ordinal, rank, result));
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
                Ok(Resolved::Const {
                    value: Value::Type(t),
                    ..
                }) => {
                    writer.types.entry(*t).or_insert(at);
                }
                Ok(Resolved::Proc(p)) => {
                    writer.procs.entry(*p).or_insert(at);
                }
                Ok(Resolved::PolyStruct(p)) => {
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
                Ok(done) => self.outcome(&mut writer, id, done)?,
                Err(diagnostic) => Outcome::Failed(self.diagnostic_record(&writer, &diagnostic)?),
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

        if !tree.lenient.is_empty() {
            return Err(ExportError::Unsupported(
                "constructs the parser reads only leniently".into(),
            ));
        }

        // Where the statement before ended: a range starts there, because the span of a
        // statement can start after a keyword that belongs to it (`using`).
        let mut previous_end = 0;

        for stmt in &tree.stmts {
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
                // the range to start where the statement before ended.
                let tight = crate::parser::parse_decl_range(file, &text, start..end, target);

                if !matches!(&tight, Ok(again) if crate::parser::same_shape(again, stmt)) {
                    start = after.min(start);
                }

                let read = if start == stmt.span.start as usize {
                    tight
                } else {
                    crate::parser::parse_decl_range(file, &text, start..end, target)
                };

                match read {
                    Ok(again) if crate::parser::same_shape(&again, stmt) => {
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
            Resolved::Proc(p) => matches!(
                self.proc(*p).target,
                Some(crate::sema::procs::ProcTarget::Foreign(_))
            ),
            _ => false,
        };

        if foreign {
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

                if matches!(
                    info.target,
                    Some(crate::sema::procs::ProcTarget::Foreign(_))
                ) {
                    return Err(ExportError::Unsupported("foreign procedures".into()));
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
        match w.procs.get(&p) {
            Some((path, ordinal)) => Ok(w.entity(path.clone(), *ordinal)),
            None => Err(ExportError::Unsupported(format!(
                "a procedure `{}` not declared at the top of the unit",
                self.proc(p).name.as_str()
            ))),
        }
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

    fn type_ref(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRef, ExportError> {
        let kind = self.ty.types.kind(t).clone();

        Ok(match kind {
            TypeKind::Void => TypeRef::Void,
            TypeKind::Bool => TypeRef::Bool,
            TypeKind::Int {
                bits,
                signed,
            } => TypeRef::Int {
                bits,
                signed,
            },
            TypeKind::Float {
                bits,
            } => TypeRef::Float {
                bits,
            },
            TypeKind::WideFloat(k) => TypeRef::WideFloat(match k {
                crate::wide_float::WideFloat::X87 => WideFloatKind::X87,
                crate::wide_float::WideFloat::Binary128 => WideFloatKind::Binary128,
                crate::wide_float::WideFloat::Binary16 => WideFloatKind::Binary16,
                crate::wide_float::WideFloat::LongBinary128 => WideFloatKind::LongBinary128,
            }),
            TypeKind::WideInt {
                signed,
            } => TypeRef::WideInt {
                signed,
            },
            TypeKind::String => TypeRef::String,
            TypeKind::Type => TypeRef::Type,
            TypeKind::Any => TypeRef::Any,
            TypeKind::Code => TypeRef::Code,
            TypeKind::Scope => TypeRef::Scope,
            TypeKind::Null => TypeRef::Null,
            TypeKind::CompileTimeOnly => TypeRef::CompileTimeOnly,
            TypeKind::PolyParam => TypeRef::PolyParam,
            TypeKind::Pointer(to) => TypeRef::Pointer(Box::new(self.type_ref(w, to)?)),
            TypeKind::Array {
                elem,
                kind,
            } => TypeRef::Array {
                elem: Box::new(self.type_ref(w, elem)?),
                kind: match kind {
                    ArrayKind::Fixed(n) => ArrayShape::Fixed(n),
                    ArrayKind::View => ArrayShape::View,
                    ArrayKind::Resizable => ArrayShape::Resizable,
                },
            },
            TypeKind::Proc(p) => {
                let mut params = Vec::new();
                let mut returns = Vec::new();

                for &q in &p.params {
                    params.push(self.type_ref(w, q)?);
                }

                for &r in &p.returns {
                    returns.push(self.type_ref(w, r)?);
                }

                TypeRef::Proc(Box::new(ProcShape {
                    params,
                    returns,
                    variadic: p.variadic.map(|v| v as u32),
                    c_varargs: p.c_varargs,
                    c_call: p.c_call,
                    no_context: p.no_context,
                    non_pod_return: p.non_pod_return,
                    cpp_method: p.cpp_method,
                }))
            }
            TypeKind::PolyStruct {
                id, ..
            } => match w.poly_structs.get(&id) {
                Some((path, ordinal)) => TypeRef::PolyStruct {
                    entity: w.entity(path.clone(), *ordinal),
                },
                None => {
                    return Err(ExportError::Unsupported(
                        "a polymorphic struct of another unit".into(),
                    ));
                }
            },
            TypeKind::Struct(_) | TypeKind::Enum(_) | TypeKind::Distinct(_) => {
                self.nominal_ref(w, t)?
            }
        })
    }

    /// The reference to a struct, enum or distinct type: by the entity that declares it (in this
    /// unit or another, at the top or inside a struct), by its polymorphic struct and arguments
    /// for an instance, by where it is written for an anonymous struct, or as `Context`, which
    /// every unit that adds to it shapes.
    fn nominal_ref(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRef, ExportError> {
        if let Some((path, ordinal)) = w.types.get(&t) {
            return Ok(TypeRef::Nominal {
                entity: w.entity(path.clone(), *ordinal),
                args: Vec::new(),
            });
        }

        if self.ty.context_type == Some(t) {
            return Ok(TypeRef::Context);
        }

        if let TypeKind::Struct(sid) = self.ty.types.kind(t).clone() {
            let info = self.ty.types.struct_info(sid).clone();

            if let Some(parent) = self.poly_parent_of(t) {
                let entity = if let Some((path, ordinal)) = w.poly_structs.get(&parent) {
                    w.entity(path.clone(), *ordinal)
                } else {
                    let id = *self.decl_index(w).polys.get(&parent).ok_or_else(|| {
                        ExportError::Unsupported(format!(
                            "the polymorphic struct of `{}`",
                            self.ty.types.name(t)
                        ))
                    })?;

                    self.entity_ref_of(w, id).ok_or_else(|| {
                        ExportError::Unsupported(
                            "a polymorphic struct of a unit with parameters".into(),
                        )
                    })?
                };
                let mut args = Vec::new();

                for value in info.poly_args.iter() {
                    args.push(self.sym_value(w, value)?);
                }

                return Ok(TypeRef::Nominal {
                    entity,
                    args,
                });
            }
        }

        // The entity of a type whose resolution was undone (a speculative check made the type
        // and was rolled back) is found by where its literal is written.
        let written = match self.ty.types.kind(t).clone() {
            TypeKind::Struct(sid) => Some(self.ty.types.struct_info(sid).span),
            TypeKind::Enum(eid) => Some(self.ty.types.enum_info(eid).span),
            _ => None,
        };
        let declared = self.decl_index(w).types.get(&t).copied().or_else(|| {
            let span = written?;

            self.decl_index(w)
                .by_span
                .get(&(span.file, span.start, span.end))
                .copied()
        });


        if let Some(id) = declared
            && let Some(entity) = self.entity_ref_of(w, id)
        {
            if entity.unit == w.unit && entity.path.len() > 1 {
                w.queue_nested(&entity.path, t);
            }

            return Ok(TypeRef::Nominal {
                entity,
                args: Vec::new(),
            });
        }

        // A struct or enum written where no name declares it (`x: struct { ... }`): named by
        // the file and place it is written at.
        if let Some(span) = written
            && let Some(entity) = self.anonymous_ref(w, span)
        {
            if entity.unit == w.unit {
                w.queue_nested(&entity.path, t);
            }

            return Ok(TypeRef::Nominal {
                entity,
                args: Vec::new(),
            });
        }

        Err(ExportError::Unsupported(format!(
            "the type `{}`, which no declaration at the top of a unit or inside a struct makes",
            self.ty.types.name(t)
        )))
    }

    /// The polymorphic struct `t` is an instance of.
    fn poly_parent_of(&self, t: TypeId) -> Option<PolyStructId> {
        self.ty
            .poly_structs
            .iter()
            .position(|p| p.instances.values().any(|&i| i == t))
            .map(|i| PolyStructId(i as u32))
    }

    /// The entities that declare each type and polymorphic struct, found once per export.
    fn decl_index<'w>(&self, w: &'w mut Writer) -> &'w DeclIndex {
        w.index.get_or_insert_with(|| {
            let mut index = DeclIndex::default();

            for (at, e) in self.ns.entities.iter().enumerate() {
                let EntityKind::Decl {
                    decl, ..
                } = &e.kind
                else {
                    continue;
                };

                let mut declares = false;

                if let Some(ast::Expr {
                    kind: ast::ExprKind::Struct(lit),
                    ..
                }) = decl.value.get_parsed()
                {
                    declares = true;
                    index
                        .by_span
                        .entry((lit.span.file, lit.span.start, lit.span.end))
                        .or_insert(EntityId(at as u32));
                } else if let Some(ast::Expr {
                    kind: ast::ExprKind::Enum(lit),
                    ..
                }) = decl.value.get_parsed()
                {
                    declares = true;
                    index
                        .by_span
                        .entry((lit.span.file, lit.span.start, lit.span.end))
                        .or_insert(EntityId(at as u32));
                }

                match &e.state {
                    EntityState::Done(Resolved::Const {
                        value: Value::Type(t),
                        ..
                    }) => {
                        // The entity that writes the type is its declaration; an alias of it
                        // (`Name :: Other.Name`) is not, whatever order they were made in.
                        let id = EntityId(at as u32);

                        if declares {
                            if index.declaring.insert(*t) {
                                index.types.insert(*t, id);
                            }
                        } else if !index.declaring.contains(t) {
                            index.types.entry(*t).or_insert(id);
                        }
                    }
                    EntityState::Done(Resolved::PolyStruct(p)) => {
                        index.polys.entry(*p).or_insert(EntityId(at as u32));
                    }
                    _ => {}
                }
            }

            index
        })
    }

    /// The reference to entity `id`: its unit, and its path of names from the top of the unit
    /// (through the structs that declare it). A unit with parameters has no name yet.
    fn entity_ref_of(&self, w: &Writer, id: EntityId) -> Option<EntityRef> {
        let e = self.entity(id);
        let ordinal = self
            .scope_names(e.scope, e.name)?
            .iter()
            .position(|&x| x == id)? as u32;
        let scope = self.scope(e.scope);

        match scope.kind {
            crate::sema::scope::ScopeKind::Module | crate::sema::scope::ScopeKind::File => {
                Some(EntityRef {
                    unit: self.unit_of(w, scope.module)?,
                    path: vec![e.name.as_str().to_owned()],
                    ordinal,
                })
            }
            crate::sema::scope::ScopeKind::Struct(owner) => {
                let owner_id = *w.index.as_ref()?.types.get(&owner)?;
                let mut outer = self.entity_ref_of(w, owner_id)?;

                outer.path.push(e.name.as_str().to_owned());
                outer.ordinal = ordinal;
                Some(outer)
            }
            _ => None,
        }
    }

    fn unit_of(&self, w: &Writer, module: ModuleId) -> Option<UnitRef> {
        if module == w.module {
            return Some(w.unit.clone());
        }

        let data = &self.ns.modules[module.0 as usize];

        Some(UnitRef {
            path: self.unit_path(data.path.as_deref()?),
            params: param_key(&data.params)?,
        })
    }

    /// The reference to an anonymous struct or enum written at `span`.
    fn anonymous_ref(&self, w: &Writer, span: Span) -> Option<EntityRef> {
        let info = self.src.files.iter().find(|f| f.id == span.file)?;
        let data = &self.ns.modules[info.module.0 as usize];
        let entry = data.path.as_deref()?;
        let dir = self.src.canon(entry.parent()?);
        let file = relative_to(&dir, &self.src.canon(&info.path.to_path()));

        Some(EntityRef {
            unit: self.unit_of(w, info.module)?,
            path: vec![format!("struct@{file}:{}", span.start)],
            ordinal: 0,
        })
    }

    /// The unit's path as the records write it: below the standard library for its units.
    pub(in crate::sema) fn unit_path(&self, entry: &Path) -> String {
        let root = self.options.stdlib_root();

        match root.and_then(|r| entry.strip_prefix(r).ok()) {
            Some(below) => below.to_string_lossy().replace('\\', "/"),
            None => entry.to_string_lossy().replace('\\', "/"),
        }
    }

    fn nominal_record(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRecord, ExportError> {
        match self.ty.types.kind(t).clone() {
            TypeKind::Struct(sid) => {
                // The layout is made when something needs it: make it, so a record never holds
                // a struct that only looks empty.
                let span = self.ty.types.struct_info(sid).span;

                self.layout_struct(sid, span).map_err(ExportError::Unit)?;
                let info = self.ty.types.struct_info(sid).clone();
                let mut fields = Vec::new();

                for f in info.fields.iter() {
                    let mut notes = Vec::new();

                    for n in &f.notes {
                        notes.push((n.text.to_string(), w.span(n.span)));
                    }

                    fields.push(FieldRecord {
                        name: f.name.map(|n| n.as_str().to_owned()),
                        ty: self.type_ref(w, f.ty)?,
                        offset: f.offset,
                        align: f.align,
                        using: f.using,
                        as_: f.as_,
                        overlay: f.overlay,
                        placed: f.placed,
                        notes,
                        span: w.span(f.span),
                    });
                }

                Ok(TypeRecord::Struct {
                    is_union: info.is_union,
                    fields,
                    size: info.size,
                    align: info.align,
                    span: w.span(info.span),
                })
            }
            TypeKind::Enum(eid) => {
                let info = self.ty.types.enum_info(eid).clone();

                Ok(TypeRecord::Enum {
                    base: self.type_ref(w, info.base)?,
                    members: info
                        .members
                        .iter()
                        .map(|(n, v)| (n.as_str().to_owned(), *v))
                        .collect(),
                    is_flags: info.is_flags,
                    specified: info.specified,
                    complete: info.complete,
                    span: w.span(info.span),
                })
            }
            TypeKind::Distinct(did) => {
                let info = self.ty.types.distincts[did.0 as usize].clone();
                let mut from = Vec::new();

                for &f in &info.from {
                    from.push(self.type_ref(w, f)?);
                }

                Ok(TypeRecord::Distinct {
                    base: self.type_ref(w, info.base)?,
                    isa: info.isa,
                    from,
                })
            }
            _ => Err(ExportError::Unsupported(
                "a type that is not nominal".into(),
            )),
        }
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
fn relative_to(dir: &Path, path: &Path) -> String {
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

    crate::parser::same_shape(&crate::parser::stub_stmt(&source, shape), stmt)
}
