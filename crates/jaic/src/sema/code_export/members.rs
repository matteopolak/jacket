//! `resolved_declaration` of the name after a `.`, where what stands before it says which
//! declarations it can name: a struct, an enum, a module, or a variable of a struct type.
use super::super::scope::{EntityId, EntityKind, Resolved};
use super::Exporter;
use crate::records::FieldRef;
use crate::sema::{ScopeId, Sym, TypeId, Value, ast};

/// Where the members of what stands before a `.` are declared.
enum Base {
    Struct(TypeId),
    Enum(TypeId),
    Module(ScopeId),
}

/// The declaration a member name refers to.
enum Member {
    Entity(EntityId),
    /// A field, declared in the body of the struct `owner`.
    Field(TypeId),
}

impl Exporter<'_> {
    /// The `Code_Ident` of the member `name` of `base`, with the declaration when it is known.
    pub(super) fn member_ident(&mut self, base: &ast::Expr, name: ast::Ident) -> i64 {
        let id = self.name_ident(name.name, name.span);

        // Only a reader of `resolved_declaration` pays for the lookup.
        if !self.reads("Code_Ident", "resolved_declaration") {
            return id;
        }

        let decl = self
            .member_base(base)
            .and_then(|base| match self.member(&base, name.name)? {
                Member::Entity(entity) => self.entity_declaration(name.name, entity),
                Member::Field(owner) => self.field_declaration(owner, name.name),
            });

        if let Some(decl) = decl {
            let ty = match self.r.field(decl, "type") {
                Some(FieldRef::Ref(ty)) => ty,
                _ => 0,
            };

            if let Some(rec) = self.r.get_mut(id) {
                rec.ptr("resolved_declaration", decl).ptr("type", ty);
            }
        }

        id
    }

    fn member_base(&mut self, e: &ast::Expr) -> Option<Base> {
        match &e.kind {
            ast::ExprKind::Ident(name, _) => {
                // A local of the exported code has no type here.
                if self.locals.iter().any(|&(local, _)| local == *name) {
                    return None;
                }

                let scope = self.scope;
                let c = self.c.as_deref_mut()?;
                let id = *c.lookup(scope, *name).ok()?.first()?;

                self.entity_base(id)
            }
            ast::ExprKind::Member(base, name, _) => {
                let base = self.member_base(base)?;

                match self.member(&base, name.name)? {
                    Member::Entity(id) => self.entity_base(id),
                    Member::Field(owner) => {
                        let c = self.c.as_deref_mut()?;
                        let (_, ty) = c.find_member(owner, name.name, e.span).ok()??;

                        self.type_base(ty)
                    }
                }
            }
            _ => None,
        }
    }

    fn entity_base(&mut self, id: EntityId) -> Option<Base> {
        let c = self.c.as_deref_mut()?;

        if let EntityKind::Local {
            ty, ..
        } = c.entity(id).kind
        {
            return self.type_base(ty);
        }

        match c.resolve_entity(id).ok()? {
            Resolved::Const {
                value: Value::Type(ty),
                ..
            } => self.type_base(ty),
            Resolved::Const {
                ty, ..
            }
            | Resolved::Global {
                ty, ..
            } => self.type_base(ty),
            Resolved::Module(module) => Some(Base::Module(c.ns.modules[module.0 as usize].scope)),
            _ => None,
        }
    }

    fn type_base(&mut self, ty: TypeId) -> Option<Base> {
        let types = &self.c.as_deref()?.ty.types;
        let ty = types.pointee(ty).unwrap_or(ty);

        if types.as_struct(types.repr_struct(ty)).is_some() {
            Some(Base::Struct(ty))
        } else if matches!(types.kind(ty), crate::types::TypeKind::Enum(_)) {
            Some(Base::Enum(ty))
        } else {
            None
        }
    }

    fn member(&mut self, base: &Base, name: Sym) -> Option<Member> {
        let c = self.c.as_deref_mut()?;

        match *base {
            Base::Struct(ty) => {
                if let Some(ids) = c.struct_constant(ty, name).ok()? {
                    return ids.first().copied().map(Member::Entity);
                }

                Some(Member::Field(ty))
            }
            Base::Enum(ty) => {
                let scope = *c.ty.enum_member_scopes.get(&ty)?;

                c.scope_names(scope, name)?
                    .first()
                    .copied()
                    .map(Member::Entity)
            }
            Base::Module(scope) => c
                .lookup(scope, name)
                .ok()?
                .first()
                .copied()
                .map(Member::Entity),
        }
    }

    /// The field `name` written in the body of the struct `owner`, as its declaration reads.
    fn field_declaration(&mut self, owner: TypeId, name: Sym) -> Option<i64> {
        let c = self.c.as_deref_mut()?;
        let owner = c.ty.types.as_struct(c.ty.types.repr_struct(owner))?;
        let source = c.ty.struct_asts.get(&owner)?;
        let (scope, lit) = (source.scope, source.lit.clone());

        if let Some(&decl) = c.meta.export.field_decls.get(&(scope, name)) {
            return (decl != 0).then_some(decl);
        }

        let (stmt, at) = lit.body.iter().find_map(|stmt| match &stmt.kind {
            ast::StmtKind::Decl(d) => d
                .names
                .iter()
                .position(|n| n.name == name)
                .map(|at| (stmt, at)),
            _ => None,
        })?;

        // A field whose type names itself finds nothing while it is being exported.
        c.meta.export.field_decls.insert((scope, name), 0);

        // The declaration is not part of the tree being exported: read in the struct's own
        // scope, with its nodes and locals kept apart.
        let outer_scope = std::mem::replace(&mut self.scope, scope);
        let outer_sub = std::mem::take(&mut self.sub);
        let outer_locals = std::mem::take(&mut self.locals);
        let outer_blocks = self.open_blocks.len();
        let record = self.stmt(stmt);
        let decl = match &stmt.kind {
            ast::StmtKind::Decl(d) if d.names.len() > 1 => self.compound_members.get(at).copied(),
            _ => record,
        };

        self.open_blocks.truncate(outer_blocks);
        self.locals = outer_locals;
        self.sub = outer_sub;
        self.scope = outer_scope;
        self.c
            .as_deref_mut()?
            .meta
            .export
            .field_decls
            .insert((scope, name), decl.unwrap_or(0));
        decl
    }
}
