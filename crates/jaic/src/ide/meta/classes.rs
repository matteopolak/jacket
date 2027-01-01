//! Declared types, token classes and reference targets.
use std::ops::Range;

use super::{IdeClass, Target, touches};
use crate::ast;
use crate::fxhash::HashMap;
use crate::ide::{IdeRef, IdeWhat};
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, Value, scope};
use crate::source::FileId;
use crate::source::Span;
use crate::types::{ArrayKind, TypeId, TypeKind, Types};

impl Compiler {
    /// Inferred types of declarations `x := value` in `file`: (name span, type), spelled in
    /// full so an edit can write them into the code.
    pub fn ide_declared_types(&self, file: FileId) -> Vec<(Span, String)> {
        self.declared_types(file, 0..u32::MAX, Types::full_name)
    }

    /// [`Self::ide_declared_types`] of the names that touch `within` (byte offsets), spelled to
    /// label the code, as inlay hints do: a type whose name would be cut short is named by its
    /// polymorphic struct alone.
    pub fn ide_declared_type_labels(
        &self,
        file: FileId,
        within: Range<u32>,
    ) -> Vec<(Span, String)> {
        self.declared_types(file, within, Types::label)
    }

    /// The types of the value constants `NAME :: value` that touch `within`: (name span, type),
    /// spelled to label the code and in full. Procedures, types, modules, `#code` and constants written with
    /// a type (`X : float : 1.0`) have none.
    pub fn ide_constant_type_labels(
        &self,
        file: FileId,
        within: Range<u32>,
    ) -> Vec<(Span, String, String)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let mut out: Vec<(Span, String, String)> = Vec::new();
        let mut seen: HashMap<Span, Option<usize>> = HashMap::default();

        for r in ide
            .refs
            .within(file, within.clone())
            .filter(|r| r.decl && r.span.file == file && touches(r.span, &within))
        {
            let IdeWhat::Entity(e) = r.what else {
                continue;
            };
            let entity = self.entity(e);
            let EntityKind::Decl {
                decl, ..
            } = &entity.kind
            else {
                continue;
            };
            let EntityState::Done(Resolved::Const {
                value,
                ty,
            }) = &entity.state
            else {
                continue;
            };

            if decl.kind != ast::DeclKind::Const
                || decl.ty.is_some()
                || matches!(
                    value,
                    Value::Type(_)
                        | Value::Proc(_)
                        | Value::Code(_)
                        | Value::Scope(_)
                        | Value::Void
                )
            {
                continue;
            }

            let name = self.ty.types.label(*ty);

            match seen.get(&r.span) {
                Some(Some(i)) if out[*i].1 != name => {
                    seen.insert(r.span, None);
                }
                Some(_) => {}
                None => {
                    seen.insert(r.span, Some(out.len()));
                    out.push((r.span, name, self.ty.types.full_name(*ty)));
                }
            }
        }

