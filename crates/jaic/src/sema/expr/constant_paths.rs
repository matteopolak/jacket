//! Paths that name storage without reading it, which a constant expression may hold although the
//! variable they start at is not constant.
use crate::ast::ExprKind as E;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::{Compiler, Result, ScopeId, TypeId, Value, ast};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// A struct's constant members (types, constants, procedures, modules) are named through a variable
    /// of that struct type without reading it: `Sys.Window` with `Sys: Lib;` is a type. `None`
    /// when this is not a constant-only context or the member is not constant.
    pub(super) fn constant_member_of_variable(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        member: &ast::Ident,
        node: ast::AstId,
    ) -> Option<Operand> {
        if f.constant_only.is_none() || !(names_variable_path(base) || names_context_path(base)) {
            return None;
        }

        let saved = f.constant_only.take();
        let named = self.check_expr(f, scope, base, None);

        f.constant_only = saved;

        let Ok(
            op @ Operand::Place {
                ..
            },
        ) = named
        else {
            return None;
        };

        self.note_member(f, scope, node, &op, member.name);
        self.member_access(f, scope, op, member.name, member.span)
            .ok()
            .filter(|found| {
                matches!(
                    found,
                    Operand::Type(_)
                        | Operand::Const { .. }
                        | Operand::Procs(_)
                        | Operand::Module(_)
                )
            })
    }

    /// A fixed array's count is part of its type, so `variable.count` is constant although the
    /// variable is not: naming it reads no value.
    pub(super) fn fixed_count_of_variable(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        member: &ast::Ident,
    ) -> Option<Operand> {
        if f.constant_only.is_none()
            || member.name.as_str() != "count"
            || !names_variable_path(base)
        {
            return None;
        }

        let saved = f.constant_only.take();
        let named = self.check_expr(f, scope, base, None);

        f.constant_only = saved;

        let op = named.ok()?;
        let TypeKind::Array {
            kind: ArrayKind::Fixed(n),
            ..
        } = self.ty.types.kind(self.ty.types.repr(op.ty()))
        else {
            return None;
        };

        Some(Operand::Const {
            ty: TypeId::S64,
            value: Value::Int(*n as i128),
            untyped: true,
            origin: Origin::Computed,
        })
    }

    /// Whether `place` is a variable, or a member or element of one, at an offset known when
    /// compiling. An element counts when the array is a fixed one, whose storage is the
    /// variable's own, and its index is a constant.
    pub(super) fn names_constant_place(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        place: &ast::Expr,
    ) -> Result<bool> {
        match &place.kind {
            E::Ident(..) => Ok(true),
            E::Member(base, ..) => self.names_constant_place(f, scope, base),
            E::Index(base, index) => {
                if !self.names_constant_place(f, scope, base)? {
                    return Ok(false);
                }

                let saved = f.constant_only.take();
                let named = self.check_expr(f, scope, base, None);

                f.constant_only = saved;

                let ty = named?.ty();

                if !matches!(
                    self.ty.types.kind(self.ty.types.repr(ty)),
                    TypeKind::Array {
                        kind: ArrayKind::Fixed(_),
                        ..
                    }
                ) {
                    return Ok(false);
                }

                self.eval_const(scope, index, Some(TypeId::S64))?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// The identifier a path of names (`a.b.c`), which only names storage, starts at.
pub(super) fn path_root(expr: &ast::Expr) -> Option<&ast::Expr> {
    match &expr.kind {
        E::Ident(..) => Some(expr),
        E::Member(base, ..) => path_root(base),
        _ => None,
    }
}

pub(super) fn names_variable_path(expr: &ast::Expr) -> bool {
    path_root(expr).is_some()
}

/// Whether `expr` is `context` or a member of it (`context.a.b`), which only names storage.
fn names_context_path(expr: &ast::Expr) -> bool {
    match &expr.kind {
        E::Context => true,
        E::Member(base, ..) => names_context_path(base),
        _ => false,
    }
}
