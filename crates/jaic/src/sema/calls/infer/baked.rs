//! Parts of polymorphic inference that bind `$name` constant parameters.
use super::{
    ArrayKind, CallArg, Code, Compiler, E, Inference, Operand, Origin, Result, Slot, TypeId,
    TypeKind, Value, ast, err, procs, type_restriction,
};

impl Compiler {
    /// Binds a `$name` constant parameter from its argument or default.
    pub(super) fn infer_baked_param<'a>(
        &mut self,
        st: &mut Inference<'a>,
        i: usize,
        param: &'a ast::Param,
        arg_ops: &[&CallArg],
    ) -> Result<()> {
        let def_scope = st.def_scope;
        let span = st.span;
        let type_scope = self.bindings_scope(def_scope, &st.bindings, span);
        let args = st.args;
        let slots = st.slots;

        if param.baked && param.variadic {
            let name = param.name.map(|n| n.name).unwrap();

            // `..names` passes on a constant view (another baked variadic) as it is.
            if let Slot::Spread(a) = &slots[i] {
                let (value, ty) = self.baked_spread(def_scope, param, &args[*a])?;

                st.bindings.push((name, value, ty));

                return Ok(());
            }

            let (value, ty) = self.baked_pack(def_scope, param, arg_ops)?;

            st.bindings.push((name, value, ty));

            return Ok(());
        }

        if param.baked {
            let name = param.name.map(|n| n.name).unwrap();
            let Some(arg) = arg_ops.first() else {
                if let Some(d) = &param.default {
                    return self.infer_baked_default(st, param, d);
                }

                return err(
                    Code::CallMismatch,
                    span,
                    format!("missing argument for baked parameter `{name}`"),
                );
            };

            // `$c: Code` and `$c := #code,null` take the argument expression itself, unevaluated.
            let takes_code = match (&param.ty, &param.default) {
                (Some(t), _) => {
                    !procs::has_poly(t) && self.eval_type(type_scope, t).ok() == Some(TypeId::CODE)
                }
                (None, Some(d)) => matches!(d.kind, E::Code(..)),
                (None, None) => false,
            };

            if takes_code && let Some(id) = self.quote_code_arg(arg) {
                st.bindings.push((name, Value::Code(id), TypeId::CODE));
                return Ok(());
            }

            // `$f: (T, T) -> $R` given a lambda: the lambda is instantiated for the types bound so far, binds
            // `$R` from its body and is the constant.
            if let (
                Some(pattern),
                Some(ast::Expr {
                    kind:
                        E::Lambda {
                            header: lambda_header,
                            body,
                        },
                    ..
                }),
            ) = (&param.ty, &arg.expr)
                && arg.op.is_none()
                && procs::has_poly(pattern)
                && let Some((inst, ty)) = self.lambda_for_pattern(
                    pattern,
                    (arg.scope, lambda_header, body),
                    def_scope,
                    &st.bindings,
                    arg.span,
                )?
            {
                self.match_pattern(pattern, ty, &mut st.bindings, def_scope)?;
                st.bindings.push((name, Value::Proc(inst), ty));

                return Ok(());
            }

            let op = if let Some(op) = arg.op.clone() {
                op
            } else {
                // `.{...}` / `.X` for a baked parameter: check against its declared
                // type, or the type of its default (`$info := Info.{}`).
                let declared = match (&param.ty, &param.default) {
                    (Some(t), _) if !procs::has_poly(t) => Some(self.eval_type(type_scope, t)?),
                    // `[$N] float` for `.[1.0, 2.0]`: its elements are floats, not the type
                    // an untyped element has by itself.
                    (Some(t), _) => arg
                        .expr
                        .as_ref()
                        .and_then(|e| self.counted_array_type(type_scope, t, e)),
                    (None, Some(d)) => Some(self.baked_default_operand(def_scope, d)?.ty()),
                    _ => None,
                };
                // An unfinished argument (the one completion asks about) binds nothing.
                let Some(expr) = arg.expr.clone() else {
                    return Ok(());
                };
                let op = self.eval_const(arg.scope, &expr, declared)?;

                match declared {
                    Some(t) => {
                        let value = self.const_value_of_type(arg.scope, &expr, t)?;

                        Operand::Const {
                            ty: t,
                            value,
                            untyped: false,
                            origin: Origin::Computed,
                        }
                    }
                    None => op,
                }
            };
            let op_ty = op.ty();
            let value_ty = match &op {
                Operand::Const {
                    ty,
                    value,
                    untyped: true,
                    ..
                } => self.ty.declared_untyped(*ty, value),
                Operand::Const {
                    ..
                }
                | Operand::Type(_) => op_ty,
                _ => TypeId::VOID,
            };
            // A number-typed constant parameter takes its argument as a normal parameter does:
            // converted to the declared type, or rejected.
            let scalar_declared = match (&param.ty, &param.default) {
                // A view-typed parameter (`$words: [] string`) takes an array argument as a view
                // too, so the bound constant is the `(count, data)` pair and not the array.
                (Some(t), _) if !procs::has_poly(t) => self
                    .eval_type(type_scope, t)
                    .ok()
                    .filter(|&dt| self.is_scalar_constant_type(dt) || self.is_view_type(dt)),
                // `$flag := true` is a `bool`: an untyped parameter has the type of its default.
                (None, Some(d)) => self
                    .baked_default_operand(def_scope, d)
                    .ok()
                    .map(|op| match op {
                        Operand::Const {
                            ty,
                            value,
                            untyped: true,
                            ..
                        } => self.ty.declared_untyped(ty, &value),
                        other => other.ty(),
                    })
                    .filter(|&dt| self.is_scalar_constant_type(dt)),
                _ => None,
            };

            // Any other declared type rejects an argument of a type it does not accept, so
            // overloads `($c: A)` and `($c: B)` of distinct types tell their arguments apart.
            if scalar_declared.is_none()
                && arg.op.is_some()
                && matches!(
                    &op,
                    Operand::Const {
                        value: Value::Bytes(_) | Value::Int(_) | Value::Float(..),
                        ..
                    }
                )
                && let Some(t) = &param.ty
                && !procs::has_poly(t)
                && let Ok(dt) = self.eval_type(type_scope, t)
                && dt != TypeId::TYPE
                && dt != TypeId::CODE
            {
                st.cost += self.arg_cost(arg, dt, false)?;
            }

            let op = match (scalar_declared, &op) {
                (
                    Some(dt),
                    Operand::Const {
                        ..
                    },
                ) => {
                    if arg.op.is_some() {
                        st.cost += self.arg_cost(arg, dt, false)?;
                    }

                    let value = self.const_value_of_operand(arg.scope, op.clone(), dt, arg.span)?;

                    Operand::Const {
                        ty: dt,
                        value,
                        untyped: false,
                        origin: Origin::Computed,
                    }
                }
                _ => op,
            };
            let value = match op {
                Operand::Type(t) => Value::Type(t),
                Operand::Const {
                    value, ..
                } => value,
                // A polymorphic procedure is made for the type the parameter asks for, where that
                // is known (`$f: (int, int) -> int`, or `(T, T) -> bool` once `T` is bound).
                Operand::Procs(p)
                    if p.iter().any(|&id| self.proc(id).is_poly)
                        && let Some(Ok(want)) =
                            param.ty.as_ref().map(|t| self.eval_type(type_scope, t)) =>
                {
                    self.const_value_of_operand(arg.scope, Operand::Procs(p), want, arg.span)?
                }
                Operand::Procs(p) if p.len() == 1 => Value::Proc(p[0]),
                Operand::Procs(p) if !self.proc(p[0]).is_poly => {
                    Value::Proc(self.overload_for_baked(&p, param, def_scope, arg.span)?)
                }
                other => {
                    // A member of a constant (`help.build`) is only known to be one when
                    // evaluated as a constant expression.
                    let folded = match &arg.expr {
                        Some(expr) => match self.eval_const(arg.scope, expr, None) {
                            Ok(Operand::Const {
                                value, ..
                            }) => Some(value),
                            _ => None,
                        },
                        None => None,
                    };
                    let _ = other;

                    match folded {
                        Some(value) => value,
                        None => {
                            return err(
                                Code::CallMismatch,
                                arg.span,
                                format!("argument for `${name}` must be a compile-time constant"),
                            );
                        }
                    }
                }
            };
            let value_ty = if value_ty == TypeId::VOID {
                match self.type_of_value(&value)? {
                    TypeId::VOID => op_ty,
                    ty => ty,
                }
            } else {
                value_ty
            };
            // The declared type may itself be polymorphic (`$T: Type`), or mention
            // another parameter's binding (`$compare: (T, T) -> bool`).
            let ty = match &param.ty {
                // `$T: Type/Node`: a type restricted as `$T/Node` restricts an argument's type.
                Some(t) if let Some(restriction) = type_restriction(t) => {
                    if let Value::Type(bound) = value {
                        let pattern = ast::Expr {
                            kind: E::PolyRestricted {
                                name,
                                restriction: Box::new(restriction.clone()),
                                interface: false,
                            },
                            span: t.span,
                            parens: None,
                        };

                        self.match_pattern_value(
                            &pattern,
                            bound,
                            &mut Vec::new(),
                            def_scope,
                            None,
                        )?;
                    }

                    TypeId::TYPE
                }
                Some(t) if !procs::has_poly(t) => match self.eval_type(type_scope, t) {
                    Ok(ty) => ty,
                    // The declared type names an earlier binding (`$help: Help(T)`).
                    Err(_) => value_ty,
                },
                // Aggregate constants carry no type of their own.
                _ => value_ty,
            };

            self.bind_baked_value_pattern(st, param, &value, value_ty)?;

            st.bindings.push((name, value, ty));

            return Ok(());
        }

        Ok(())
    }

    /// Binds a baked parameter that was given no argument from its default.
    fn infer_baked_default<'a>(
        &mut self,
        st: &mut Inference<'a>,
        param: &'a ast::Param,
        d: &'a ast::Expr,
    ) -> Result<()> {
        let def_scope = st.def_scope;
        let span = st.span;
        let name = param.name.map(|n| n.name).unwrap();

        // `$type: Query = .X`: the default takes the declared type. A type
        // naming a binding only `null` can make (`is(null)` with
        // `$cmp: (T, T) -> bool = null`) waits until `null` has bound it.
        match self.baked_default(def_scope, param, d, &st.bindings, span) {
            Ok((v, ty)) => {
                // `$$im: $U = 0.0`: the default's type binds `$U`, which a
                // `#modify` block reads.
                if let Some(pattern) = &param.ty
                    && procs::has_poly(pattern)
                {
                    let value_ty = self.ty.declared_untyped(ty, &v);

                    self.match_pattern(pattern, value_ty, &mut st.bindings, def_scope)?;
                }

                st.bindings.push((name, v, ty));
            }
            Err(_) if !st.null_patterns.is_empty() => {
                st.deferred_defaults.push((name, param, d));
            }
            Err(e) => return Err(e),
        }

        Ok(())
    }

    /// Binds the type variables of a polymorphic baked parameter's declared type from the
    /// constant it was given.
    fn bind_baked_value_pattern<'a>(
        &mut self,
        st: &mut Inference<'a>,
        param: &'a ast::Param,
        value: &Value,
        value_ty: TypeId,
    ) -> Result<()> {
        let def_scope = st.def_scope;

        if let Some(t) = &param.ty
            && procs::has_poly(t)
        {
            // Aggregate constants (`.[1, 2]`) carry no type of their own.
            let mut vt = value_ty;

            // A constant view (`xs :: #run make()`) gives a `[$N] T` pattern its count.
            if let Value::Bytes(image) = &value
                && let TypeKind::Array {
                    elem,
                    kind: ArrayKind::View,
                } = *self.ty.types.kind(vt)
                && matches!(
                    &t.kind,
                    E::ArrayType {
                        size: ast::ArraySize::Fixed(size),
                        ..
                    } if matches!(size.kind, E::PolyVar { .. })
                )
                && let Some(bytes) = image.bytes.get(0..8)
            {
                let count = self.options.layout().read_u64(bytes);

                vt = self.ty.types.array(elem, ArrayKind::Fixed(count));
            }

            let represented = if let Value::Type(t) = &value {
                Some(*t)
            } else {
                None
            };

            self.match_pattern_value(t, vt, &mut st.bindings, def_scope, represented)?;
        }

        Ok(())
    }
}
