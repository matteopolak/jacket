//! Enum declarations retain source order while values resolve through the ordinary entity graph.
use super::err_help;
use super::lower::Operand;
use super::scope::{EntityKind, EntityState, Resolved, ScopeKind};
use super::{Arc, Compiler, EntityId, Result, ScopeId, Span, Sym, TypeId, Value, ast, err};
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::types::{EnumInfo, LayoutState, TypeKind};

#[derive(Clone, Debug)]
pub enum Initializer {
    /// Boxed: an expression is larger than anything else an entity's kind holds.
    Explicit(Box<ast::Expr>),
    Implicit {
        previous: Option<EntityId>,
        flags: bool,
    },
    /// A name `using` lends from another enum: the member it was borrowed from, not a copy.
    Alias(EntityId),
    /// Selection/insertion must establish the preceding declaration before this value exists.
    PendingOrder,
}

fn may_declare_members(items: &[ast::EnumItem]) -> bool {
    items.iter().any(|item| match item {
        ast::EnumItem::Member(_) | ast::EnumItem::Insert(_) | ast::EnumItem::Using(..) => true,
        ast::EnumItem::If {
            then_items,
            else_items,
            ..
        } => may_declare_members(then_items) || may_declare_members(else_items),
    })
}

impl Compiler {
    /// Declares the enum type for `lit`, named `name` and written in `scope`, and resolves its members. The base type is `lit.base`, else `u32` for a flags enum and `s64` otherwise.
    pub fn new_enum_type(
        &mut self,
        name: Sym,
        lit: &Arc<ast::EnumLit>,
        scope: ScopeId,
    ) -> Result<TypeId> {
        let base = match &lit.base {
            Some(base) => self.eval_type(scope, base)?,
            None if lit.flags_enum => TypeId::U32,
            None => TypeId::S64,
        };
        let ty = self.ty.types.new_enum(EnumInfo {
            name,
            base,
            members: Arc::from([]),
            is_flags: lit.flags_enum,
            specified: lit.specified,
            complete: lit.complete,
            loose_of: None,
            span: lit.span,
        });

        self.ty.nominal_origins.insert(ty, (lit.span, scope));

        if let Some(base) = &lit.base {
            self.ty.enum_base_spans.insert(ty, base.span);
        }

        let TypeKind::Enum(enum_id) = *self.ty.types.kind(ty) else {
            unreachable!()
        };
        let members_scope = self.new_hidden_scope(scope);

        if name.as_str() != "enum" {
            self.add_const(members_scope, name, lit.span, Value::Type(ty), TypeId::TYPE);
        }

        self.ty.enum_member_scopes.insert(ty, members_scope);
        let mut loose = None;
        let result: Result<()> = (|| {
            let mut declarations = Vec::new();

            self.collect_enum_items(
                &lit.items,
                members_scope,
                ty,
                lit.flags_enum,
                &mut None,
                &mut declarations,
            )?;
            let mut members = Vec::with_capacity(declarations.len());
            let mut entities = Vec::with_capacity(declarations.len());

            for id in declarations {
                let Resolved::Const {
                    value: Value::Int(value),
                    ..
                } = self.resolve_entity(id)?
                else {
                    unreachable!()
                };
                let name = self.entity(id).name;

                members.push((name, value));
                entities.push((name, id));
            }

            loose = self.ty.types.set_enum_members(ty, members.into());
            self.ty.enum_member_entities.insert(enum_id, entities);
            Ok(())
        })();

        self.ty.enum_member_scopes.remove(&ty);
        result?;
        self.describe_again(ty, lit.span)?;

        if let Some(loose) = loose {
            self.describe_again(loose, lit.span)?;
        }

        Ok(ty)
    }

