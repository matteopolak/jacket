//! Naming a runtime local of an enclosing procedure from code nested in it (`#run`, `#insert`,
//! a nested procedure), which has its own frame: only what the local's type holds can be read.
use crate::ast::ExprKind as E;
use crate::ast::{self, AstId};
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::scope::{EntityId, EntityKind};
use crate::sema::{Compiler, Result, ScopeId, Span, Sym, TypeId};

impl Compiler {
    /// Whether the variable path `expr` (`a.b.c`) starts at a runtime local of an enclosing procedure.
    pub(in crate::sema) fn path_starts_at_outer_local(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<bool> {
        let Some(root) = super::constant_paths::path_root(expr) else {
            return Ok(false);
        };
        let E::Ident(name, _) = &root.kind else {
            return Ok(false);
        };

        Ok(match self.lookup(scope, *name)?.as_slice() {
            [id] => matches!(
                self.entity(*id).kind,
                EntityKind::Local { depth, .. } if depth != self.scope(scope).proc_depth
            ),
            _ => false,
        })
    }

    /// The type of `expr` if it names a runtime local of an enclosing procedure.
    pub(in crate::sema) fn outer_local_type(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Option<TypeId>> {
        let E::Ident(name, _) = &expr.kind else {
            return Ok(None);
        };
        let found = match self.lookup(scope, *name)?.as_slice() {
            [id] => match self.entity(*id).kind {
                EntityKind::Local {
                    ty,
                    depth,
                    ..
                } if depth != self.scope(scope).proc_depth => Some((*id, ty)),
                _ => None,
            },
            _ => None,
        };

        if let Some((id, ty)) = found {
            // The name is a use of the local, as it is when `type_of` checks it as an expression.
            self.ide_note_entity_use(expr.span, id, ty);
        }

        Ok(found.map(|(_, ty)| ty))
    }

    /// `local.CONSTANT` where `local` belongs to an enclosing procedure: compile-time code
    /// (an `#insert` procedure) may read a constant member of the local's struct type,
    /// since that needs the type but not the value.
    pub(super) fn enclosing_local_constant(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        member: &ast::Ident,
        node: AstId,
    ) -> Result<Option<Operand>> {
        let E::Ident(name, _) = &base.kind else {
            return Ok(None);
        };
        let Ok(ids) = self.lookup(scope, *name) else {
            return Ok(None);
        };
        let [id] = ids[..] else {
            return Ok(None);
        };

        let found = self.outer_local_constant(f, scope, id, member.name, member.span)?;

        if found.is_some()
            && let EntityKind::Local {
                ty, ..
            } = self.entity(id).kind
        {
            self.note_member(f, scope, node, &Operand::Type(ty), member.name);
        }

        Ok(found)
    }

    /// A constant member (`N` of `Box(N: int)`, a `::` declaration) of the struct type of
    /// local `id`, when `id` belongs to an enclosing procedure. Code nested in a procedure
    /// (`#run`, `#insert`) has its own frame, so it can read only what the type holds.
    pub(in crate::sema) fn outer_local_constant(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        id: EntityId,
        member: Sym,
        span: Span,
    ) -> Result<Option<Operand>> {
        let EntityKind::Local {
            ty,
            depth,
            ..
        } = self.entity(id).kind.clone()
        else {
            return Ok(None);
        };

        if depth == self.scope(scope).proc_depth {
            return Ok(None);
        }

        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        if self.ty.types.as_struct(ty).is_none() || self.names_field(ty, member)? {
            return Ok(None);
        }

        Ok(self
            .member_access(f, scope, Operand::Type(ty), member, span)
            .ok()
            .filter(|op| {
                matches!(
                    op,
                    Operand::Const { .. } | Operand::Type(_) | Operand::Procs(_)
                )
            }))
    }
}
