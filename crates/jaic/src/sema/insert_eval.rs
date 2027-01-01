//! `#insert`: running the operand and turning its result into statements or an expression.
use std::sync::Arc;

use super::Value;
use super::lower::{FnCtx, Operand};
use super::scope::ScopeKind;
use super::{Compiler, Result, ScopeId, Span, TypeId, ast, err, err_help};
use crate::diagnostics::Code;

/// How many `#insert`s deep code is checked before it is taken to insert itself.
const MAX_CODE_INSERT_DEPTH: u32 = 256;

impl Compiler {
    /// `#insert` where an expression stands: checks the inserted expression in the scope whose
    /// names it sees.
    pub(super) fn check_insert_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        insert: &ast::InsertExpr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let crate::ast::InsertExpr {
            value,
            flags,
            scope: target,
            ..
        } = insert;
        let (inserted, at) = self.eval_insert_expr(scope, value)?;
        // `#insert,scope() code` resolves names at the insertion site,
        // `,scope(other_code)` where that code was written and `,scope(s)` in a `Scope`.
        let at = match target {
            Some(t) => match self.eval_const(scope, t, None)? {
                Operand::Const {
                    value: Value::Code(other),
                    ..
                } => {
                    // Names that code's scope lacks come from the code itself (a
                    // `compiler_get_code` result names the polymorphic constants of
                    // the procedure inserting it).
                    let target = self.pr.code_scopes[other.0 as usize];
                    let hidden = self.new_hidden_scope(target);
                    let proc_depth = self.scope(scope).proc_depth;
                    let hidden_scope = &mut self.ns.scopes[hidden.0 as usize];

                    hidden_scope.fallbacks = vec![at];
                    hidden_scope.proc_depth = proc_depth;
                    hidden
                }
                Operand::Const {
                    value: Value::Scope(named),
                    ..
                } => {
                    let hidden = self.new_hidden_scope(named);

                    self.ns.scopes[hidden.0 as usize].proc_depth = self.scope(scope).proc_depth;
                    hidden
                }
                _ => {
                    return err(
                        Code::InsertScope,
                        t.span,
                        "#insert,scope(...) needs a Code or a Scope value",
                    );
                }
            },
            None if flags.iter().any(|fl| fl.name.as_str() == "scope") => scope,
            None => {
                let proc_depth = self.scope(scope).proc_depth;

                // As for an inserted statement: a local where the code was written is
                // out of reach of code that runs at compile time, or in another
                // procedure.
                if self.scope(at).proc_depth == proc_depth {
                    at
                } else {
                    let hidden = self.new_hidden_scope(at);

                    self.ns.scopes[hidden.0 as usize].proc_depth = proc_depth;
                    hidden
                }
            }
        };

        let place = self.expansion_place(f, scope);