        out.retain(|(s, ..)| seen[s].is_some());
        out
    }

    fn declared_types(
        &self,
        file: FileId,
        within: Range<u32>,
        spell: fn(&Types, TypeId) -> String,
    ) -> Vec<(Span, String)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        // Each name's type in every body that declares it: an instance of a polymorphic
        // procedure declares it once, so the instances can differ.
        let mut rows: HashMap<Span, Vec<(String, Option<String>)>> = HashMap::default();
        let mut order: Vec<Span> = Vec::new();

        for r in ide
            .refs
            .within(file, within.clone())
            .filter(|r| r.decl && r.span.file == file && touches(r.span, &within))
        {
            let IdeWhat::Entity(e) = r.what else {
                continue;
            };
            let EntityKind::Local {
                ty, ..
            } = self.entity(e).kind
            else {
                continue;
            };
            let name = spell(&self.ty.types, ty);
            let general = self.in_polymorph_variables(e, ty);

            rows.entry(r.span)
                .or_insert_with(|| {
                    order.push(r.span);
                    Vec::new()
                })
                .push((name, general));
        }

        order
            .into_iter()
            .filter_map(|span| {
                let seen = rows.remove(&span)?;
                let (first, general) = &seen[0];

                if seen.iter().all(|(name, _)| name == first) {
                    return Some((span, first.clone()));
                }

                // The instances differ: say it with their type variables when each one does.
                let general = general.as_ref()?;

                seen.iter()
                    .all(|(_, g)| g.as_ref() == Some(general))
                    .then(|| (span, general.clone()))
            })
            .collect()
    }

    /// `ty`, the type of local `e`, written with the type variables (`T`, `*T`, `[] T`) of the
    /// polymorphic instance `e` is in; `None` when it is in none or mentions no variable.
    fn in_polymorph_variables(&self, e: EntityId, ty: TypeId) -> Option<String> {
        let mut scope = self.entity(e).scope;

        let bindings = loop {
            let s = self.scope(scope);

            if let (scope::ScopeKind::Proc, Some(p)) = (s.kind, s.proc)
                && let Some(b) = self.proc(p).bindings
            {
                break b;
            }

            scope = s.parent?;
        };
        let variables: Vec<(String, TypeId)> = self
            .scope_all_names(bindings)
            .iter()
            .flat_map(|(name, ids)| ids.iter().map(move |id| (name, *id)))
            .filter_map(|(name, id)| match self.entity(id).kind {
                EntityKind::Const {
                    value: Value::Type(t),
                    ..
                } => Some((name.to_string(), t)),
                _ => None,
            })
            .collect();

        self.spell_with(ty, &variables)
    }

    /// `ty` with each type in `variables` written as its name, or `None` when none occurs.
    fn spell_with(&self, ty: TypeId, variables: &[(String, TypeId)]) -> Option<String> {
        if let Some((name, _)) = variables.iter().find(|(_, t)| *t == ty) {
            return Some(name.clone());
        }

        match self.ty.types.kind(ty) {
            TypeKind::Pointer(t) => Some(format!("*{}", self.spell_with(*t, variables)?)),
            TypeKind::Array {
                elem,
                kind,
            } => {
                let elem = self.spell_with(*elem, variables)?;

                Some(match kind {
                    ArrayKind::Fixed(n) => format!("[{n}] {elem}"),
                    ArrayKind::View => format!("[] {elem}"),
                    ArrayKind::Resizable => format!("[..] {elem}"),
                })
            }
            _ => None,
        }
    }

    fn ide_class_of_entity(&self, id: EntityId) -> Option<IdeClass> {
        let e = self.entity(id);

        Some(match &e.kind {
            EntityKind::Local {
                ..
            } => IdeClass::Variable,
            EntityKind::Const {
                value: Value::Type(_),
                ..
            } => IdeClass::Type,
            EntityKind::Const {
                ..
            } => IdeClass::Constant,
            EntityKind::EnumMember {
                ..
            } => IdeClass::EnumMember,
            EntityKind::Import(_) => IdeClass::Module,
            EntityKind::Builtin(b) => match b {
                scope::Builtin::Type(_) => IdeClass::Type,
                scope::Builtin::Proc(_) => IdeClass::Function,
                scope::Builtin::TargetConstant(_) => IdeClass::Constant,
            },
            EntityKind::Placeholder | EntityKind::UnboundGenericParameter => return None,
            EntityKind::Decl {
                decl, ..
            } => match &e.state {
                EntityState::Done(
                    Resolved::Proc(p)
                    | Resolved::Const {
                        value: Value::Proc(p),
                        ..
                    },
                ) => {
                    if self.proc(*p).is_macro {
                        IdeClass::Macro
                    } else {
                        IdeClass::Function
                    }
                }
                EntityState::Done(Resolved::ProcSet(_)) => IdeClass::Function,
                EntityState::Done(Resolved::Global {
                    ..
                }) => IdeClass::Variable,
                EntityState::Done(
                    Resolved::Const {
                        value: Value::Type(_),
                        ..
                    }
                    | Resolved::PolyStruct(_),
                ) => IdeClass::Type,
                EntityState::Done(Resolved::Const {
                    ..
                }) => IdeClass::Constant,
                EntityState::Done(Resolved::Module(_) | Resolved::Library(_)) => IdeClass::Module,
                _ => {
                    use crate::ast::ExprKind as E;

                    match (decl.kind, decl.value.get().map(|v| &v.kind)) {
                        (_, Some(E::Proc(lit))) if lit.header.flags.expand() => IdeClass::Macro,
                        (_, Some(E::Proc(_))) => IdeClass::Function,
                        (_, Some(E::Struct(_) | E::Enum(_) | E::ProcType(_))) => IdeClass::Type,
                        (ast::DeclKind::Var, _) => IdeClass::Variable,
                        _ => IdeClass::Constant,
                    }
                }
            },
        })
    }

    /// How to color each recorded identifier of `file` that touches `within` (byte offsets).
    /// Declarations they name that the checker has not needed yet are resolved first: an alias
    /// such as `Mod :: #import "Module";` is a module only once it is, so the color would
    /// otherwise depend on which requests were made before.
    pub fn ide_classes(&mut self, file: FileId, within: Range<u32>) -> Vec<(Span, IdeClass)> {
        let pending: Vec<EntityId> = match self.ed.facts() {
            Some(ide) => ide
                .refs
                .iter()
                .filter(|r| r.span.file == file && touches(r.span, &within))
                .filter_map(|r| match r.what {
                    IdeWhat::Entity(e)
                        if matches!(self.entity(e).state, EntityState::Unresolved) =>
                    {
                        Some(e)
                    }
                    _ => None,
                })
                .collect(),
            None => return Vec::new(),
        };

        for id in pending {
            let _ = self.resolve_entity(id);
        }

        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let mut out = Vec::new();

        for r in ide
            .refs
            .iter()
            .filter(|r| r.span.file == file && touches(r.span, &within))
        {
            let class = match &r.what {
                IdeWhat::Entity(e) => match self.ide_class_of_entity(*e) {
                    Some(c) => c,
                    None => continue,
                },
                IdeWhat::Procs(ps) => {
                    if !ps.is_empty() && ps.iter().all(|&p| self.proc(p).is_macro) {
                        IdeClass::Macro
                    } else {
                        IdeClass::Function
                    }
                }
                IdeWhat::Type(_) => IdeClass::Type,
                IdeWhat::Module(_) => IdeClass::Module,
                // A parameter or result name of a procedure without a body is kept as a
                // member's, for named arguments, and is the variable it is with a body.
                IdeWhat::Member(_) if ide.param_names.contains(&r.span) => IdeClass::Variable,
                IdeWhat::Member(name) => match self.ty.types.kind(r.ty) {
                    TypeKind::Enum(en)
                        if self
                            .ty
                            .types
                            .enum_info(*en)
                            .members
                            .iter()
                            .any(|(m, _)| m == name) =>
                    {
                        IdeClass::EnumMember
                    }
                    _ => IdeClass::Field,
                },
            };

            out.push((r.span, class));
        }

        // A name several checks recorded (a baked copy of a procedure, an instance) is read-only
        // when any of them takes it for a constant, whichever check ran first; otherwise the last
        // one says.
        let mut at: crate::fxhash::HashMap<Span, usize> = crate::fxhash::HashMap::default();
        let mut merged: Vec<(Span, IdeClass)> = Vec::with_capacity(out.len());

        for (span, class) in out {
            if let Some(&i) = at.get(&span) {
                if merged[i].1 != IdeClass::Constant {
                    merged[i].1 = class;
                }
            } else {
                at.insert(span, merged.len());
                merged.push((span, class));
            }
        }

        merged
    }

    pub(super) fn ide_ref_at(&self, file: FileId, offset: u32) -> Option<IdeRef> {
        self.ed
            .facts()?
            .refs
            .iter()
            .filter(|r| r.span.file == file && r.span.start <= offset && offset <= r.span.end)
            .min_by_key(|r| r.innermost_key())
            .cloned()
    }

    pub(super) fn ide_targets(&self, r: &IdeRef) -> Vec<Target> {
        match &r.what {
            _ if let Some(alias) = r.alias => vec![self.ide_entity_target(alias)],
            // A type written by a name: what the name declares (`T` bound to `int` is not every
            // `int`).
            IdeWhat::Type(_) if let Some(e) = self.ed.facts().and_then(|i| i.type_name(r.span)) => {
                vec![self.ide_entity_target(e)]
            }
            IdeWhat::Entity(e) => vec![self.ide_entity_target(*e)],
            IdeWhat::Procs(ps) => ps.iter().map(|&p| Target::Proc(p)).collect(),
            IdeWhat::Type(t) => vec![Target::Type(*t)],
            IdeWhat::Module(m) => vec![Target::Module(*m)],
            IdeWhat::Member(_) => Vec::new(),
        }
    }

    /// Whether any target of `r` is in `wanted`: `ide_targets` without making the list, for the
    /// walks over every reference of the program.
    pub(super) fn ide_names_any(&self, r: &IdeRef, wanted: &[Target]) -> bool {
        match &r.what {
            _ if let Some(alias) = r.alias => wanted.contains(&self.ide_entity_target(alias)),
            IdeWhat::Type(_) if let Some(e) = self.ed.facts().and_then(|i| i.type_name(r.span)) => {
                wanted.contains(&self.ide_entity_target(e))
            }
            IdeWhat::Entity(e) => wanted.contains(&self.ide_entity_target(*e)),
            IdeWhat::Procs(ps) => ps.iter().any(|&p| wanted.contains(&Target::Proc(p))),
            IdeWhat::Type(t) => wanted.contains(&Target::Type(*t)),
            IdeWhat::Module(m) => wanted.contains(&Target::Module(*m)),
            IdeWhat::Member(_) => false,
        }
    }

    /// Whether constant `e` holding type `t` is the declaration of a struct or enum
    /// (`Item :: struct`), rather than another name for a type (`T` bound to it, an alias).
    pub(crate) fn ide_declares_type(&self, e: EntityId, t: crate::types::TypeId) -> bool {
        // A built-in name (`int`) is declared nowhere: its uses are the type's.
        if self.ide_entity_name_span(e).is_none() {
            return true;
        }

        if self.ed.facts().is_some_and(|i| i.stand_ins.contains(&t)) {
            return false;
        }

        let name = self.entity(e).name;

        match self.ty.types.kind(t) {
            TypeKind::Struct(s) => self.ty.types.struct_info(*s).name == name,
            TypeKind::Enum(en) => self.ty.types.enum_info(*en).name == name,
            _ => false,
        }
    }

    /// Whether `id` is a constant that only names another declaration (`half :: half_fast;`,
    /// `Point :: Vec;`, `Api :: Module.name;`). Its uses are of its own name, whatever it stands
    /// for.
    pub(crate) fn ide_is_alias(&self, id: EntityId) -> bool {
        matches!(
            &self.entity(id).kind,
            EntityKind::Decl { decl, .. }
                if decl.kind == ast::DeclKind::Const
                    && decl.ty.is_none()
                    && decl.names.len() == 1
                    && decl.value.get().is_some_and(|v| {
                        matches!(v.kind, ast::ExprKind::Ident(_, _) | ast::ExprKind::Member(..))
                    })
        )
    }

    /// What the entity `e` stands for in find-references.
    fn ide_entity_target(&self, e: EntityId) -> Target {
        let declared = || {
            Target::Declared(
                self.ide_entity_name_span(e).unwrap_or(self.entity(e).span),
                self.entity(e).name,
            )
        };
        let e = &e;

        match &self.entity(*e).state {
            EntityState::Done(
                Resolved::Proc(p)
                | Resolved::Const {
                    value: Value::Proc(p),
                    ..
                },
            ) if !self.ide_is_alias(*e) => Target::Proc(*p),
            EntityState::Done(Resolved::Const {
                value: Value::Type(t),
                ..
            }) if self.ide_declares_type(*e, *t) => Target::Type(*t),
            EntityState::Done(Resolved::Module(m)) => Target::Module(*m),
            _ => match &self.entity(*e).kind {
                EntityKind::Const {
                    value: Value::Type(t),
                    ..
                } if self.ide_declares_type(*e, *t) => Target::Type(*t),
                // A name an enum borrows with `using` is the member it was borrowed from.
                EntityKind::EnumMember {
                    initializer: crate::sema::enums::Initializer::Alias(original),
                    ..
                } => self.ide_entity_target(*original),
                EntityKind::Local {
                    ..
                }
                | EntityKind::Const {
                    ..
                }
                | EntityKind::UnboundGenericParameter => declared(),
                _ => Target::Entity(*e),
            },
        }
    }
}
