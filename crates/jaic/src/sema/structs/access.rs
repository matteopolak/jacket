//! Member access expressions and the types of promoted and pending members.
use super::model::{FieldUsing, StructMembers};
use crate::diagnostics::{Code, Diagnostic};
use crate::ide::Recorder;
use crate::sema::err_help;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::scope::{EntityId, EntityKind, Found, Resolved, ScopeKind};
use crate::sema::{
    Arc, Compiler, ModuleId, Result, ScopeId, Span, Sym, TypeId, Value, ast, err, scope,
};
use crate::types::{ArrayKind, LayoutState, TypeKind};

impl Compiler {
    /// The type already found for the call `e` in `scope` (see `code_call_types`).
    fn known_code_type(&self, e: &ast::Expr, scope: ScopeId) -> Option<TypeId> {
        let (body, ty) = self.code_call_types.get(&(e.span, scope))?;
        let (ast::CodeBody::Expr(known) | ast::CodeBody::Null(known)) = &**body else {
            return None;
        };

        known.same_shape(e).then_some(*ty)
    }

    /// Warns when code outside `module` names, as `Module.name`, something the module declares
    /// under `#scope_module`, unless its file lies in the module's own folder. The name still
    /// resolves.
    fn warn_module_private(&mut self, scope: ScopeId, module: ModuleId, name: Sym, span: Span) {
        if self.scope(scope).module == module {
            return;
        }

        let data = &self.ns.modules[module.0 as usize];
        let declared: Vec<EntityId> = self
            .scope_names(data.scope, name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&id| !self.entity(id).file_private)
            .collect();
        // Module parameters are not exported either, and `Module.NAME` is how they are read.
        let private =
            |&id: &EntityId| !self.entity(id).exported && !data.param_entities.contains(&id);

        if declared.is_empty()
            || !declared.iter().all(private)
            || self.in_module_folder(span, module)
        {
            return;
        }

        let module_name = data.name.clone();
        let declared_at = self.entity(declared[0]).span;

        self.warn(
            Diagnostic::new(
                Code::ModulePrivateName,
                span,
                format!("`{name}` is private to the module `{module_name}`"),
            )
            .with_note(declared_at, "declared under `#scope_module` here")
            .with_help(format!(
                "use what `{module_name}` exports, or declare `{name}` under `#scope_export`"
            )),
        );
    }

    /// Checks the member access `base.name`, looking through a pointer to its target, and returns the place, value or constant it names.
    pub fn member_access(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: Operand,
        name: Sym,
        span: Span,
    ) -> Result<Operand> {
        let receiver = crate::ide::lifetimes::LifetimeOperand::of(&base);
        let base_ty = base.ty();
        let indirect = self.ty.types.is_pointer(base_ty);
        let descriptor_ty = self.ty.types.pointee(base_ty).unwrap_or(base_ty);
        let descriptor = matches!(
            self.ty.types.kind(descriptor_ty),
            TypeKind::Array { .. } | TypeKind::String
        );
        let result = self.member_access_inner(f, scope, base, name, span);

        if !f.type_only
            && let Ok(op) = &result
            && let Some(record) = &mut f.lifetimes
        {
            use crate::ide::lifetimes::{LifetimeEvent, LifetimeOperand};

            if self
                .ty
                .types
                .as_struct(self.ty.types.repr_struct(descriptor_ty))
                .is_some_and(|st| {
                    let info = self.ty.types.struct_info(st);
                    info.is_union || info.fields.iter().any(|field| field.overlay)
                })
            {
                record.push(f.b.current, LifetimeEvent::Barrier);
            }

            let field = LifetimeOperand::of(op);

            if let (LifetimeOperand::Place(base), LifetimeOperand::Place(field)) = (receiver, field)
                && let Some(region) = record.elements.get(&base).copied()
            {
                record.elements.insert(field, region);
            }

            record.push(
                f.b.current,
                LifetimeEvent::Field {
                    base: receiver,
                    result: field,
                    name,
                    indirect,
                    descriptor,
                    base_ty,
                    result_ty: op.ty(),
                    span,
                },
            );
        }

        result
    }

