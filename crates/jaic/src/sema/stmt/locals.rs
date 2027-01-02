//! Local declarations and `using` statements.
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::ir;
use crate::sema::TypeState;
use crate::sema::Value;
use crate::sema::block_names::DeclaredBy;
use crate::sema::convert::Site;
use crate::sema::exported_variables::{is_exported_procedure, reject_export};
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::scope::{EntityKind, Resolved, UsingEntry};
use crate::sema::{
    Arc, Compiler, Diagnostic, EntityId, ProcId, Result, ScopeId, Span, Sym, TypeId, ast, err,
};
use crate::types::TypeKind;

impl Compiler {
    /// The type `decl` writes, which must be one a variable can have.
    pub(in crate::sema) fn declared_type(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &ast::Decl,
    ) -> Result<Option<TypeId>> {
        let Some(written) = &decl.ty else {
            return Ok(None);
        };
        let ty = self.eval_type_in(f, scope, written)?;

        self.require_value_type(ty, written.span)?;
        Ok(Some(ty))
    }

    pub(super) fn check_local_decl(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &Arc<ast::Decl>,
    ) -> Result<()> {
        reject_local_export(decl)?;

        let target = if decl.backtick {
            f.macros.last().map_or(scope, |m| m.caller_scope)
        } else {
            scope
        };

        if decl.kind == ast::DeclKind::Const {
            if decl.backtick
                && let Some(call) = f.macros.last().map(|m| m.call)
            {
                for name in &decl.names {
                    for block in [target, scope] {
                        self.check_unused_outside(block, name, decl, (call, DeclaredBy::Macro))?;
                    }
                }
            }

            if !f.hoisted_consts.contains(&(scope, decl.id)) {
                self.declare_local_consts(target, scope, decl)?;
            }

            return Ok(());
        }

        let span = decl.span;
        let declared = self.declared_type(f, scope, decl)?;

        // `x := n / 100.0;` and `x := ifx c then 0.9 else 0.1;` get their type from untyped float
        // constants, so `x` is a `float32` like `x := 0.9;`.
        let hint = declared.or_else(|| {
            decl.value
                .get()
                .and_then(|v| self.untyped_float_default(scope, v))
        });
        // Evaluate the initializers before the names come into scope.
        let mut values = self.check_decl_values(f, scope, decl, hint)?;

        values.resize(decl.names.len(), None);
        let existing = |i: usize| decl.existing().get(i).copied().unwrap_or(false);

        for (i, (name, value)) in decl.names.iter().zip(values).enumerate() {
            let target = if decl.backtick_names().get(i).copied().unwrap_or(false) {
                f.macros.last().map_or(scope, |m| m.caller_scope)
            } else {
                target
            };

            if existing(i) {
                // `a=, b := ...` assigns to a variable that is already in scope.
                let Some(value) = value else {
                    return err(
                        Code::InternalError,
                        name.span,
                        "internal compiler error: assignment without a value",
                    );
                };

                // `a, b:, _ = f()` discards the value of `_`, as `a, _ = f()` does.
                if name.name.as_str() == "_" && decl.targets().get(i).is_none_or(Option::is_none) {
                    continue;
                }

                // `ok:, t.str = f()` assigns to a member, index or dereference.
                let place = if let Some(Some(e)) = decl.targets().get(i) {
                    self.reject_constant_target(f, scope, e)?;
                    self.check_expr(f, scope, e, None)?
                } else {
                    let expr = ast::Expr {
                        kind: ast::ExprKind::Ident(name.name),
                        span: name.span,
                        parens: None,
                        id: crate::ast::AstId::fresh(),
                    };

                    // `n=, m := f();` writes `n` as `n = 1;` does.
                    self.reject_constant_target(f, scope, &expr)?;

                    let place = self.check_ident(f, scope, name.name, None, name.span)?;

                    if self.ed.is_live() {
                        self.ide_note_expr(&expr, &place, false);
                    }

                    place
                };
                let place = place.without_callable();
                let Operand::Place {
                    ty,
                    addr,
                } = place
                else {
                    let target = ast::Expr {
                        kind: ast::ExprKind::Ident(name.name),
                        span: name.span,
                        parens: None,
                        id: crate::ast::AstId::fresh(),
                    };
                    return Err(self.not_assignable(scope, &target, &place));
                };
                let value = self.convert(f, value, ty, Site::name(name.span))?;
                let (_, v) = self.rvalue(f, value, name.span)?;

                self.store_value(f, ty, addr, v, name.span)?;
                // As an assignment statement: what the editor knew of the variable's value
                // before no longer holds.
                let written = match decl.targets().get(i) {
                    Some(Some(e)) => e.clone(),
                    _ => ast::Expr {
                        kind: ast::ExprKind::Ident(name.name),
                        span: name.span,
                        parens: None,
                        id: crate::ast::AstId::fresh(),
                    },
                };

                self.ide_note_assign(scope, &[written], span);

                continue;
            }

            let ty = match (declared, &value) {
                (Some(t), _) => t,
                // `x := 1.0;` declares a `float32` (`TypeState::declared_untyped`).
                (
                    None,
                    Some(Operand::Const {
                        ty,
                        value: value @ Value::Float(..),
                        untyped: true,
                        ..
                    }),
                ) => self.ty.declared_untyped(*ty, value),
                (None, Some(op)) => {
                    let settled = self.settle_untyped(op.clone(), None);

                    match settled {
                        Operand::Procs(p) if p.len() == 1 => self.proc_type(p[0], span)?,
                        Operand::Type(_) | Operand::PolyStruct(_) => TypeId::TYPE,
                        // `x := call();` of a procedure that returns nothing declares a `void`
                        // variable after making the call.
                        Operand::Void => TypeId::VOID,
                        // `p := null;` declares a `*void`.
                        ref o if o.ty() == TypeId::NULL => self.ty.types.pointer(TypeId::VOID),
                        other => other.ty(),
                    }
                }
                (None, None) => {
                    return crate::sema::err_help(
                        Code::DeclarationNeedsType,
                        span,
                        "declaration needs a type or a value",
                        "`---` leaves the variable uninitialized and says nothing about its type: write the type, such as `x: int = ---;`",
                    );
                }
            };

            self.ensure_storage_type(ty, span)?;
            let size = self.size_of(ty, span)?;
            let mut align = self.align_of(ty, span)?;

            if let Some(a) = &decl.align() {
                align = align.max(self.eval_int(scope, a)? as u64);
            }

            let addr = f.b.alloca(size.max(1), align);

            let callable = if matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) {
                match &decl.ty {
                    Some(source) => self.callable_expression_parameters(scope, Some(source))?,
                    None => match &value {
                        Some(op) => self.callable_operand_parameters(op)?,
                        None => None,
                    },
                }
            } else {
                None
            };
            let callable = Self::callable_declared_notes(callable, &decl.notes);

            match value {
                Some(Operand::Void) if ty == TypeId::VOID => {}
                Some(op) => {
                    let value_site = match decl.value.get() {
                        // Several names may split one call's results: no edit stands for one.
                        Some(v)
                            if decl.names.len() > 1
                                && matches!(v.kind, E::Call { .. } | E::Run { .. }) =>
                        {
                            Site::one_of(v)
                        }
                        Some(v) => Site::from(v),
                        None => Site::opaque(span),
                    };
                    let op = self
                        .convert(f, op, ty, value_site)
                        .map_err(|e| self.declared_type_mismatch(e, decl, decl.names.len() == 1))?;
                    let (_, v) = self.rvalue(f, op, span)?;

                    self.store_value(f, ty, addr, v, span)?;
                }
                None if decl.value.is_none() => self.init_default(f, ty, addr, span)?,
                None => {}
            }

            // `_` discards a value: it names no local (but `using _ := *x;` still uses).
            let discard = name.name.as_str() == "_";

            if discard && !decl.using {
                self.note_declared(f, scope, (decl.id, i), ty, None);
                continue;
            }

            if !discard {
                self.reject_using_redeclaration(target, name.name, name.span)?;
            }

            if !discard && self.declares_local(target, name.name) {
                let mut d = Diagnostic::new(
                    Code::AlreadyDeclaredScope,
                    name.span,
                    format!("`{}` is already declared in this scope", name.name),
                )
                .with_label("declared again here");

                if let Some(first) = self.local_declaration(target, name.name) {
                    d = d.with_note(first, format!("`{}` is first declared here", name.name));
                }

                let help = if decl.value.is_some() {
                    format!(
                        "to change its value, assign with `{} = ...`; to make a new variable, use another name",
                        name.name
                    )
                } else {
                    "use another name for the new variable".to_string()
                };

                return Err(Box::new(d.with_help(help)));
            }

            let depth = self.scope(target).proc_depth;
            let kind = EntityKind::Local {
                ty,
                addr,
                depth,
            };
            let e = self.add_entity(target, name.name, name.span, kind.clone(), false);

            self.note_declared(f, scope, (decl.id, i), ty, Some(e));

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::Local {
                        place: addr,
                        ty,
                        scope: target,
                        name: name.name,
                        span: name.span,
                    },
                );
            }

            if let Some(info) = callable {
                self.pr.callable_entities.insert(e, info);
            }

            self.debug_var(f, target, name.name, name.span, (ty, addr), 0);

            if target != scope {
                if let Some(call) = f.macros.last().map(|m| m.call) {
                    self.ns.macro_declared.insert(e, call);
                }

                // A backtick name is visible to the rest of the macro body too.
                let alias = self.add_entity(scope, name.name, name.span, kind, false);

                if let Some(info) = self.pr.callable_entities.get(&e).cloned() {
                    self.pr.callable_entities.insert(alias, info);
                }
            }

            if decl.using {
                let entry = self.filter_using_entry(
                    scope,
                    UsingEntry::Place {
                        ty,
                        entity: e,
                    },
                    decl.using_filter().unwrap_or(&ast::UsingFilter::None),
                    name.span,
                )?;

                self.push_variable_using(target, entry, name.span)?;
                self.debug_lends(
                    f,
                    addr,
                    decl.using_filter().unwrap_or(&ast::UsingFilter::None),
                );
            }
        }

        Ok(())
    }

    /// `using` on the parameter `entity`, whose value is at `addr`.
    pub(in crate::sema) fn use_parameter(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        (ty, addr): (TypeId, ir::Val),
        entity: EntityId,
        filter: Option<&ast::UsingFilter>,
        span: Span,
    ) -> Result<()> {
        let mut entry = UsingEntry::Place {
            ty,
            entity,
        };

        if let Some(filter) = filter {
            entry = self.filter_using_entry(scope, entry, filter, span)?;
        }

        self.push_using(scope, entry);
        self.debug_lends(f, addr, filter.unwrap_or(&ast::UsingFilter::None));
        Ok(())
    }

    /// A bare `struct { ... }` or `union { ... }` statement in a body: an anonymous local of that
    /// type whose members are in scope directly, as they are in a struct body.
    pub(super) fn declare_anonymous_aggregate(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lit: &Arc<ast::StructLit>,
        span: Span,
    ) -> Result<()> {
        let name = Sym::intern("anonymous");

        self.check_struct_modify(name, lit)?;
        let ty = self.new_struct_type(name, lit.clone(), scope, Vec::new(), None);

        self.ensure_storage_type(ty, span)?;
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let addr = f.b.alloca(size.max(1), align);

        self.init_default(f, ty, addr, span)?;
        let depth = self.scope(scope).proc_depth;
        let entity = self.add_entity(
            scope,
            Sym::intern("\u{0}using"),
            span,
            EntityKind::Local {
                ty,
                addr,
                depth,
            },
            false,
        );
        let entry = UsingEntry::Place {
            ty,
            entity,
        };

        self.push_variable_using(scope, entry, span)
    }

    /// Where the local `name` in `scope` was declared.
    fn local_declaration(&self, scope: ScopeId, name: Sym) -> Option<Span> {
        let ids = self.scope_names(scope, name)?;

        ids.iter()
            .find(|&&e| takes_name(&self.entity(e).kind))
            .map(|&e| self.entity(e).span)
    }

    /// A returned value that does not fit the procedure's result type: a note points at the
    /// type it had to match in the procedure's header.
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the diagnostic is boxed because the error type carries it boxed; callers pass it through `map_err`"
    )]
    pub(super) fn return_type_mismatch(
        &self,
        mut e: Box<Diagnostic>,
        proc: Option<ProcId>,
        index: usize,
    ) -> Box<Diagnostic> {
        if e.code != Code::TypeMismatch {
            return e;
        }

        let Some(p) = proc else {
            return e;
        };
        let header = &self.proc(p).lit.header;

        if let Some(ty) = header.returns.get(index).and_then(|r| r.ty.as_ref()) {
            e.notes.insert(
                0,
                (ty.span, "expected because of this return type".to_string()),
            );
        }

        e
    }

    /// A value that does not fit the declared type of `x: T = value;`: the error points at
    /// the value, with the type it had to match as a note.
    #[expect(
        clippy::unnecessary_box_returns,
        reason = "the diagnostic is boxed because the error type carries it boxed; callers pass it through `map_err`"
    )]
    fn declared_type_mismatch(
        &self,
        mut e: Box<Diagnostic>,
        decl: &ast::Decl,
        single: bool,
    ) -> Box<Diagnostic> {
        if !single || e.code != Code::TypeMismatch {
            return e;
        }

        if let (Some(value), Some(ty)) = (decl.value.get(), &decl.ty) {
            e.span = value.span;
            e.notes
                .insert(0, (ty.span, "expected because of this type".to_string()));
        }

        e
    }

    /// Whether `scope` itself already holds a runtime local called `name`.
    pub(crate) fn declares_local(&self, scope: ScopeId, name: Sym) -> bool {
        self.scope_names(scope, name)
            .is_some_and(|ids| ids.iter().any(|&e| takes_name(&self.entity(e).kind)))
    }

    /// The initializer operands of a declaration, one per name where the declaration gives
    /// enough values: `a, b := f()` splits a multi-value call, `a, b := 0` repeats the value,
    /// and `a, b := 1, 2` pairs them up.
    /// `float32`, when the type of `e` is `float64` only because an untyped float constant in it
    /// has no other type to take (`n / 100.0` with an integer `n`, `ifx c then 0.9 else WIDTH`, `ticks() / 1000.0`),
    /// and `float32` when the context asks for it. A variable declared from `e` has that type.
    fn untyped_float_default(&mut self, scope: ScopeId, e: &ast::Expr) -> Option<TypeId> {
        // Casts and the like have a type of their own that a hint must not change; a call's
        // result is one too, and the hint only reaches an operator that combines it with an
        // untyped float constant (`SDL_GetTicks() / 1000.0`).
        fn arithmetic(e: &ast::Expr) -> bool {
            match &e.kind {
                E::Float(..)
                | E::Int(..)
                | E::Ident(..)
                | E::Member(..)
                | E::Index(..)
                | E::Call {
                    ..
                } => true,
                E::Unary(ast::UnOp::Neg | ast::UnOp::Plus, inner) => arithmetic(inner),
                E::Binary(
                    ast::BinOp::Add
                    | ast::BinOp::Sub
                    | ast::BinOp::Mul
                    | ast::BinOp::Div
                    | ast::BinOp::Rem,
                    lhs,
                    rhs,
                ) => arithmetic(lhs) && arithmetic(rhs),
                E::Ifx {
                    then_value: Some(then_value),
                    else_value: Some(else_value),
                    is_static: false,
                    ..
                } => arithmetic(then_value) && arithmetic(else_value),
                _ => false,
            }
        }

        if !matches!(e.kind, E::Binary(..) | E::Ifx { .. }) || !arithmetic(e) {
            return None;
        }

        // The expression is looked at without making any code, reporting what it cannot decide or
        // recording the types it has under each guess.
        let type_with = |c: &mut Self, expected: Option<TypeId>| {
            let recorded = c.ed.set_aside();
            let ty = c.probing_types(|c| {
                let mut scratch = c.scratch_ctx(scope);
                let op = c.check_expr(&mut scratch, scope, e, expected).ok()?;

                Some(c.settle_untyped(op, expected).ty())
            });

            c.ed.put_back(recorded);
            ty
        };

        (type_with(self, None)? == TypeId::F64
            && type_with(self, Some(TypeId::F32))? == TypeId::F32)
            .then_some(TypeId::F32)
    }

    fn check_decl_values(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &ast::Decl,
        declared: Option<TypeId>,
    ) -> Result<Vec<Option<Operand>>> {
        let names = decl.names.len();
        let Some(first) = decl.value.get() else {
            return Ok(vec![None; names]);
        };

        if matches!(first.kind, E::Uninit) {
            return Ok(vec![None; names]);
        }

        if !decl.extra_values().is_empty() {
            let exprs: Vec<&ast::Expr> =
                std::iter::once(first).chain(decl.extra_values()).collect();

            if exprs.len() != names {
                return Err(self.count_mismatch(decl.span, (names, "names"), exprs.len(), &exprs));
            }

            let mut values = Vec::new();

            for e in exprs {
                let op = self.check_expr(f, scope, e, declared)?;

                values.push(Some(if decl.existing().is_empty() {
                    op
                } else {
                    // Snapshot, so assigning to an earlier name cannot change a later value.
                    let op = self.settle_untyped(op, declared);
                    let (ty, v) = self.rvalue(f, op, e.span)?;
                    let tmp = self.spill(f, ty, v, e.span)?;
                    let val = match self.ir_ty(ty) {
                        Some(t) => f.b.load(t, tmp),
                        None => tmp,
                    };

                    Operand::Value {
                        ty,
                        val,
                    }
                }));
            }

            return Ok(values);
        }

        // `x, y := #run f();` keeps each of f's results, as the constant form does.
        if names > 1
            && let E::Run {
                body, ..
            } = &first.kind
            && matches!(&**body, ast::RunBody::Expr(_))
        {
            let ops = self.eval_const_all(scope, first)?;

            if ops.len() < names {
                return Err(self.count_mismatch(first.span, (names, "names"), ops.len(), &[]));
            }

            return Ok(ops.into_iter().take(names).map(Some).collect());
        }

        self.pr.last_call_must = None;
        let first_op = self.check_expr(f, scope, first, declared)?;

        if names > 1 {
            self.check_ifx_value_counts(first.span)?;
        }

        // An `ifx` whose branches are calls splits like a call.
        let call = matches!(first.kind, E::Call { .. });

        if call || matches!((&first.kind, &first_op), (E::Ifx { .. }, Operand::Multi(_))) {
            self.check_must_used(first.span, names)?;
            // `a, b := f(1);` with one result: the call has too few values to split.
            let count = match &first_op {
                Operand::Multi(vals) => vals.len(),
                Operand::Void => 0,
                _ => 1,
            };

            if names > 1 && count < names {
                return Err(Box::new(
                    Diagnostic::new(Code::NamesButCall,
                        first.span,
                        format!(
                            "{names} names but the call returns {count} value{}",
                            if count == 1 {
                                ""
                            } else {
                                "s"
                            }
                        ),
                    )
                    .with_help(format!(
                        "name only the {count} value{} the call returns, or call something that returns {names}",
                        if count == 1 {
                            ""
                        } else {
                            "s"
                        }
                    )),
                ));
            }
        }

        Ok(match first_op {
            Operand::Multi(vals) if names > 1 => vals.into_iter().map(Some).collect(),
            // `a, b := 0;` gives every name the same value.
            op => vec![Some(op); names],
        })
    }

    pub(super) fn check_using(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        value: &ast::Expr,
        filter: &ast::UsingFilter,
    ) -> Result<()> {
        if let E::Ident(name) = &value.kind {
            let ids = self.lookup(scope, *name)?;

            if let Some(&id) = ids.first() {
                match self.entity(id).kind.clone() {
                    EntityKind::Local {
                        ty,
                        addr,
                        ..
                    } => {
                        self.ty.check_using_target(ty, value.span)?;
                        let entry = self.filter_using_entry(
                            scope,
                            UsingEntry::Place {
                                ty,
                                entity: id,
                            },
                            filter,
                            value.span,
                        )?;

                        self.push_variable_using(scope, entry, value.span)?;
                        self.debug_lends(f, addr, filter);
                        self.ide_note_entity_use(value.span, id, ty);

                        return Ok(());
                    }
                    _ => {
                        if let Resolved::Global {
                            ty, ..
                        } = self.resolve_entity(id)?
                        {
                            self.ty.check_using_target(ty, value.span)?;
                            let entry = self.filter_using_entry(
                                scope,
                                UsingEntry::Place {
                                    ty,
                                    entity: id,
                                },
                                filter,
                                value.span,
                            )?;

                            self.push_variable_using(scope, entry, value.span)?;
                            self.ide_note_entity_use(value.span, id, ty);

                            return Ok(());
                        }
                    }
                }
            }
        }

        let op = self.check_expr(f, scope, value, None)?;
        let entry = match op {
            Operand::Module(m) => UsingEntry::Module(m, None),
            Operand::Type(t) => {
                self.ty.check_using_target(t, value.span)?;
                UsingEntry::Type(t)
            }
            // `using fruit.tag;` on an enum value brings in the enum's names (match-jai).
            op if matches!(self.ty.types.kind(op.ty()), TypeKind::Enum(_)) => {
                UsingEntry::Type(op.ty())
            }
            op @ (Operand::Place {
                ..
            }
            | Operand::Value {
                ..
            }) => {
                // `using a.b;`: bind a hidden local pointing at the place. When `a.b` is a
                // pointer, the local points at that pointer, so every use reads `a.b` anew
                // (`using_member` loads through it); a computed pointer has no place and is kept.
                self.ty.check_using_target(op.ty(), value.span)?;
                let target = op.ty();
                let through_pointer = self.ty.types.pointee(target).is_some();
                let (ptr, ptr_value) = match op {
                    Operand::Value {
                        ..
                    } if through_pointer => {
                        let (_, v) = self.rvalue(f, op, value.span)?;

                        (target, v)
                    }
                    op => {
                        let (_, a) = self.address_of(f, op, value.span)?;

                        (self.ty.types.pointer(target), a)
                    }
                };
                let slot = self.spill(f, ptr, ptr_value, value.span)?;
                let depth = self.scope(scope).proc_depth;
                let e = self.add_entity(
                    scope,
                    Sym::intern("\u{0}using"),
                    value.span,
                    EntityKind::Local {
                        ty: ptr,
                        addr: slot,
                        depth,
                    },
                    false,
                );

                UsingEntry::Place {
                    ty: if through_pointer {
                        target
                    } else {
                        ptr
                    },
                    entity: e,
                }
            }
            Operand::Const {
                ty, ..
            } if self.ty.types.as_struct(ty).is_some() => {
                // `using Ice_Cream.{...};`: the literal lives in an anonymous local.
                let (ty, v) = self.rvalue(f, op, value.span)?;
                let size = self.size_of(ty, value.span)?;
                let align = self.align_of(ty, value.span)?;
                let addr = f.b.alloca(size.max(1), align);

                self.store_value(f, ty, addr, v, value.span)?;
                let ptr = self.ty.types.pointer(ty);
                let slot = self.spill(f, ptr, addr, value.span)?;
                let depth = self.scope(scope).proc_depth;
                let e = self.add_entity(
                    scope,
                    Sym::intern("\u{0}using"),
                    value.span,
                    EntityKind::Local {
                        ty: ptr,
                        addr: slot,
                        depth,
                    },
                    false,
                );

                UsingEntry::Place {
                    ty: ptr,
                    entity: e,
                }
            }
            other => {
                return err(
                    Code::CannotUseUsing,
                    value.span,
                    format!("cannot use `using` on {}", self.describe(&other)),
                );
            }
        };
        let entry = self.filter_using_entry(scope, entry, filter, value.span)?;

        self.push_variable_using(scope, entry, value.span)?;
        Ok(())
    }
}