        self.within_code_insert(value.span, |c| {
            c.checking_at(f, place, |c, f| c.check_expr(f, at, &inserted, expected))
        })
    }

    /// Runs `check`, which checks what the `#insert` at `at` produced, one `#insert` deeper.
    pub(super) fn within_code_insert<T>(
        &mut self,
        at: Span,
        check: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let depth = self.code_insert_depth;

        self.enter_code_insert(at)?;

        let result = check(self);

        self.code_insert_depth = depth;
        result
    }

    /// Code may insert itself (`A :: #code { #insert A; }`), so what is checked inside one
    /// `#insert` is bounded. The caller restores the depth.
    pub(super) fn enter_code_insert(&mut self, at: Span) -> Result<()> {
        if self.code_insert_depth == MAX_CODE_INSERT_DEPTH {
            return Self::inserted_too_deep(at);
        }

        self.code_insert_depth += 1;
        Ok(())
    }

    /// Fails for a struct at `at`, written in `scope`, inside too many other structs. Source
    /// cannot nest that far, so `#insert` did: Code that declares a struct which inserts the
    /// Code again has a member type that is laid out after its `#insert` was left.
    pub(super) fn check_struct_nesting(&self, scope: ScopeId, at: Span) -> Result<()> {
        let enclosing = std::iter::successors(Some(scope), |&s| self.scope(s).parent)
            .filter(|&s| matches!(self.scope(s).kind, ScopeKind::Struct(_)))
            .nth(MAX_CODE_INSERT_DEPTH as usize);

        match enclosing {
            Some(_) => Self::inserted_too_deep(at),
            None => Ok(()),
        }
    }

    fn inserted_too_deep<T>(at: Span) -> Result<T> {
        err_help(
            Code::InsertStringsNested,
            at,
            format!("#insert is nested more than {MAX_CODE_INSERT_DEPTH} deep"),
            "Code that inserts itself never ends: stop the recursion with `#if`",
        )
    }

    /// Evaluate the operand of `#insert`. `#insert -> string { ... }` (or `-> Code`) is a
    /// procedure without parameters that runs at compile time; its result is inserted.
    pub fn eval_insert_operand(&mut self, scope: ScopeId, value: &ast::Expr) -> Result<Operand> {
        if let ast::ExprKind::Proc(lit) = &value.kind
            && lit.header.params.is_empty()
            && !lit.header.returns.is_empty()
        {
            let call = ast::Expr {
                kind: ast::ExprKind::Call {
                    callee: Box::new(value.clone()),
                    args: Vec::new().into(),
                    hint: ast::CallHint::None,
                    id: crate::ast::AstId::fresh(),
                },
                span: value.span,
                parens: None,
                id: crate::ast::AstId::fresh(),
            };
            let op = self.check_run_inner(scope, &ast::RunBody::Expr(call), None, value.span)?;

            if self.ed.is_live() {
                self.ide_note_insert(value, &op);
            }

            return Ok(op);
        }

        let op = self.eval_const(scope, value, None)?;

        if self.ed.is_live() {
            self.ide_note_insert(value, &op);
        }

        Ok(op)
    }

    /// Turns an evaluated `#insert` operand into statements: a `Code` value's statements, a string parsed as source, or nothing for `void`. Anything else fails with `InsertNeedsString`.
    pub fn insert_stmts_from(&mut self, op: Operand, span: Span) -> Result<Vec<ast::Stmt>> {
        match op {
            Operand::Const {
                value: Value::Code(code),
                ..
            } => Ok(match &*self.pr.codes[code.0 as usize] {
                ast::CodeBody::Block(b) => b.stmts.clone(),
                ast::CodeBody::Stmt(s) => vec![s.clone()],
                ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => vec![ast::Stmt {
                    kind: ast::StmtKind::Expr(e.clone()),
                    span: e.span,
                    notes: crate::ast::Notes::default(),
                }],
            }),
            Operand::Const {
                value: Value::String(s),
                ..
            } => {
                let text: Arc<str> = String::from_utf8_lossy(&s).into();
                Ok(self.parse_inserted(span, text)?.stmts)
            }
            Operand::Void => Ok(Vec::new()),
            other => err(
                Code::InsertNeedsString,
                span,
                format!(
                    "#insert needs a string or Code, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// Evaluates the operand of `#insert` and returns the statements it produces.
    pub fn eval_insert_stmts(
        &mut self,
        scope: ScopeId,
        value: &ast::Expr,
    ) -> Result<Vec<ast::Stmt>> {
        let op = self.eval_insert_operand(scope, value)?;
        self.insert_stmts_from(op, value.span)
    }

    /// The expression an expression-position `#insert` produces, and the scope it is checked
    /// in: a `Code` value's own scope (where its names were written), else `scope`.
    pub fn eval_insert_expr(
        &mut self,
        scope: ScopeId,
        value: &ast::Expr,
    ) -> Result<(ast::Expr, ScopeId)> {
        let op = self.eval_insert_operand(scope, value)?;

        if let Operand::Const {
            value: Value::Code(code),
            ..
        } = &op
        {
            let code_scope = self.code_scope_at(*code, scope);
            return Ok((self.insert_expr_of(op, value)?, code_scope));
        }

        Ok((self.insert_expr_of(op, value)?, scope))
    }

    fn insert_expr_of(&mut self, op: Operand, value: &ast::Expr) -> Result<ast::Expr> {
        match op {
            Operand::Const {
                value: Value::Code(code),
                ..
            } => match &*self.pr.codes[code.0 as usize] {
                ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => Ok(e.clone()),
                ast::CodeBody::Stmt(_) => err(
                    Code::InsertStatementExpression,
                    value.span,
                    "#insert of a statement in expression position",
                ),
                ast::CodeBody::Block(b) => match b.stmts.as_slice() {
                    [
                        ast::Stmt {
                            kind: ast::StmtKind::Expr(e),
                            ..
                        },
                    ] => Ok(e.clone()),
                    _ => err(
                        Code::InsertStatementBlock,
                        value.span,
                        "#insert of a statement block in expression position",
                    ),
                },
            },
            Operand::Const {
                value: Value::String(s),
                ..
            } => {
                // A trailing `;` (`#insert "x.y;"` as an expression) ends the statement only.
                let source = String::from_utf8_lossy(&s);
                let source = source.trim_end().trim_end_matches(';');
                let text = format!("__jaic_insert :: ({source});");
                let (open, close) = (text.len() - source.len() - 3, text.len() - 1);
                let ast = self.parse_inserted(value.span, text.into())?;

                match ast.stmts.first().map(|s| &s.kind) {
                    Some(ast::StmtKind::Decl(d)) if d.value.is_some() => {
                        let expr = d.value.get().cloned().unwrap();
                        let outer = expr.outer_span();

                        // The parentheses may not be the pair added here: `1) + (2` reads as a
                        // sum only because of them, so read the text without them too.
                        if (outer.start as usize, outer.end as usize) != (open, close) {
                            let bare = format!("__jaic_insert :: {source};");

                            self.parse_inserted(value.span, bare.into())?;
                        }

                        Ok(expr)
                    }
                    _ => err(
                        Code::InternalError,
                        value.span,
                        "internal compiler error: an inserted expression was not read as a declaration",
                    ),
                }
            }
            other => err(
                Code::InsertNeedsString,
                value.span,
                format!(
                    "#insert needs a string or Code, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }
}