    fn member_access_inner(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: Operand,
        name: Sym,
        span: Span,
    ) -> Result<Operand> {
        match base {
            Operand::Type(t) => return self.type_member(f, scope, t, name, span),
            Operand::Module(m) => {
                return match self.module_member_lookup(m, name)? {
                    Found::Using(entry, member) => self.using_member(f, scope, entry, member, span),
                    Found::Entities(ids) if ids.is_empty() => {
                        Err(Box::new(self.no_module_member(m, name, span)))
                    }
                    Found::Entities(ids) => {
                        self.warn_module_private(scope, m, name, span);
                        let result = self.entities_operand(f, scope, &ids, span);

                        // Preserve the actual lookup identity for IDE references, just
                        // as check_ident does. Set it after operand resolution because
                        // an initializer may itself resolve other named expressions.
                        if result.is_ok() {
                            self.ed.resolved(span, ids[0]);
                        }

                        result
                    }
                };
            }
            Operand::Const {
                value: Value::String(ref s),
                ..
            } if name.as_str() == "count" => return Ok(Operand::untyped_int(s.len() as i128)),
            // `caller.name` on a `Scope`: the name as written in that scope.
            Operand::Const {
                value: Value::Scope(target),
                ..
            } => return self.scope_member(f, scope, target, name, span),
            // `code.type`: the type of a Code expression, checked where it was written.
            Operand::Const {
                value: Value::Code(code),
                ..
            } if name.as_str() == "type" => {
                let body = self.pr.codes[code.0 as usize].clone();

                // A block yields no value, so `#if body.type == void` tells it from an expression.
                if matches!(&*body, ast::CodeBody::Block(_)) {
                    return Ok(Operand::Type(TypeId::VOID));
                }

                let (ast::CodeBody::Expr(e) | ast::CodeBody::Null(e)) = &*body else {
                    return err_help(
                        Code::StructOnlyCodeExpression,
                        span,
                        "only Code that holds one expression has a type",
                        "use `.type` on code written as `#code expression` or `#code { ... }`, not on a single statement",
                    );
                };

                if matches!(&*body, ast::CodeBody::Null(_)) {
                    return err(
                        Code::CodeNullHasNoType,
                        span,
                        "`#code,null` holds no expression, so it has no type",
                    );
                }

                let code_scope = self.pr.code_scopes[code.0 as usize];

                if let Some(ty) = self.known_code_type(e, code_scope) {
                    return Ok(Operand::Type(ty));
                }

                if !self.codes_being_typed.insert(code) {
                    return err(
                        Code::CyclicCompileTime,
                        e.span,
                        "the type of this Code depends on itself",
                    );
                }

                let checked = self.check_expr_no_emit(code_scope, e);

                self.codes_being_typed.remove(&code);

                let ty = match checked? {
                    Operand::Const {
                        ty,
                        value,
                        untyped: true,
                        ..
                    } => self.ty.default_untyped(ty, &value),
                    other => other.ty(),
                };

                let ty = self.ty.written_type(ty);

                if matches!(e.kind, ast::ExprKind::Call { .. }) {
                    self.code_call_types
                        .insert((e.span, code_scope), (body.clone(), ty));
                }

                return Ok(Operand::Type(ty));
            }
            Operand::Const {
                ty, ..
            } if matches!(
                self.ty.types.kind(ty),
                TypeKind::Array {
                    kind: ArrayKind::Fixed(_),
                    ..
                }
            ) && name.as_str() == "count" =>
            {
                let TypeKind::Array {
                    kind: ArrayKind::Fixed(n),
                    ..
                } = *self.ty.types.kind(ty)
                else {
                    unreachable!()
                };
                return Ok(Operand::untyped_int(n as i128));
            }
            _ => {}
        }

        let ty = base.ty();

        // `value.MEMBER` on an enum value yields the member constant (`flags.POLYMORPHIC`).
        if matches!(self.ty.types.kind(ty), TypeKind::Enum(_)) && self.type_has_member(ty, name)? {
            return self.type_member(f, scope, ty, name, span);
        }

        // Fixed arrays: count is constant, data is the base address.
        if let TypeKind::Array {
            elem,
            kind: ArrayKind::Fixed(n),
        } = *self.ty.types.kind(self.ty.types.repr(ty))
        {
            match name.as_str() {
                "count" => return Ok(Operand::untyped_int(n as i128)),
                "data" => {
                    let p = self.ty.types.pointer(elem);

                    // An empty array has no storage: its data is null, as for an empty view.
                    if n == 0 {
                        return Ok(Operand::Const {
                            ty: p,
                            value: Value::Null,
                            untyped: false,
                            origin: Origin::Computed,
                        });
                    }

                    let (_, addr) = self.storage_address(f, base, span)?;

                    return Ok(Operand::Value {
                        ty: p,
                        val: addr,
                    });
                }
                _ => {
                    return err_help(
                        Code::StructFixedArray,
                        span,
                        format!("a fixed array has no member `{name}`"),
                        "a fixed array has the members `count` and `data`",
                    );
                }
            }
        }

        // Auto-dereference one level of pointer to struct.
        let (target, addr) = match self.ty.types.pointee(ty) {
            Some(p)
                if p != TypeId::VOID
                    && !matches!(
                        self.ty.types.kind(p),
                        TypeKind::Int { .. } | TypeKind::Float { .. } | TypeKind::Bool
                    ) =>
            {
                let (_, v) = self.rvalue(f, base, span)?;
                (p, v)
            }
            _ => {
                if let Some(ids) = self.struct_constant(ty, name)? {
                    return self.constant_operand(f, scope, &ids, span);
                }

                let (_, addr) = self.storage_address(f, base, span)?;
                (ty, addr)
            }
        };

        // Pointer to fixed array: `p.count`.
        if let TypeKind::Array {
            kind: ArrayKind::Fixed(n),
            elem,
        } = *self.ty.types.kind(target)
        {
            return match name.as_str() {
                "count" => Ok(Operand::untyped_int(n as i128)),
                "data" => {
                    let p = self.ty.types.pointer(elem);

                    Ok(Operand::Value {
                        ty: p,
                        val: addr,
                    })
                }
                _ => err_help(
                    Code::StructFixedArray,
                    span,
                    format!("a fixed array has no member `{name}`"),
                    "a fixed array has the members `count` and `data`",
                ),
            };
        }

        if let Some((path, mty, origin)) =
            self.find_member_in(target, name, span, &mut Vec::new())?
        {
            let a = self.apply_path(f, addr, &path);

            if let Some((s, index)) = origin {
                self.note_member_read(s, index);
            }

            let parameters = origin
                .and_then(|origin| self.pr.callable_fields.get(&origin))
                .cloned();

            return Ok(Operand::Place {
                ty: mty,
                addr: a,
            }
            .with_callable(parameters));
        }

        if let Some(ids) = self.struct_constant(target, name)? {
            return self.constant_operand(f, scope, &ids, span);
        }

        if self.is_stand_in(target) {
            // The value is unknown because an earlier error already said why: its members
            // are unknown too, not wrong.
            let ty = self.ide_stand_in_member(target, name, span);
            return Ok(self.ide_sketch_value(f, ty, span));
        }

        Err(Box::new(self.no_member(target, name, span)))
    }