impl TypeState {
    /// `using x;` on a variable needs a struct (or union) or enum, or a pointer to one.
    pub(in crate::sema) fn check_using_target(&self, ty: TypeId, span: Span) -> Result<()> {
        let target = self.types.pointee(ty).unwrap_or(ty);

        if self
            .types
            .as_struct(self.types.repr_struct(target))
            .is_some()
            || matches!(
                self.types.kind(self.types.repr_struct(target)),
                TypeKind::Enum(_)
            )
        {
            return Ok(());
        }

        err(
            Code::UsingNeedsStruct,
            span,
            format!(
                "`using` needs a struct, an enum or a pointer to one; this is `{}`",
                self.types.name(ty)
            ),
        )
    }
}

/// Whether an entity of this kind keeps a variable of the same scope from taking its name:
/// another variable, a constant (a procedure too) or a named import.
fn takes_name(kind: &EntityKind) -> bool {
    matches!(
        kind,
        EntityKind::Local { .. } | EntityKind::Decl { .. } | EntityKind::Import(_)
    )
}

/// A procedure constant is the only local declaration that may be exported.
fn reject_local_export(decl: &ast::Decl) -> Result<()> {
    if decl.kind == ast::DeclKind::Const && is_exported_procedure(decl) {
        return Ok(());
    }

    let what = if decl.kind == ast::DeclKind::Const {
        "a constant"
    } else {
        "a local variable"
    };

    reject_export(decl, what)
}
