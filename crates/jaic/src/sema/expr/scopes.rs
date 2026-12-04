//! `#scope_*` directives, which name scopes as `Scope` values, and `#scope_bind`.
use crate::ast::ScopeValue;
use crate::diagnostics::Code;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::scope::Found;
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ast, err};

impl Compiler {
    /// The `Scope` a `#scope_*` directive names, checked in `scope`.
    pub(in crate::sema) fn check_scope_value(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        which: &ScopeValue,
        span: Span,
    ) -> Result<Operand> {
        let named = match which {
            // A macro binds its `#scope_caller` parameters itself: anywhere else the directive
            // has no caller to name.
            ScopeValue::Caller => {
                return err(
                    Code::ScopeCaller,
                    span,
                    "#scope_caller is only valid as the default of a macro parameter",
                );
            }
            ScopeValue::Current => self.written_scope(scope),
            ScopeValue::Ident(name) => self.declaring_scope(scope, *name)?,
            ScopeValue::Parent(operand) => {
                let op = self.check_expr(f, scope, operand, None)?;

                match op {
                    Operand::Const {
                        value: Value::Code(code),
                        ..
                    } => self.pr.code_scopes[code.0 as usize],
                    Operand::Const {
                        value: Value::Scope(inner),
                        ..
                    } => match self.scope(inner).parent {
                        Some(parent) => self.written_scope(parent),
                        None => {
                            return err(
                                Code::ScopeExpected,
                                operand.span,
                                "the builtin scope has no parent",
                            );
                        }
                    },
                    other => {
                        let ty = self.ty.types.name(other.ty());

                        return err(
                            Code::ScopeExpected,
                            operand.span,
                            format!("#scope_parent takes a `Scope` or a `Code`, but this is {ty}"),
                        );
                    }
                }
            }
            ScopeValue::Make(parent) => {
                let parent = self.scope_operand(f, scope, parent)?;

                self.new_hidden_scope(parent)
            }
        };

        Ok(Operand::Const {
            ty: TypeId::SCOPE,
            value: Value::Scope(named),
            untyped: false,
            origin: Origin::Computed,
        })
    }

    /// The `Scope` `expr` evaluates to.
    pub(in crate::sema) fn scope_operand(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<ScopeId> {
        match self.check_expr(f, scope, expr, None)? {
            Operand::Const {
                value: Value::Scope(named),
                ..
            } => Ok(named),
            other => {
                let ty = self.ty.types.name(other.ty());

                err(
                    Code::ScopeExpected,
                    expr.span,
                    format!("this needs a `Scope`, but this is {ty}"),
                )
            }
        }
    }

    /// `#scope_bind(target)(names)`: each name, as it resolves here, also resolves in `target`.
    pub(in crate::sema) fn check_scope_bind(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        bind: &ast::ScopeBindStmt,
    ) -> Result<()> {
        let target = self.scope_operand(f, scope, &bind.scope)?;

        for name in &bind.names {
            let ids = match self.lookup_full(scope, name.name)? {
                Found::Entities(ids) if !ids.is_empty() => ids,
                Found::Entities(_) => {
                    return Err(Box::new(Diagnostic::new(
                        Code::UnknownIdentifier,
                        name.span,
                        format!(
                            "`{}` is not declared here, so there is nothing to bind",
                            name.name
                        ),
                    )));
                }
                Found::Using(..) => {
                    return err(
                        Code::UnknownIdentifier,
                        name.span,
                        format!(
                            "`{}` is a member reached through `using`: #scope_bind binds declarations",
                            name.name
                        ),
                    );
                }
            };

            for id in ids {
                self.bind_name(target, name.name, id);
            }

            self.namespace_changed(target);
        }

        Ok(())
    }

    /// The scope `name` is declared in, looking outward from `scope`.
    fn declaring_scope(&self, scope: ScopeId, name: ast::Ident) -> Result<ScopeId> {
        let mut walk = Some(scope);

        while let Some(s) = walk {
            if self
                .scope(s)
                .names
                .get(&name.name)
                .is_some_and(|ids| !ids.is_empty())
            {
                return Ok(self.written_scope(s));
            }

            walk = self.scope(s).parent;
        }

        err(
            Code::UnknownIdentifier,
            name.span,
            format!(
                "`{}` is not declared in this scope or any scope enclosing it",
                name.name
            ),
        )
    }

    /// `scope`, or the scope a constant was written in when `scope` is the hidden scope its
    /// value is evaluated in.
    pub(in crate::sema) fn written_scope(&self, scope: ScopeId) -> ScopeId {
        match self.scope(scope).parent {
            Some(parent) if self.ns.thunk_scopes.get(&parent) == Some(&scope) => parent,
            _ => scope,
        }
    }
}