    pub(super) fn field_using_filter(
        &mut self,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
        ty: TypeId,
    ) -> Result<Option<ast::UsingFilter>> {
        let Some(filter) = decl.using_filter().filter(|_| decl.using) else {
            return Ok(None);
        };
        let key = (scope, decl.id);

        if let Some(filter) = self.ty.field_filter_cache.get(&key) {
            return Ok(Some(filter.clone()));
        }

        if !self.ty.field_filter_pending.insert(key) {
            return err(
                Code::UsingFilterInvalid,
                decl.span,
                "cycle in struct using filters",
            );
        }

        let result = self.filter_using_entry(scope, scope::UsingEntry::Type(ty), filter, decl.span);

        self.ty.field_filter_pending.remove(&key);
        let resolved = match result? {
            scope::UsingEntry::Filtered(_, filter) => (*filter).clone(),
            _ => filter.clone(),
        };

        self.ty.field_filter_cache.insert(key, resolved.clone());
        Ok(Some(resolved))
    }

    pub(in crate::sema) fn declared_promoted_field_type(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<TypeId>> {
        let ScopeKind::Struct(owner_ty) = self.scope(scope).kind else {
            return Ok(None);
        };
        self.declared_promoted_field_type_inner(scope, name, span, &mut vec![(owner_ty, name)])
    }

    fn declared_promoted_field_type_inner(
        &mut self,
        scope: ScopeId,
        name: Sym,
        span: Span,
        searched: &mut Vec<(TypeId, Sym)>,
    ) -> Result<Option<TypeId>> {
        let ScopeKind::Struct(owner_ty) = self.scope(scope).kind else {
            return Ok(None);
        };
        let owner = self.ty.types.as_struct(owner_ty).unwrap();
        let candidates = self
            .ty
            .field_using_order
            .get(&scope)
            .cloned()
            .unwrap_or_else(|| {
                // Before conditional/insert expansion, only direct declarations are available.
                self.ty.struct_asts[&owner]
                    .lit
                    .body
                    .iter()
                    .filter_map(|stmt| match &stmt.kind {
                        ast::StmtKind::Decl(decl)
                            if decl.using && decl.kind == ast::DeclKind::Var =>
                        {
                            Some(FieldUsing::Declaration(scope, decl.clone()))
                        }
                        _ => None,
                    })
                    .collect()
            });

        for candidate in candidates {
            let (ty, filter) = match candidate {
                FieldUsing::Declaration(home, decl) => {
                    let ty = self.resolve_field_decl_type(home, &decl)?;
                    let filter = self
                        .field_using_filter(home, &decl, ty)?
                        .unwrap_or(ast::UsingFilter::None);

                    (ty, filter)
                }
                FieldUsing::Inline(ty, filter) => (ty, filter),
            };
            let Some(target) = crate::sema::using::filter_target(&filter, name) else {
                continue;
            };

            if let Some(member_ty) = self.declared_member_type(ty, target, span, searched)? {
                self.ide_note_member_use(span, self.ty.types.pointee(ty).unwrap_or(ty), target);
                return Ok(Some(member_ty));
            }
        }

        Ok(None)
    }

    /// A member's declared type, without an offset or a storage-layout dependency.
    pub(super) fn declared_member_type(
        &mut self,
        ty: TypeId,
        name: Sym,
        span: Span,
        searched: &mut Vec<(TypeId, Sym)>,
    ) -> Result<Option<TypeId>> {
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);
        let ty = self.ty.types.repr_struct(ty);

        if searched.contains(&(ty, name)) {
            return Ok(None);
        }

        let Some(record) = self.ty.types.as_struct(ty) else {
            return Ok(self
                .builtin_member(ty, name.as_str(), span)?
                .map(|(ty, _)| ty));
        };

        searched.push((ty, name));

        if let Some(members) = self.struct_members(record)? {
            let result = self.collected_member_type(ty, &members, name, span, searched);

            searched.pop();

            return result;
        }

        // Its members are being collected: only what is declared so far.
        let scope = self.ty.struct_asts[&record].scope;
        let result = if let Some(decl) = self
            .ty
            .field_declarations
            .get(&scope)
            .and_then(|fields| fields.get(&name))
            .cloned()
        {
            self.resolve_field_decl_type(scope, &decl).map(Some)
        } else {
            self.declared_promoted_field_type_inner(scope, name, span, searched)
        };

        searched.pop();
        result
    }