    /// The value of a name an enum borrows with `using`: its original member's, once resolved.
    pub(crate) fn borrowed_enum_value(&self, id: EntityId) -> Option<i128> {
        let EntityKind::EnumMember {
            initializer: Initializer::Alias(original),
            ..
        } = &self.entity(id).kind
        else {
            return None;
        };

        match &self.entity(*original).state {
            EntityState::Done(Resolved::Const {
                value: Value::Int(value),
                ..
            }) => Some(*value),
            _ => None,
        }
    }

    fn collect_enum_items(
        &mut self,
        items: &[ast::EnumItem],
        scope: ScopeId,
        ty: TypeId,
        flags: bool,
        previous: &mut Option<EntityId>,
        out: &mut Vec<EntityId>,
    ) -> Result<()> {
        // Declare a lexical list before evaluating values or its structural directives.
        // Only selected branches/actual inserted lists call this method, so inactive names
        // neither collide nor shadow outer declarations.
        let mut preceding = *previous;
        let mut known_order = true;
        let mut direct = Vec::new();

        for item in items {
            let ast::EnumItem::Member(member) = item else {
                if may_declare_members(std::slice::from_ref(item)) {
                    known_order = false;
                }

                continue;
            };

            if self
                .scope_names(scope, member.name.name)
                .is_some_and(|ids| {
                    ids.iter()
                        .any(|&id| matches!(self.entity(id).kind, EntityKind::EnumMember { .. }))
                })
            {
                return Err(self.duplicate_enum_member(scope, member.name.name, member.name.span));
            }

            let initializer = match &member.value {
                Some(value) => Initializer::Explicit(Box::new(value.clone())),
                None if known_order => Initializer::Implicit {
                    previous: preceding,
                    flags,
                },
                None => Initializer::PendingOrder,
            };
            let id = self.add_entity(
                scope,
                member.name.name,
                member.name.span,
                EntityKind::EnumMember {
                    ty,
                    initializer,
                },
                true,
            );

            direct.push(id);
            preceding = Some(id);
            known_order = true;
            let TypeKind::Enum(enum_id) = *self.ty.types.kind(ty) else {
                unreachable!()
            };

            self.ide_note_enum_member(enum_id, member.name.name, member.name.span);
        }

        let mut direct = direct.into_iter();

        for item in items {
            match item {
                ast::EnumItem::Member(member) => {
                    let id = direct.next().unwrap();

                    if member.value.is_none() {
                        self.entity_mut(id).kind = EntityKind::EnumMember {
                            ty,
                            initializer: Initializer::Implicit {
                                previous: *previous,
                                flags,
                            },
                        };
                    }

                    out.push(id);
                    *previous = Some(id);
                }
                ast::EnumItem::If {
                    cond,
                    then_items,
                    else_items,
                } => {
                    let selected = self.eval_static_condition(scope, cond)?;

                    self.collect_enum_items(
                        if selected {
                            then_items
                        } else {
                            else_items
                        },
                        scope,
                        ty,
                        flags,
                        previous,
                        out,
                    )?;
                }
                ast::EnumItem::Using(using) => {
                    self.collect_enum_using(&using.value, &using.filter, scope, ty)?;
                }
                ast::EnumItem::Insert(value) => {
                    let inserted = self.eval_insert_enum_items(scope, value)?;

                    self.collect_enum_items(&inserted, scope, ty, flags, previous, out)?;
                }
            }
        }

        Ok(())
    }

