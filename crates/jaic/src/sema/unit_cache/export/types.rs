//! How `export_unit` names a type, a nominal declaration or an entity in the records.
//! A mechanical split of `export.rs`: the same `Compiler` methods, in a child module.

//! The records depend on the unit and those options alone, not on which program asked.
use std::path::Path;

use jaic_syntax::ast;

/// Why a unit has no records.
use super::{DeclIndex, ExportError, Writer, relative_to};
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::unit_cache::records::{
    ArrayShape, EntityRef, FieldRecord, ProcShape, TypeRecord, TypeRef, UnitRef, WideFloatKind,
};
use crate::sema::value::{PolyStructId, Value};
use crate::sema::{Compiler, ModuleId, Span, TypeId};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    pub(super) fn type_ref(&mut self, w: &mut Writer, t: TypeId) -> Result<TypeRef, ExportError> {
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
    pub(super) fn nominal_ref(
        &mut self,
        w: &mut Writer,
        t: TypeId,
    ) -> Result<TypeRef, ExportError> {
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
                    let mut declared = self.decl_index(w).polys.get(&parent).copied();

                    // As for the types below: the index may be older than the declaration.
                    if declared.is_none() {
                        w.index = None;
                        declared = self.decl_index(w).polys.get(&parent).copied();
                    }

                    let id = declared.ok_or_else(|| {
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
        let find = |this: &Self, w: &mut Writer| {
            this.decl_index(w).types.get(&t).copied().or_else(|| {
                let span = written?;

                this.decl_index(w)
                    .by_span
                    .get(&(span.file, span.start, span.end))
                    .copied()
            })
        };
        let mut declared = find(self, w);

        // The index was made when it was first needed: a declaration that was resolved since
        // (a type of a unit this one only now reached) is not in it.
        if declared.is_none() {
            w.index = None;
            declared = find(self, w);
        }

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
    pub(in crate::sema) fn poly_parent_of(&self, t: TypeId) -> Option<PolyStructId> {
        self.ty
            .poly_structs
            .iter()
            .position(|p| p.instances.values().any(|&i| i == t))
            .map(|i| PolyStructId(i as u32))
    }

    /// The entities that declare each type and polymorphic struct, found once per export.
    pub(super) fn decl_index<'w>(&self, w: &'w mut Writer) -> &'w DeclIndex {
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
    pub(super) fn entity_ref_of(&mut self, w: &Writer, id: EntityId) -> Option<EntityRef> {
        let e = self.entity(id);
        let (scope_id, name) = (e.scope, e.name);
        let ordinal = self
            .scope_names(scope_id, name)?
            .iter()
            .position(|&x| x == id)? as u32;
        let (kind, module) = {
            let scope = self.scope(scope_id);

            (scope.kind, scope.module)
        };
        let name = name.as_str().to_owned();

        match kind {
            crate::sema::scope::ScopeKind::Module | crate::sema::scope::ScopeKind::File => {
                Some(EntityRef {
                    unit: self.unit_of(w, module)?,
                    path: vec![name],
                    ordinal,
                })
            }
            crate::sema::scope::ScopeKind::Struct(owner) => {
                let owner_id = *w.index.as_ref()?.types.get(&owner)?;
                let mut outer = self.entity_ref_of(w, owner_id)?;

                outer.path.push(name);
                outer.ordinal = ordinal;
                Some(outer)
            }
            _ => None,
        }
    }

    pub(super) fn unit_of(&mut self, w: &Writer, module: ModuleId) -> Option<UnitRef> {
        if module == w.module {
            return Some(w.unit.clone());
        }

        self.unit_ref_of(module)
    }

    /// The reference to an anonymous struct or enum written at `span`.
    pub(super) fn anonymous_ref(&mut self, w: &Writer, span: Span) -> Option<EntityRef> {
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

    pub(super) fn nominal_record(
        &mut self,
        w: &mut Writer,
        t: TypeId,
    ) -> Result<TypeRecord, ExportError> {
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
}
