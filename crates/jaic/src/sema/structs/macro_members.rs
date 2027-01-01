//! A macro used in a struct body. Its expansion is checked but never run: the backticked
//! variables become members, and whatever would only happen when the program runs is refused
//! rather than dropped.

use super::model::FieldItem;
use crate::ast::ExprKind as E;
use crate::diagnostics::Code;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Arc, Compiler, Result, ScopeId, Span, ast, err_help};

/// What the expansion of a macro used in a struct body declares.
#[derive(Default)]
pub(crate) struct ExpandedMembers {
    /// How many macros were expanded so far: a call statement has to add one.
    expansions: usize,
    /// The backticked variables, each with the scope its type and value are read in.
    fields: Vec<(ScopeId, Arc<ast::Decl>)>,
}

impl Compiler {
    /// A call that stands in a struct body: a macro, whose backticked variables are members of
    /// the struct.
    pub(super) fn collect_macro_fields(
        &mut self,
        scope: ScopeId,
        stmt: &ast::Stmt,
        span: Span,
        out: &mut Vec<FieldItem>,
    ) -> Result<()> {
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(crate::ir::FuncOrigin::default(), file);

        f.expression_scope = Some(scope);
        f.struct_members = Some(Box::default());
        self.check_stmt(&mut f, scope, stmt).map_err(|mut error| {
            if error.code == Code::StructUnexpectedExpressionBody && error.span != span {
                error.notes.push((span, "in this struct body".into()));
            }

            error
        })?;

        let members = f.struct_members.take().unwrap_or_default();

        if members.expansions == 0 {
            return err_help(
                Code::StructUnexpectedExpressionBody,
                span,
                "an expression cannot stand alone in a struct body",
                "declare a member as `name: Type;`, or write `using` before a member to bring in its fields",
            );
        }

        for (inner, decl) in members.fields {
            self.ty.collect_decl_fields(inner, &decl, out)?;
        }

        Ok(())
    }

    /// A macro was expanded while `f` collects a struct's members. The values it is given are
    /// dropped with the expansion, so they have to be constants.
    pub(in crate::sema) fn note_struct_macro<'a>(
        f: &mut FnCtx,
        values: impl Iterator<Item = (&'a Operand, Span)>,
        results: Option<Span>,
    ) -> Result<()> {
        let Some(members) = &mut f.struct_members else {
            return Ok(());
        };

        members.expansions += 1;

        if let Some(span) = results {
            return runs_only(
                span,
                "a macro used in a struct body can only declare: it cannot return values",
            );
        }

        for (value, span) in values {
            if matches!(value, Operand::Value { .. } | Operand::Place { .. }) {
                return runs_only(span, VALUE);
            }
        }

        Ok(())
    }

    /// `check_stmt` for a statement of a macro used in a struct body, or of a macro it expands.
    /// Only what takes part in compilation is let through; every other kind of statement,
    /// one added to the language later included, is an error.
    pub(in crate::sema) fn check_struct_macro_stmt(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        stmt: &ast::Stmt,
    ) -> Result<()> {
        use ast::StmtKind as S;

        match &stmt.kind {
            S::Decl(decl) => {
                if !declare_struct_member(f, scope, decl) {
                    self.require_constant_value(f, scope, decl)?;
                    self.check_stmt_kind(f, scope, stmt)?;
                }

                Ok(())
            }
            S::StaticIf(_)
            | S::StaticSwitch(_)
            | S::Insert(_)
            | S::Assert(_)
            | S::Run(_)
            | S::Empty => self.check_stmt_kind(f, scope, stmt),
            S::Expr(e) if matches!(e.kind, E::Run { .. }) => self.check_stmt_kind(f, scope, stmt),
            S::Expr(e) if matches!(e.kind, E::Call { .. }) => {
                let expansions = |f: &FnCtx| f.struct_members.as_ref().map_or(0, |m| m.expansions);
                let before = expansions(f);

                self.check_stmt_kind(f, scope, stmt)?;

                if expansions(f) == before {
                    return runs_only(stmt.span, STATEMENT);
                }

                Ok(())
            }
            _ => runs_only(stmt.span, STATEMENT),
        }
    }

    /// A local of such a macro is never set, so a value that does something would be lost.
    fn require_constant_value(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &ast::Decl,
    ) -> Result<()> {
        if decl.kind != ast::DeclKind::Var {
            return Ok(());
        }

        let Some(value) = decl.value.get().filter(|v| !matches!(v.kind, E::Uninit)) else {
            return Ok(());
        };
        let declared = self.declared_type(f, scope, decl)?;
        let checked = self.check_expr(f, scope, value, declared)?;

        if matches!(
            checked,
            Operand::Value { .. } | Operand::Place { .. } | Operand::Multi(_)
        ) {
            return runs_only(value.span, VALUE);
        }

        Ok(())
    }
}

const STATEMENT: &str = "a macro used in a struct body can only declare: this statement would only \
                         run with the program";

const VALUE: &str = "a value in a macro used in a struct body must be a constant";

fn runs_only<T>(span: Span, message: &str) -> Result<T> {
    err_help(
        Code::StructUnexpectedExpressionBody,
        span,
        message,
        "the macro is not run: it may hold declarations, constants, `#run`, `#assert`, `#if`, \
         `#insert` and macros of the same kind",
    )
}

/// A backticked variable of the macro used in the struct body is a member of the struct; one
/// a macro it expands declares goes no further than that macro. Whether `decl` is such a member.
fn declare_struct_member(f: &mut FnCtx, scope: ScopeId, decl: &Arc<ast::Decl>) -> bool {
    if !decl.backtick || decl.kind != ast::DeclKind::Var || f.macros.len() != 1 {
        return false;
    }

    let Some(members) = &mut f.struct_members else {
        return false;
    };
    let mut member = ast::Decl::clone(decl);

    member.backtick = false;
    members.fields.push((scope, Arc::new(member)));

    true
}