    /// `using Other;` in an enum body makes `Other`'s names reachable through this enum, with
    /// their values. They are not members of this enum, and do not shift its numbering.
    fn collect_enum_using(
        &mut self,
        value: &ast::Expr,
        filter: &ast::UsingFilter,
        scope: ScopeId,
        ty: TypeId,
    ) -> Result<()> {
        if matches!(filter, ast::UsingFilter::Map(_)) {
            return err_help(
                Code::EnumBodyInvalid,
                value.span,
                "`using,map` is not supported in an enum body",
                "bring in names with `using,only(...)` or `using,except(...)`, or declare the members yourself",
            );
        }

        // The names a written list gives (a computed one has no name of its own to point at).
        let written: Vec<ast::Ident> = match filter {
            ast::UsingFilter::Only(names) | ast::UsingFilter::Except(names) => names.clone(),
            _ => Vec::new(),
        };
        let filter = self.resolve_name_filter(scope, filter)?;
        let source = self.eval_type(scope, value)?;
        let TypeKind::Enum(source_id) = *self.ty.types.kind(source) else {
            return err_help(
                Code::EnumBodyInvalid,
                value.span,
                "`using` in an enum body needs an enum type",
                "name another enum, as in `using Color;`",
            );
        };

        self.reject_missing_only_names(source, &filter)?;
        let strict = self.ty.types.enums[source_id.0 as usize]
            .loose_of
            .map_or(source_id, |t| match self.ty.types.kind(t) {
                TypeKind::Enum(strict) => *strict,
                _ => source_id,
            });
        let members = self
            .ty
            .enum_member_entities
            .get(&strict)
            .cloned()
            .unwrap_or_default();
        let TypeKind::Enum(enum_id) = *self.ty.types.kind(ty) else {
            unreachable!()
        };

        for (source_name, original) in members {
            for listed in written.iter().filter(|n| n.name == source_name) {
                let declared = self.entity(original).span;

                self.ide_note_enum_filter_name(listed.span, declared);
            }

            let Some(name) = super::using::filter_target(&filter, source_name) else {
                continue;
            };

            if self.scope_names(scope, name).is_some_and(|ids| {
                ids.iter()
                    .any(|&id| matches!(self.entity(id).kind, EntityKind::EnumMember { .. }))
            }) {
                return Err(self.duplicate_enum_member(scope, name, value.span));
            }

            // The name stands where the member was declared: every answer for it (hover,
            // definition, references, rename) is the answer for the member itself.
            let declared = self.entity(original).span;
            let alias = self.add_entity(
                scope,
                name,
                declared,
                EntityKind::EnumMember {
                    ty,
                    initializer: Initializer::Alias(original),
                },
                true,
            );

            // `E.name` names `Other`'s member: go to definition and rename reach it.
            self.ide_note_enum_member(enum_id, name, declared);
            // Reachable as `E.name`, but not a member of `E`: it is not listed or counted.
            self.ty
                .enum_borrowed
                .entry(ty)
                .or_default()
                .push((name, alias));
        }

        Ok(())
    }

