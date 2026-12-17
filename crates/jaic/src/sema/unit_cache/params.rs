//! The parameters a module is loaded with, as the name of its unit.
//!
//! Only values that read back as the same value and type can be part of a unit's name: a bool or a
//! string (untyped, as a literal gives them, or typed: they have one type either way), an
//! integer or enum member of a named type, and a type.
use super::records::{ArrayShape, EntityRef, SymValue, TypeRef, UnitRef};
use crate::intern::Sym;
use crate::sema::scope::{EntityState, Resolved, ScopeKind};
use crate::sema::{Compiler, ModuleId, TypeId, Value};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// The key `params` make in a unit's name, or `None` if one of them cannot be named.
    pub(in crate::sema) fn unit_params(
        &mut self,
        params: &[(Sym, Value, TypeId)],
    ) -> Option<Vec<(String, SymValue)>> {
        let mut key = Vec::with_capacity(params.len());

        for (name, value, ty) in params {
            let value = match (value, *ty) {
                (Value::Bool(v), TypeId::BOOL | TypeId::VOID) => SymValue::Bool(*v),
                (Value::String(v), TypeId::STRING | TypeId::VOID) => SymValue::String(v.to_vec()),
                (Value::Int(v), TypeId::S64) => SymValue::Int(*v),
                (Value::Type(t), TypeId::TYPE | TypeId::VOID) => {
                    SymValue::Type(self.param_type_ref(*t)?)
                }
                (Value::Int(v), ty)
                    if matches!(
                        self.ty.types.kind(ty),
                        TypeKind::Int { .. } | TypeKind::Enum(_) | TypeKind::Void
                    ) =>
                {
                    match self.param_type_ref(ty) {
                        Some(named) => SymValue::Constant(named, *v),
                        None if matches!(self.ty.types.kind(ty), TypeKind::Enum(_)) => {
                            SymValue::Anonymous(*v)
                        }
                        None => return None,
                    }
                }
                _ => return None,
            };

            key.push((name.as_str().to_owned(), value));
        }

        Some(key)
    }

    /// The parameters `key` stands for in this compile.
    pub(in crate::sema) fn unit_param_values(
        &mut self,
        key: &[(String, SymValue)],
    ) -> Option<Vec<(Sym, Value, TypeId)>> {
        let mut params = Vec::with_capacity(key.len());

        for (name, value) in key {
            let (value, ty) = match value {
                SymValue::Bool(v) => (Value::Bool(*v), TypeId::BOOL),
                SymValue::String(v) => (Value::String(v.as_slice().into()), TypeId::STRING),
                SymValue::Int(v) => (Value::Int(*v), TypeId::S64),
                SymValue::Type(t) => (Value::Type(self.find_param_type(t)?), TypeId::VOID),
                SymValue::Constant(t, v) => (Value::Int(*v), self.find_param_type(t)?),
                _ => return None,
            };

            params.push((Sym::intern(name), value, ty));
        }

        Some(params)
    }

    /// The unit `module` is, named by its entry file and the key of its parameters.
    pub(in crate::sema) fn unit_ref_of(&mut self, module: ModuleId) -> Option<UnitRef> {
        let data = &self.ns.modules[module.0 as usize];
        let path = self.unit_path(data.path.as_deref()?);
        let params = data.params.clone();

        Some(UnitRef {
            path,
            params: self.unit_params(&params)?,
        })
    }

    /// A type named without the numbers of one compile: by shape, or for a struct, enum or
    /// distinct type by the declaration at the top of a unit that makes it (its file's index
    /// and its name, then which of the declarations of that name it is).
    fn param_type_ref(&mut self, t: TypeId) -> Option<TypeRef> {
        Some(match self.ty.types.kind(t).clone() {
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
            TypeKind::String => TypeRef::String,
            TypeKind::Type => TypeRef::Type,
            TypeKind::Any => TypeRef::Any,
            TypeKind::Pointer(to) => TypeRef::Pointer(Box::new(self.param_type_ref(to)?)),
            TypeKind::Array {
                elem,
                kind,
            } => TypeRef::Array {
                elem: Box::new(self.param_type_ref(elem)?),
                kind: match kind {
                    ArrayKind::Fixed(n) => ArrayShape::Fixed(n),
                    ArrayKind::View => ArrayShape::View,
                    ArrayKind::Resizable => ArrayShape::Resizable,
                },
            },
            TypeKind::Struct(_) | TypeKind::Enum(_) | TypeKind::Distinct(_) => {
                if self.poly_parent_of(t).is_some() || self.ty.context_type == Some(t) {
                    return None;
                }

                let (module, file, name, ordinal) = self.declaration_at_top(t)?;

                TypeRef::Nominal {
                    entity: EntityRef {
                        unit: self.unit_ref_of(module)?,
                        path: vec![file.to_string(), name],
                        ordinal,
                    },
                    args: Vec::new(),
                }
            }
            _ => return None,
        })
    }

    /// The module, file (`u32::MAX` for the module's own scope), name and ordinal of the
    /// declaration at the top of a unit that makes `t`.
    fn declaration_at_top(&mut self, t: TypeId) -> Option<(ModuleId, u32, String, u32)> {
        let span = self.ty.types.declaration(t)?;
        let file_scope = *self.ns.file_scopes.get(&span.file)?;
        let module = self.scope(file_scope).module;
        let m = &self.ns.modules[module.0 as usize];
        let mut scopes = vec![(m.scope, u32::MAX)];

        scopes.extend(
            m.files
                .iter()
                .enumerate()
                .filter_map(|(i, f)| self.ns.file_scopes.get(f).map(|&scope| (scope, i as u32))),
        );

        for (scope, file) in scopes {
            if !matches!(self.scope(scope).kind, ScopeKind::Module | ScopeKind::File) {
                continue;
            }

            let found = self.scope_all_names(scope).iter().find_map(|(name, ents)| {
                let at = ents.iter().position(|&e| {
                    matches!(
                        &self.ns.entities[e.0 as usize].state,
                        EntityState::Done(Resolved::Const {
                            value: Value::Type(x),
                            ..
                        }) if *x == t
                    )
                })?;

                Some((name.to_string(), at as u32))
            });

            if let Some((name, ordinal)) = found {
                return Some((module, file, name, ordinal));
            }
        }

        None
    }

    /// The type `r` names in this compile.
    fn find_param_type(&mut self, r: &TypeRef) -> Option<TypeId> {
        Some(match r {
            TypeRef::Void => TypeId::VOID,
            TypeRef::Bool => TypeId::BOOL,
            TypeRef::Int {
                bits,
                signed,
            } => crate::types::Types::int(*bits, *signed),
            TypeRef::Float {
                bits,
            } => self.ty.types.intern(TypeKind::Float {
                bits: *bits,
            }),
            TypeRef::String => TypeId::STRING,
            TypeRef::Type => TypeId::TYPE,
            TypeRef::Any => self.ty.types.intern(TypeKind::Any),
            TypeRef::Pointer(to) => {
                let to = self.find_param_type(to)?;

                self.ty.types.pointer(to)
            }
            TypeRef::Array {
                elem,
                kind,
            } => {
                let elem = self.find_param_type(elem)?;

                self.ty.types.array(
                    elem,
                    match kind {
                        ArrayShape::Fixed(n) => ArrayKind::Fixed(*n),
                        ArrayShape::View => ArrayKind::View,
                        ArrayShape::Resizable => ArrayKind::Resizable,
                    },
                )
            }
            TypeRef::Nominal {
                entity,
                args,
            } if args.is_empty() => {
                let [file, name] = entity.path.as_slice() else {
                    return None;
                };
                let file: u32 = file.parse().ok()?;
                let module = (0..self.ns.modules.len())
                    .map(|i| ModuleId(i as u32))
                    .find(|&m| self.unit_ref_of(m).as_ref() == Some(&entity.unit))?;
                let data = &self.ns.modules[module.0 as usize];
                let scope = if file == u32::MAX {
                    data.scope
                } else {
                    *self.ns.file_scopes.get(data.files.get(file as usize)?)?
                };
                let id = *self
                    .scope_names(scope, Sym::intern(name))?
                    .get(entity.ordinal as usize)?;

                match self.resolve_entity(id).ok()? {
                    Resolved::Const {
                        value: Value::Type(t),
                        ..
                    } => t,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}
