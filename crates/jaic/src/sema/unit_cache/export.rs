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
    Outcome, ParamRecord, ProcShape, ScopeSlot, ScopeStatement, SignatureRecord, SpanRecord,
    StatementKind, StatementRecord, SymValue, TemplateKind, TemplateShape, TypeRecord, TypeRef,
    UnitRecords, UnitRef, WideFloatKind,
};
use crate::diagnostics::{Diagnostic, Severity};
use crate::fxhash::HashMap;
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
    let mut compiler = Compiler::new(options, fs);

    compiler
        .begin_sources(&[ProgramSource::String(String::new())])
        .map_err(ExportError::Unit)?;
    let name = unit_name(entry);
    let module = compiler
        .load_module(&name, entry, Vec::new(), Span::NONE)
        .map_err(ExportError::Unit)?;

    compiler.settle_parsed().map_err(ExportError::Unit)?;
    compiler.export_records(module)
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

        if !data.params.is_empty() {
            return Err(ExportError::Unsupported("module parameters".into()));
        }

        let entry = data.path.clone().unwrap_or_default();
        let dir = entry.parent().map(Path::to_path_buf).unwrap_or_default();
        let root = self.options.stdlib_root().map(Path::to_path_buf);
        let shown = match root.as_deref().and_then(|r| entry.strip_prefix(r).ok()) {
            Some(below) => below.to_string_lossy().replace('\\', "/"),
            None => entry.to_string_lossy().replace('\\', "/"),
        };
        let unit = UnitRef {
            path: shown,
            params: Vec::new(),
        };
        let files = data.files.clone();
        let module_scope = data.scope;
        let mut file_records = Vec::new();

        for (at, &file) in files.iter().enumerate() {
            let path = self
                .src
                .sources
                .try_get(file)
                .map(|f| f.path.to_path())
                .unwrap_or_default()
                .to_path_buf();
            let below = match path.strip_prefix(&dir) {
                Ok(below) => below.to_string_lossy().replace('\\', "/"),
                Err(_) => path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            };

            let statements = self.statement_records(file, &path, at)?;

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
        let mut ids: Vec<EntityId> = (0..self.ns.entities.len() as u32)
            .map(EntityId)
            .filter(|&id| slots.contains_key(&self.entity(id).scope))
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
            let kind = &self.entity(id).kind;

            match kind {
                EntityKind::Decl {
                    ..
                } => {}
                EntityKind::Import(_) => {
                    return Err(ExportError::Unsupported("import edges".into()));
                }
                other => {
                    return Err(ExportError::Unsupported(format!(
                        "an entity of kind {}",
                        kind_name(other)
                    )));
                }
            }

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
                Ok(done) => Outcome::Resolved(self.answer(&mut writer, id, done)?),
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

        for stmt in &tree.stmts {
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
                _ => {
                    return Err(ExportError::Unsupported(
                        "a top-level statement that is not a declaration".into(),
                    ));
                }
            };

            // The statement's span stops before its `;`: the range to read it again takes it.
            let (start, mut end) = (stmt.span.start as usize, stmt.span.end as usize);

            while text[end..].starts_with([' ', '\t']) {
                end += 1;
            }

            if text[end..].starts_with(';') {
                end += 1;
            } else {
                end = stmt.span.end as usize;
            }

            if kind == StatementKind::Declaration
                && let Err(error) = crate::parser::parse_decl_range(file, &text, start..end, target)
            {
                return Err(ExportError::Unit(Box::new(error)));
            }

            out.push(StatementRecord {
                range: SpanRecord {
                    file: at as u32,
                    start: start as u32,
                    end: end as u32,
                },
                kind,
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

        Err(ExportError::Unsupported(format!(
            "a declaration of `{}` outside the unit's top-level statements",
            e.name.as_str()
        )))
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

                if !global.relocs.is_empty() {
                    return Err(self.unserializable(w, "a global holding a pointer".into()));
                }

                let init = global.init.clone();

                Ok(Answer::Global {
                    ty: self.type_ref(w, ty)?,
                    init,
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
            Value::Float(v, p) => SymValue::Float(v.to_bits(), p.requires_float64),
            Value::Bool(v) => SymValue::Bool(*v),
            Value::String(v) => SymValue::String(v.to_vec()),
            Value::Type(t) => SymValue::Type(self.type_ref(w, *t)?),
            Value::Null => SymValue::Null,
            Value::Void => SymValue::Void,
            Value::Proc(p) => SymValue::Proc(self.proc_ref(w, *p)?),
            Value::Bytes(a) => {
                if !a.relocs.is_empty() {
                    return Err(self.unserializable(w, "a constant holding a pointer".into()));
                }

                SymValue::Bytes(a.bytes.clone())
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

    /// The reference to a struct, enum or distinct type, which must be declared by this unit.
    fn nominal_ref(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRef, ExportError> {
        if let Some((path, ordinal)) = w.types.get(&t) {
            return Ok(TypeRef::Nominal {
                entity: w.entity(path.clone(), *ordinal),
                args: Vec::new(),
            });
        }

        let TypeKind::Struct(sid) = self.ty.types.kind(t).clone() else {
            return Err(ExportError::Unsupported("a type of another unit".into()));
        };
        let info = self.ty.types.struct_info(sid).clone();

        if let Some(parent) = info.poly_parent {
            let _ = parent;

            return Err(ExportError::Unsupported(
                "an instance of a polymorphic struct".into(),
            ));
        }

        if let Some(owner) = info.owner
            && let Some((path, ordinal)) = w.types.get(&owner)
        {
            let mut nested = path.clone();

            nested.push(info.name.as_str().to_owned());
            let _ = ordinal;

            w.nested.insert(nested.clone(), t);

            return Ok(TypeRef::Nominal {
                entity: w.entity(nested, 0),
                args: Vec::new(),
            });
        }

        Err(ExportError::Unsupported(format!(
            "a struct `{}` that is not declared at the top of the unit",
            info.name.as_str()
        )))
    }

    fn nominal_record(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRecord, ExportError> {
        match self.ty.types.kind(t).clone() {
            TypeKind::Struct(sid) => {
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

fn kind_name(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Decl {
            ..
        } => "a declaration",
        EntityKind::Import(_) => "an import",
        EntityKind::Builtin(_) => "a builtin",
        EntityKind::Local {
            ..
        } => "a local",
        EntityKind::Const {
            ..
        } => "a constant",
        EntityKind::EnumMember {
            ..
        } => "an enum member",
        EntityKind::Placeholder => "a placeholder",
        EntityKind::UnboundGenericParameter => "an unbound parameter",
    }
}
