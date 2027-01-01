//! Parts of polymorphic inference that read literals and typed arguments.
use super::{
    ArrayKind, Code, Compiler, E, Inference, Operand, Result, ScopeId, Slot, Sym, TypeId, Value,
    ast, err, procs,
};
use crate::sema::lower::Origin;

impl Compiler {
    /// The type `[3] T` of a `.[a, b, c]` given for a parameter `[$N] T` whose element type
    /// `T` names no type variable.
    pub(super) fn counted_array_type(
        &mut self,
        scope: ScopeId,
        pattern: &ast::Expr,
        literal: &ast::Expr,
    ) -> Option<TypeId> {
        let (
            E::ArrayType {
                size: ast::ArraySize::Fixed(size),
                elem,
            },
            E::ArrayLit {
                ty: None,
                elems,
            },
        ) = (&pattern.kind, &literal.kind)
        else {
            return None;
        };

        if !matches!(size.kind, E::PolyVar { .. }) || procs::has_poly(elem) {
            return None;
        }

        let elem = self.eval_type(scope, elem).ok()?;

        Some(
            self.ty
                .types
                .array(elem, ArrayKind::Fixed(elems.len() as u64)),
        )
    }

    /// `[$N] T` against an untyped `.[a, b, c]`: binds `$N` to the element count, or fails
    /// when `$N` is already bound to another count. Returns whether the literal was such an
    /// argument for such a pattern.
    pub(super) fn bind_literal_count(
        pattern: &ast::Expr,
        literal: &ast::Expr,
        bindings: &mut Vec<(Sym, Value, TypeId)>,
    ) -> Result<bool> {
        let (
            E::ArrayType {
                size: ast::ArraySize::Fixed(size),
                ..
            },
            E::ArrayLit {
                ty: None,
                elems,
            },
        ) = (&pattern.kind, &literal.kind)
        else {
            return Ok(false);
        };
        let E::PolyVar {
            name, ..
        } = &size.kind
        else {
            return Ok(false);
        };
        let given = elems.len() as i128;

        match bindings.iter().find(|(bound, ..)| bound == name) {
            Some((_, Value::Int(wanted), _)) if *wanted != given => err(
                Code::CallMismatch,
                literal.span,
                format!("unequal array lengths (wanted {wanted}, given {given})"),
            ),
            Some(_) => Ok(true),
            None => {
                bindings.push((*name, Value::Int(given), TypeId::S64));
                Ok(true)
            }
        }
    }

    /// In `max(0.0, x)` with `a: $T, b: T`, `x` gives `$T` its type and `0.0` becomes that type:
    /// a typed argument for a parameter written with a type variable another parameter
    /// declares binds the variable before an untyped number can.
    pub(super) fn prebind_from_typed_arguments(&self, st: &mut Inference<'_>) {
        for (i, param) in st.header.params.iter().enumerate() {
            let Some(E::Ident(name, _)) = param.ty.as_ref().map(|t| &t.kind) else {
                continue;
            };

            if param.baked
                || !st.poly_vars.contains(name)
                || st.bindings.iter().any(|(bound, ..)| bound == name)
            {
                continue;
            }

            // Only when the parameter declaring the variable was given an untyped number.
            let number = st
                .header
                .params
                .iter()
                .enumerate()
                .find_map(|(j, declaring)| {
                    if !matches!(
                        declaring.ty.as_ref().map(|t| &t.kind),
                        Some(E::PolyVar { name: n, .. }) if n == name
                    ) {
                        return None;
                    }

                    let Slot::Arg(a) = &st.slots[j] else {
                        return None;
                    };

                    st.args[*a].op.as_ref().filter(|op| {
                        matches!(
                            op,
                            Operand::Const {
                                value: Value::Int(_) | Value::Float(..),
                                untyped: true,
                                ..
                            }
                        )
                    })
                });
            let Some(number) = number else {
                continue;
            };

            if param.variadic {
                // Only constants are joined here: what a variadic parameter holds otherwise
                // is matched with the other arguments.
                let Slot::Variadic(args) = &st.slots[i] else {
                    continue;
                };
                let mut joined = number.clone();

                for &a in args {
                    if let Some(op) = &st.args[a].op
                        && let Some(ty) = self.ty.join_untyped(&joined, op)
                        && let Operand::Const {
                            value, ..
                        } = &joined
                    {
                        joined = Operand::Const {
                            ty,
                            value: value.clone(),
                            untyped: true,
                            origin: Origin::Run,
                        };
                    }
                }

                if joined.has_own_type() {
                    let mut ty = joined.ty();

                    // The joined type holds every constant, whichever came first.
                    for &a in args {
                        if let Some(Value::Int(value)) =
                            st.args[a].op.as_ref().and_then(Operand::const_value)
                        {
                            ty = self.ty.wide_enough(ty, value);
                        }
                    }

                    st.bindings.push((*name, Value::Type(ty), TypeId::TYPE));
                    st.prebound.push(*name);
                }

                continue;
            }

            let Slot::Arg(a) = &st.slots[i] else {
                continue;
            };
            let Some(op) = &st.args[*a].op else {
                continue;
            };
            // Two constants of which one `#run` computed take the type they join to, so that the
            // order of the arguments does not matter.
            let ty = match self.ty.join_untyped(number, op) {
                Some(joined) => joined,
                None if matches!(
                    op,
                    Operand::Const {
                        untyped: true,
                        ..
                    } | Operand::Procs(_)
                        | Operand::Type(_)
                ) =>
                {
                    continue;
                }
                None => op.ty(),
            };

            st.bindings.push((*name, Value::Type(ty), TypeId::TYPE));
            st.prebound.push(*name);
        }
    }
}