    pub(super) fn resolve_enum_initializer(
        &mut self,
        scope: ScopeId,
        ty: TypeId,
        initializer: &Initializer,
        span: Span,
    ) -> Result<Resolved> {
        let (value, at) = match initializer {
            Initializer::Explicit(expr) => {
                let value = match self.eval_const(scope, expr, Some(ty))? {
                    Operand::Const {
                        value: Value::Int(value),
                        ..
                    } => value,
                    other => {
                        return err_help(
                            Code::EnumValue,
                            expr.span,
                            format!(
                                "enum value must be an integer constant, found {}",
                                self.describe(&other)
                            ),
                            "write a whole number, or a constant that evaluates to one",
                        );
                    }
                };
                (value, expr.span)
            }
            Initializer::Implicit {
                previous,
                flags,
            } => {
                let value = if let Some(id) = previous {
                    let Resolved::Const {
                        value: Value::Int(value),
                        ..
                    } = self.resolve_entity(*id)?
                    else {
                        unreachable!()
                    };

                    if *flags {
                        // A flag in the sign bit of a signed type is held as a negative number.
                        let pattern = match self.ty.types.int_info(ty) {
                            Some((bits, _)) => crate::int_arith::wrap(value, bits, false),
                            None => value,
                        };

                        if pattern == 0 {
                            1
                        } else if pattern < 0 || pattern & (pattern - 1) != 0 {
                            return err_help(
                                Code::EnumValue,
                                span,
                                format!(
                                    "the previous flag value {value} is not a single flag, so the next one cannot be assigned automatically"
                                ),
                                "give this member an explicit value, such as `:: 4`",
                            );
                        } else {
                            pattern << 1
                        }
                    } else {
                        let next = value + 1;

                        // Counting on never wraps: the next number has to be one the type holds.
                        if let Some((bits, signed)) = self.ty.types.int_info(ty)
                            && signed
                            && next >= 1i128 << (bits - 1)
                        {
                            return Err(self.enum_value_out_of_range(
                                ty,
                                next,
                                (u32::from(bits), signed),
                                span,
                            ));
                        }

                        next
                    }
                } else {
                    i128::from(*flags)
                };
                (value, span)
            }
            Initializer::Alias(original) => {
                let Resolved::Const {
                    value: Value::Int(value),
                    ..
                } = self.resolve_entity(*original)?
                else {
                    unreachable!()
                };
                (value, span)
            }
            Initializer::PendingOrder => {
                return err_help(
                    Code::EnumDeclarationOrder,
                    span,
                    "the number of this enum member is not known yet",
                    "it follows an `#if` or `#insert` that is still being expanded; give the member an explicit value, as in `B = 1;`",
                );
            }
        };

        // A value written as a bit pattern is the number the type reads it as.
        let value = match self.ty.types.int_info(ty) {
            Some((bits, signed)) => {
                if !super::convert::int_constant_fits(value, bits, signed, true) {
                    return Err(self.enum_value_out_of_range(
                        ty,
                        value,
                        (u32::from(bits), signed),
                        at,
                    ));
                }

                crate::int_arith::wrap(value, bits, signed)
            }
            None => value,
        };

        Ok(Resolved::Const {
            value: Value::Int(value),
            ty,
        })
    }

    fn eval_insert_enum_items(
        &mut self,
        scope: ScopeId,
        value: &ast::Expr,
    ) -> Result<Vec<ast::EnumItem>> {
        let Operand::Const {
            value: Value::String(text),
            ..
        } = self.eval_insert_operand(scope, value)?
        else {
            return err_help(
                Code::EnumBodyInvalid,
                value.span,
                "`#insert` in an enum body needs a string",
                "insert the members as text, as in `#insert \"A; B;\";`",
            );
        };
        let text = format!(
            "__jaic_enum :: enum {{\n{}\n}};",
            String::from_utf8_lossy(&text)
        );
        let parsed = self.parse_inserted(value.span, text.into())?;

        match parsed.stmts.first().map(|stmt| &stmt.kind) {
            Some(ast::StmtKind::Decl(decl)) => match decl.value.get().map(|value| &value.kind) {
                Some(E::Enum(lit)) => Ok(lit.items.clone()),
                _ => err(
                    Code::EnumBodyInvalid,
                    value.span,
                    "could not parse inserted enum members",
                ),
            },
            _ => err(
                Code::EnumBodyInvalid,
                value.span,
                "could not parse inserted enum members",
            ),
        }
    }
}

impl Compiler {
    /// The type of the variable or struct member declared as `x: enum { ... };` in `scope` or
    /// around it whose enum has the member `name`: such an enum's values enter the variable's
    /// scope, or the struct's. `None` when no scope has one, or the nearest one has two.
    pub(in crate::sema) fn anonymous_enum_with_member(
        &mut self,
        scope: ScopeId,
        name: Sym,
    ) -> Result<Option<TypeId>> {
        let mut at = Some(scope);

        while let Some(scope) = at {
            let mut found = Vec::new();
            let variables = self.ns.anonymous_enum_variables.get(&scope);

            for id in variables.cloned().unwrap_or_default() {
                let Some(ty) = self.anonymous_enum_variable(id)? else {
                    continue;
                };

                if self.type_has_member(ty, name)? && !found.contains(&ty) {
                    found.push(ty);
                }
            }

            if let ScopeKind::Struct(owner) = self.scope(scope).kind {
                let mut members = Vec::new();

                self.anonymous_member_enums(owner, &mut members)?;

                for ty in members {
                    if self.type_has_member(ty, name)? && !found.contains(&ty) {
                        found.push(ty);
                    }
                }
            }

            if !found.is_empty() {
                return Ok(match found[..] {
                    [ty] => Some(ty),
                    _ => None,
                });
            }

            at = self.scope(scope).parent;
        }

        Ok(None)
    }

