//! Structural interface validation at generic binding time.
use super::scope::Resolved;
use super::{Compiler, HashSet, ProcId, Result, Span, TypeId, Value, err, lower, value};
use crate::diagnostics::Code;

impl Compiler {
    pub(super) fn validate_interface(
        &mut self,
        actual: TypeId,
        required: TypeId,
        span: Span,
    ) -> Result<()> {
        let mut pending = vec![(actual, required)];
        let mut checked = HashSet::default();

        while let Some((actual, required)) = pending.pop() {
            if !checked.insert((actual, required)) {
                continue;
            }

            let Some(contract) = self.ty.types.as_struct(self.ty.types.repr_struct(required))
            else {
                return err(
                    Code::InterfaceRestriction,
                    span,
                    "an interface restriction must name a struct contract",
                );
            };

            if self
                .ty
                .types
                .as_struct(self.ty.types.repr_struct(actual))
                .is_none()
            {
                return err(
                    Code::InterfaceConstraint,
                    span,
                    format!(
                        "{} does not satisfy interface {}: expected a struct",
                        self.ty.types.name(actual),
                        self.ty.types.name(required)
                    ),
                );
            }

            self.layout_struct(contract, span)?;
            let fields = self.ty.types.struct_info(contract).fields.clone();

            for field in fields.iter() {
                if field.using {
                    pending.push((actual, self.ty.types.pointee(field.ty).unwrap_or(field.ty)));
                    continue;
                }

                let Some(name) = field.name else {
                    continue;
                };
                let found = self.find_member(actual, name, span)?;

                if found.is_none_or(|(_, ty)| ty != field.ty) {
                    return err(
                        Code::InterfaceConstraint,
                        span,
                        format!(
                            "{} does not satisfy interface {}: missing or incompatible field `{}`",
                            self.ty.types.name(actual),
                            self.ty.types.name(required),
                            name
                        ),
                    );
                }
            }

            let Some(source) = self.ty.struct_asts.get(&contract) else {
                continue;
            };

            for (id, name) in self.scope(source.scope).declared() {
                let wanted = self.resolve_entity(id)?;
                let Some(candidates) = self.struct_constant(actual, name)? else {
                    return err(
                        Code::InterfaceConstraint,
                        span,
                        format!(
                            "{} does not satisfy interface {}: missing member `{name}`",
                            self.ty.types.name(actual),
                            self.ty.types.name(required)
                        ),
                    );
                };
                let mut found = Vec::new();

                for id in candidates {
                    found.push(self.resolve_entity(id)?);
                }

                let required_procs = match &wanted {
                    Resolved::Proc(p) => vec![*p],
                    Resolved::ProcSet(p) => p.clone(),
                    _ => Vec::new(),
                };
                let compatible = if required_procs.is_empty() {
                    found.iter().any(|value| matches!((&wanted,value),
                        (Resolved::Const{ty:a,value:Value::Type(x)},Resolved::Const{ty:b,value:Value::Type(y)}) if a==b && x==y)
                        || matches!((&wanted,value),(Resolved::Const{ty:a,..},Resolved::Const{ty:b,..}) if a==b && *a!=TypeId::TYPE))
                } else {
                    let mut ok = true;

                    for required_proc in required_procs {
                        let target = self.proc_type(required_proc, span)?;
                        let mut matched = false;

                        for procedure in found.iter().flat_map(procs_of) {
                            matched |=
                                self.satisfies_proc(procedure, required_proc, target, span)?;
                        }

                        ok &= matched;
                    }

                    ok
                };

                if !compatible {
                    return err(
                        Code::InterfaceConstraint,
                        span,
                        format!(
                            "{} does not satisfy interface {}: incompatible member `{name}`",
                            self.ty.types.name(actual),
                            self.ty.types.name(required)
                        ),
                    );
                }
            }
        }

        Ok(())
    }

    /// The contract `actual` must meet for `$T/interface Poly`, where `Poly` is a polymorphic
    /// struct, or `None` when `actual` is an instance of `Poly` and so meets it already. Any
    /// other type gives `Poly`'s parameters as its own constants (`font_type :: *Font;`), and
    /// `Poly` instantiated with them is the contract.
    pub(super) fn poly_interface_contract(
        &mut self,
        ps: value::PolyStructId,
        actual: TypeId,
        span: Span,
    ) -> Result<Option<TypeId>> {
        if self.instance_or_as_base(ps, actual).is_some() {
            return Ok(None);
        }

        let names: Vec<_> = self.ty.poly_structs[ps.0 as usize]
            .lit
            .params
            .iter()
            .filter_map(|p| p.name.map(|n| n.name))
            .collect();
        let mut args = Vec::new();

        for name in names {
            let Some(ids) = self.struct_constant(actual, name)? else {
                continue;
            };
            let Some(&id) = ids.first() else {
                continue;
            };

            if let Resolved::Const {
                value,
                ty,
            } = self.resolve_entity(id)?
            {
                let operand = lower::Operand::Const {
                    ty,
                    value,
                    untyped: false,
                    origin: lower::Origin::Computed,
                };

                args.push((Some(name), operand));
            }
        }

        self.instantiate_struct(ps, args, span).map(Some)
    }

    /// Whether `procedure` (instantiated for `target` when polymorphic) has exactly the type `target`
    /// and the same macro-ness as `required`.
    fn satisfies_proc(
        &mut self,
        procedure: ProcId,
        required: ProcId,
        target: TypeId,
        span: Span,
    ) -> Result<bool> {
        if self.proc(procedure).is_macro != self.proc(required).is_macro {
            return Ok(false);
        }

        let candidate = if self.proc(procedure).is_poly {
            self.instantiate_for_proc_type(procedure, target, span)
        } else {
            Some(procedure)
        };
        let Some(candidate) = candidate else {
            return Ok(false);
        };
        let ty = self.proc_type(candidate, span)?;

        Ok(matches!(
            (self.ty.types.kind(ty), self.ty.types.kind(target)),
            (crate::types::TypeKind::Proc(a), crate::types::TypeKind::Proc(b)) if a == b
        ))
    }
}

/// The procedures a resolved member stands for.
fn procs_of(value: &Resolved) -> Vec<ProcId> {
    match value {
        Resolved::Proc(p) => vec![*p],
        Resolved::ProcSet(p) => p.clone(),
        _ => Vec::new(),
    }
}