    /// `declared_member_type` in a struct whose members are collected: its fields, then what its
    /// `using` fields and member aliases reach, in the order a member access looks.
    fn collected_member_type(
        &mut self,
        owner: TypeId,
        members: &StructMembers,
        name: Sym,
        span: Span,
        searched: &mut Vec<(TypeId, Sym)>,
    ) -> Result<Option<TypeId>> {
        if let Some(field) = members.fields.iter().find(|f| f.name == Some(name)) {
            return Ok(Some(field.ty));
        }

        for field in members.fields.iter().filter(|f| f.using) {
            let Some(target) = crate::sema::using::filter_target(&field.filter, name) else {
                continue;
            };

            if let Some(ty) = self.declared_member_type(field.ty, target, span, searched)? {
                return Ok(Some(ty));
            }
        }

        'aliases: for alias in &members.aliases {
            let Some(target) = alias.target_name(name) else {
                continue;
            };
            let mut at = owner;

            for &step in &alias.path {
                match self.declared_member_type(at, step, span, &mut Vec::new())? {
                    Some(ty) => at = ty,
                    None => continue 'aliases,
                }
            }

            if let Some(ty) = self.declared_member_type(at, target, span, &mut Vec::new())? {
                return Ok(Some(ty));
            }
        }

        Ok(None)
    }

    pub(in crate::sema) fn pending_struct_field_type(
        &mut self,
        ty: TypeId,
        name: Sym,
        span: Span,
    ) -> Result<Option<TypeId>> {
        let Some(s) = self.ty.types.as_struct(self.ty.types.repr_struct(ty)) else {
            return Ok(None);
        };

        if self.ty.types.struct_info(s).layout != LayoutState::InProgress {
            return Ok(None);
        }

        let scope = self.ty.struct_asts[&s].scope;
        let Some(decl) = self
            .ty
            .field_declarations
            .get(&scope)
            .and_then(|fields| fields.get(&name))
            .cloned()
        else {
            return self.declared_promoted_field_type(scope, name, span);
        };
        let ty = self.resolve_field_decl_type(scope, &decl)?;
        let declared = decl
            .names
            .iter()
            .find(|n| n.name == name)
            .map_or(decl.span, |n| n.span);

        self.ide_note_named_field(span, name, declared, ty);
        Ok(Some(ty))
    }

    /// The value of the struct constant `ids` that `name` at `span` named. The use is noted after
    /// the value is checked: an initializer that names something (`count :: N;`) would otherwise
    /// take the name's place as the last one resolved.
    fn constant_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        ids: &[EntityId],
        span: Span,
    ) -> Result<Operand> {
        let operand = self.entities_operand(f, scope, ids, span);

        if operand.is_ok()
            && let Some(&first) = ids.first()
        {
            self.ed.resolved(span, first);
        }

        operand
    }

    pub(super) fn type_member(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        t: TypeId,
        name: Sym,
        span: Span,
    ) -> Result<Operand> {
        // `array.type` where `array: *Struct(...)` is bound as a type (implicit polymorphs).
        if let Some(p) = self.ty.types.pointee(t)
            && self.ty.types.as_struct(p).is_some()
            && let Some(ids) = self.struct_constant(p, name)?
        {
            return self.constant_operand(f, scope, &ids, span);
        }

        match self.ty.types.kind(t).clone() {
            // `Direction.loose`: the enum type that takes any value of its integer type.
            TypeKind::Enum(_) if name.as_str() == "loose" => {
                Ok(Operand::Type(self.ty.types.loose_enum(t)))
            }
            TypeKind::Enum(e) => {
                if let Some(&member_scope) = self.ty.enum_member_scopes.get(&t)
                    && let Some(ids) = self.scope_names(member_scope, name).cloned()
                    && ids
                        .iter()
                        .any(|&id| matches!(self.entity(id).kind, EntityKind::EnumMember { .. }))
                {
                    return self.entities_operand(f, member_scope, &ids, span);
                }

                if let Some(&(_, v)) = self
                    .ty
                    .types
                    .enum_info(e)
                    .members
                    .iter()
                    .find(|(n, _)| *n == name)
                {
                    return Ok(Operand::Const {
                        ty: t,
                        value: Value::Int(v),
                        untyped: false,
                        origin: Origin::Computed,
                    });
                }

                if let Some(&(_, borrowed)) = self
                    .ty
                    .enum_borrowed
                    .get(&t)
                    .and_then(|names| names.iter().find(|(n, _)| *n == name))
                {
                    let Resolved::Const {
                        value: Value::Int(v),
                        ..
                    } = self.resolve_entity(borrowed)?
                    else {
                        unreachable!()
                    };

                    return Ok(Operand::Const {
                        ty: t,
                        value: Value::Int(v),
                        untyped: false,
                        origin: Origin::Computed,
                    });
                }

                Err(Box::new(self.no_member(t, name, span)))
            }
            TypeKind::Struct(_) => {
                if let Some(ids) = self.struct_constant(t, name)? {
                    return self.constant_operand(f, scope, &ids, span);
                }

                if let Some(ty) = self.pending_struct_field_type(t, name, span)? {
                    return Ok(Operand::Type(ty));
                }

                // `Type.field` without an instance names the field's type, for reaching its
                // constants (`Anim.joint_map.Entry`).
                if let Some((_, field_ty)) = self.find_member(t, name, span)? {
                    return Ok(Operand::Type(field_ty));
                }

                err_help(
                    Code::StructTypeNoConstant,
                    span,
                    format!(
                        "`{}` has no constant or member named `{name}`",
                        self.ty.types.name(t)
                    ),
                    "name a constant declared in the type, or a member to get its type",
                )
            }
            TypeKind::Array {
                kind: ArrayKind::Fixed(n),
                ..
            } if name.as_str() == "count" => Ok(Operand::untyped_int(n as i128)),
            TypeKind::Distinct(d) => {
                let base = self.ty.types.distincts[d.0 as usize].base;
                self.type_member(f, scope, base, name, span)
            }
            _ => Err(Box::new(self.no_member(t, name, span))),
        }
    }
}
