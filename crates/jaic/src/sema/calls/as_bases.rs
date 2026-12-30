//! Which struct types count as instances of a polymorphic struct or as having a given type as
//! an `#as` or `using` base, for `$T/Struct` restrictions and bare polymorphic struct parameters.

use super::{Compiler, E, Result, ScopeId, Span, TypeId, ast, value};
use crate::sema::scope::Resolved;

impl Compiler {
    /// Whether struct `ty` is `want` or reaches it through `#as` and `using` members.
    pub(super) fn has_as_base(&mut self, ty: TypeId, want: TypeId) -> bool {
        if ty == want {
            return true;
        }

        let Some(s) = self.ty.types.as_struct(ty) else {
            return false;
        };

        if self.layout_struct(s, Span::NONE).is_err() {
            return false;
        }

        let fields = self.ty.types.struct_info(s).fields.clone();

        fields
            .iter()
            .filter(|f| f.converts())
            .any(|f| self.has_as_base(f.ty, want))
            || self
                .using_constant_bases(s, true)
                .into_iter()
                .any(|base| self.has_as_base(base, want))
    }

    /// The types of the struct's `using name :: value;` constants (only the `#as` ones when
    /// `as_only`): members without storage that still lend the struct their own constants and,
    /// with `#as`, make it count as an instance of the type they hold.
    pub(crate) fn using_constant_bases(
        &mut self,
        s: crate::types::StructId,
        as_only: bool,
    ) -> Vec<TypeId> {
        // Only the body and its scope: the rest of the source (per-field initializers and
        // default assignments) is large and not needed here.
        let Some((lit, scope)) = self
            .ty
            .struct_asts
            .get(&s)
            .filter(|src| src.using_constants)
            .map(|src| (src.lit.clone(), src.scope))
        else {
            return Vec::new();
        };
        let mut bases = Vec::new();

        for stmt in &lit.body {
            let ast::StmtKind::Decl(decl) = &stmt.kind else {
                continue;
            };

            if decl.kind != ast::DeclKind::Const || !decl.using || (as_only && !decl.as_) {
                continue;
            }

            // The constant itself, not its value evaluated again: an enum or a struct written
            // there would be made a second time, and compile-time code would run again.
            for name in &decl.names {
                let ids = self
                    .scope_names(scope, name.name)
                    .map_or_else(Vec::new, |ids| ids.to_vec());

                for id in ids {
                    if let Ok(Resolved::Const {
                        value: held,
                        ty,
                    }) = self.resolve_entity(id)
                        && !matches!(held, value::Value::Type(_))
                    {
                        bases.push(ty);
                    }
                }
            }
        }

        bases
    }

    /// The polymorphic struct a type expression names, if it is a bare identifier for one.
    pub(crate) fn ident_poly_struct_expr(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Option<value::PolyStructId>> {
        match &expr.kind {
            E::Ident(name) => self.ident_poly_struct(scope, *name),
            _ => Ok(None),
        }
    }

    pub(in crate::sema) fn instance_or_as_base(
        &mut self,
        ps: value::PolyStructId,
        ty: TypeId,
    ) -> Option<TypeId> {
        self.instance_or_as_base_at(ps, ty).map(|(base, _)| base)
    }

    /// [`Self::instance_or_as_base`], and how many `#as` or `using` steps lead from `ty` to the
    /// instance it found (0 when `ty` is one).
    pub(in crate::sema) fn instance_or_as_base_at(
        &mut self,
        ps: value::PolyStructId,
        ty: TypeId,
    ) -> Option<(TypeId, u32)> {
        // A `#bake_arguments` struct's instances are its origin's with the baked values.
        let poly = &self.ty.poly_structs[ps.0 as usize];
        let (origin, baked) = match poly.origin {
            Some(origin) => (origin, poly.baked.clone()),
            None => (ps, Vec::new()),
        };

        if self.ty.poly_structs[origin.0 as usize]
            .instances
            .values()
            .any(|&t| t == ty)
            && (baked.is_empty() || {
                let bindings = self.poly_struct_bindings(self.ty.types.as_struct(ty)?);

                baked.iter().all(|(name, value, _)| {
                    bindings.iter().any(|(n, v, _)| n == name && v == value)
                })
            })
        {
            return Some((ty, 0));
        }

        let s = self.ty.types.as_struct(ty)?;

        self.layout_struct(s, Span::NONE).ok()?;
        let fields = self.ty.types.struct_info(s).fields.clone();

        if let Some(found) = fields
            .iter()
            .filter(|f| f.converts())
            .find_map(|f| self.instance_or_as_base_at(ps, f.ty))
        {
            return Some((found.0, found.1 + 1));
        }

        self.using_constant_bases(s, true)
            .into_iter()
            .find_map(|base| self.instance_or_as_base_at(ps, base))
            .map(|(found, steps)| (found, steps + 1))
    }
}