    /// Adds the enums of no name that members of the struct `ty` have, its anonymous `struct`
    /// and `union` members included.
    fn anonymous_member_enums(&mut self, ty: TypeId, out: &mut Vec<TypeId>) -> Result<()> {
        let Some(s) = self.ty.types.as_struct(ty) else {
            return Ok(());
        };
        let fields: Vec<(Option<Sym>, TypeId, bool)> =
            if let Some(members) = self.struct_members(s)? {
                members
                    .fields
                    .iter()
                    .map(|f| (f.name, f.ty, f.using))
                    .collect()
            } else if self.ty.types.struct_info(s).layout == LayoutState::Done {
                let fields = &self.ty.types.struct_info(s).fields;

                fields.iter().map(|f| (f.name, f.ty, f.using)).collect()
            } else {
                // The members are being collected: those declared so far.
                let Some(scope) = self.ty.struct_asts.get(&s).map(|src| src.scope) else {
                    return Ok(());
                };
                let declared: Vec<_> = self
                    .ty
                    .field_declarations
                    .get(&scope)
                    .into_iter()
                    .flat_map(|fields| fields.values())
                    .filter(|decl| {
                        matches!(
                            decl.ty.as_ref().map(|t| &t.kind),
                            Some(ast::ExprKind::Enum(_))
                        )
                    })
                    .cloned()
                    .collect();
                let mut fields = Vec::new();

                for decl in declared {
                    fields.push((None, self.resolve_field_decl_type(scope, &decl)?, false));
                }

                fields
            };

        for (name, field, using) in fields {
            if self.is_anonymous_enum(field) {
                out.push(field);
            } else if using
                && name.is_none()
                && self
                    .ty
                    .types
                    .as_struct(field)
                    .is_some_and(|s| self.ty.types.struct_info(s).name.as_str() == "anonymous")
            {
                self.anonymous_member_enums(field, out)?;
            }
        }

        Ok(())
    }

    /// Remember `id`, bound in `scope`, if it may be a variable with an enum of no name.
    pub(in crate::sema) fn note_anonymous_enum_variable(&mut self, scope: ScopeId, id: EntityId) {
        let may_be = match &self.entity(id).kind {
            EntityKind::Local {
                ty, ..
            } => self.is_anonymous_enum(*ty),
            EntityKind::Decl {
                decl, ..
            } => {
                decl.kind != ast::DeclKind::Const
                    && matches!(
                        decl.ty.as_ref().map(|t| &t.kind),
                        Some(ast::ExprKind::Enum(_))
                    )
            }
            _ => false,
        };

        if may_be {
            self.ns
                .anonymous_enum_variables
                .entry(scope)
                .or_default()
                .push(id);
        }
    }

    fn is_anonymous_enum(&self, ty: TypeId) -> bool {
        matches!(*self.ty.types.kind(ty), TypeKind::Enum(e)
            if self.ty.types.enum_info(e).name.as_str() == "enum")
    }

    /// The type of the entity `id` when it is a variable with an enum of no name.
    fn anonymous_enum_variable(&mut self, id: EntityId) -> Result<Option<TypeId>> {
        let ty = match &self.entity(id).kind {
            EntityKind::Local {
                ty, ..
            } => *ty,
            EntityKind::Decl {
                ..
            } => match self.resolve_entity(id)? {
                Resolved::Global {
                    ty, ..
                } => ty,
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };

        Ok(self.is_anonymous_enum(ty).then_some(ty))
    }
}
