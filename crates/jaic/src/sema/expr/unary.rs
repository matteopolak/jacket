//! Unary operators, untyped constants, conditions and the traps checks emit.
use crate::ast::{ExprKind as E, UnOp};
use crate::diagnostics::Code;
use crate::int_arith::wrap;
use crate::ir::{Builder, CmpOp, Ty};
use crate::sema::binary::high_bit;
use crate::sema::convert::complement_in;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::nodes::{Conversion, NodeId, Scalar};
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ast, err, ir};
use crate::source::{Applicability, Suggestion};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// `x.*` of a value that is not a pointer: the value as it is would do.
    fn cannot_dereference(&self, ty: TypeId, inner: Span, span: Span) -> Diagnostic {
        let d = Diagnostic::new(
            Code::CannotDereferenceValue,
            span,
            format!(
                "cannot dereference a value of type {}",
                self.ty.types.name(ty)
            ),
        );
        let text = self.src.sources.snippet(inner).trim();

        if text.is_empty() {
            return d;
        }

        d.with_suggestion(
            Suggestion::replace(
                format!("`{text}` is not a pointer: remove the dereference"),
                span,
                text,
                Applicability::MaybeIncorrect,
            )
            .with_action("Remove the dereference"),
        )
    }

    pub(super) fn check_unary(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        op: UnOp,
        a: &ast::Expr,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        match op {
            UnOp::Star => self.check_address_of(f, scope, a, span),
            UnOp::Deref => self.check_deref(f, scope, a, span),
            UnOp::Plus => self.check_expr(f, scope, a, expected),
            UnOp::Neg | UnOp::Not | UnOp::BitNot => {
                self.check_arithmetic_unary(f, scope, op, a, expected, span)
            }
        }
    }

    /// `*x`: a pointer type for a type operand, the address of a place or procedure, or of a
    /// temporary.
    fn check_address_of(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        a: &ast::Expr,
        span: Span,
    ) -> Result<Operand> {
        // Address-taking selects the pointer getter even when an ordinary
        // getter is available. Reuse its place normalization, and evaluate
        // each operand only once if builtin indexing is the fallback.
        let inner = if let E::Index(base, index) = &a.kind
            && self.pointer_index_reachable_from(scope, base)?
        {
            let base_op = self.check_expr(f, scope, base, None)?;
            let index_op = self.check_expr(f, scope, index, Some(TypeId::S64))?;

            match self.try_pointer_index_operator(f, scope, &base_op, &index_op, span)? {
                Some(place) => place,
                None => self.index_operand(f, scope, base_op, index_op, index.span, a.span)?,
            }
        } else {
            if !self.pr.local_consts.is_empty()
                && let E::Ident(name) = &a.kind
                && let Some(&id) = self.lookup(scope, *name)?.first()
                && matches!(
                    self.pr.local_consts.get(&id),
                    Some((Value::Int(_) | Value::Float(_) | Value::Bool(_), _))
                )
            {
                self.reject_address_of_macro_constant(span, name.as_str());
            }

            // The address of a variable (`*global`, `*global.field`, `*global[2]`) is constant
            // even though the variable is not: naming it reads no value.
            let constant_only = f.constant_only;

            if constant_only.is_some() && self.names_constant_place(f, scope, a)? {
                f.constant_only = None;
            }

            let inner = self.check_expr(f, scope, a, None);

            f.constant_only = constant_only;
            inner?
        };

        // `*p` on an aggregate parameter gives the procedure its own copy of it; `*p.field`
        // points into the caller's value (see `Builder::param_copy`).
        if let E::Ident(..) = &a.kind
            && let Operand::Place {
                addr, ..
            } = inner.clone().without_callable()
        {
            f.b.note_address_taken(addr);
        }

        if matches!(a.kind, E::StructLit { .. } | E::ArrayLit { .. }) {
            return self.address_of_literal(f, scope, a, inner, span);
        }

        self.address_of_operand(f, inner, span)
    }

    /// `*T.{..}` or `*T.[..]`: the literal is built anew each time it is evaluated, so a write
    /// through one evaluation's pointer never shows in another. In a procedure body it gets its
    /// own hidden local, which lives as long as a local declared in its place; elsewhere (a global
    /// or a constant, evaluated once) its own static storage.
    ///
    /// ```jai
    /// bump :: () -> int { c := *Counter.{0}; c.n += 1; return c.n; } // 1 on every call
    /// ```
    fn address_of_literal(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        literal: &ast::Expr,
        inner: Operand,
        span: Span,
    ) -> Result<Operand> {
        if f.proc.is_none() || f.constant_only.is_some() {
            return match inner.without_callable() {
                Operand::Const {
                    value: Value::Bytes(agg),
                    ty,
                    ..
                } => Ok(Operand::Value {
                    ty: self.ty.types.pointer(ty),
                    val: self.literal_storage(f, ty, &agg, span)?,
                }),
                other => self.address_of_operand(f, other, span),
            };
        }

        let (ty, val) = self.rvalue(f, inner, span)?;
        let addr = self.spill(f, ty, val, span)?;

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Local {
                    place: addr,
                    ty,
                    scope,
                    name: crate::intern::Sym::intern(self.src.sources.snippet(literal.span)),
                    span: literal.span,
                },
            );
        }

        self.address_of_operand(
            f,
            Operand::Place {
                ty,
                addr,
            },
            span,
        )
    }

    /// The pointer `*` makes of an already checked operand.
    fn address_of_operand(&mut self, f: &mut FnCtx, inner: Operand, span: Span) -> Result<Operand> {
        match inner.without_callable() {
            Operand::Type(t) => Ok(Operand::Type(self.ty.types.pointer(t))),
            // Concrete default pointees share the explicit instance's identity.
            // Required arguments still leave a source type for generic patterns.
            Operand::PolyStruct(ps) => {
                let t = if self.ty.poly_struct_has_defaults(ps) {
                    self.instantiate_struct(ps, Vec::new(), span)?
                } else {
                    self.ty.poly_struct_type(ps)
                };
                Ok(Operand::Type(self.ty.types.pointer(t)))
            }
            Operand::Place {
                ty,
                addr,
            } => {
                if !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Address {
                            place: addr,
                            ty,
                            span,
                        },
                    );

                    if let Some((region, region_ty)) = record.elements.get(&addr).copied() {
                        record.push(
                            f.b.current,
                            crate::ide::lifetimes::LifetimeEvent::Borrow {
                                value: addr,
                                region,
                                region_ty,
                                span,
                            },
                        );
                    }
                }

                Ok(Operand::Value {
                    ty: self.ty.types.pointer(ty),
                    val: addr,
                })
            }
            Operand::Procs(p) if p.len() == 1 => {
                let op = Operand::Procs(p);
                let parameters = self.callable_operand_parameters(&op)?;
                let (ty, v) = self.rvalue(f, op, span)?;

                Ok(Operand::Value {
                    ty,
                    val: v,
                }
                .with_callable(parameters))
            }
            Operand::Const {
                value: Value::Int(_) | Value::Float(..) | Value::Bool(_),
                ..
            } => err(
                Code::CannotTakeAddress,
                span,
                "cannot take the address of a number or bool constant: it has no storage (assign it to a variable first)",
            ),
            // An aggregate constant lives in static data, so its address outlives the
            // procedure and is the same on every evaluation.
            Operand::Const {
                value: Value::Bytes(agg),
                ty,
                ..
            } => {
                let addr = self.constant_storage(f, ty, &agg, span)?;

                Ok(Operand::Value {
                    ty: self.ty.types.pointer(ty),
                    val: addr,
                })
            }
            other => {
                // Address of a temporary.
                let (ty, addr) = self.address_of(f, other, span)?;

                Ok(Operand::Value {
                    ty: self.ty.types.pointer(ty),
                    val: addr,
                })
            }
        }
    }

    /// `x.*`: the place a pointer points at.
    fn check_deref(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        a: &ast::Expr,
        span: Span,
    ) -> Result<Operand> {
        let inner = self.check_expr(f, scope, a, None)?;
        let (ty, v) = self.rvalue(f, inner, span)?;
        // `null.*` is a `void` place, the way `<< ptr` is on a `*void`: it is how a table of
        // `void` values (a set) is given the value it ignores.
        let pointee = if ty == TypeId::NULL {
            Some(TypeId::VOID)
        } else {
            self.ty.types.pointee(ty)
        };
        let Some(pointee) = pointee else {
            return Err(Box::new(self.cannot_dereference(ty, a.span, span)));
        };

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::ReadMemory {
                    value: v,
                    span: a.span,
                },
            );
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Indirect {
                    place: v,
                    ty: pointee,
                },
            );
        }

        // `<< ptr` on a `*void` is a `void` place (it prints as `void`).
        Ok(Operand::Place {
            ty: pointee,
            addr: v,
        })
    }

    /// `-x`, `!x` and `~x`: folded for a constant, an operator overload, or the IR operation.
    fn check_arithmetic_unary(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        op: UnOp,
        a: &ast::Expr,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        // The literal 2^127 only exists to be negated: `-170141183460469231731687303715884105728`
        // is the `s128` minimum, an untyped constant as `-9223372036854775808` is.
        if op == UnOp::Neg
            && a.parens.is_none()
            && let E::Int(v, spelling) = &a.kind
            && v.get() == 1 << 127
        {
            return Ok(Operand::Const {
                ty: TypeId::S64,
                value: Value::Int(i128::MIN),
                untyped: true,
                origin: Origin::Literal(*spelling),
            });
        }

        let inner = self.check_expr(
            f,
            scope,
            a,
            if op == UnOp::Not {
                None
            } else {
                expected
            },
        )?;

        if op == UnOp::Neg
            && !matches!(
                inner,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
            && (self
                .ty
                .types
                .int_info(inner.ty())
                .is_some_and(|(_, signed)| !signed)
                || self.ty.types.wide_int(inner.ty()) == Some(false))
        {
            return Err(Box::new(self.unsigned_negation(inner.ty(), span)));
        }

        if let Operand::Const {
            ty,
            value,
            untyped,
            origin,
        } = &inner
            && let Some(folded) =
                self.fold_unary_const(op, (*ty, value, *untyped, *origin), expected)
        {
            return Ok(folded);
        }

        if let Some(result) =
            self.try_unary_operator_overload(f, scope, op, &inner, (span, a.span))?
        {
            return Ok(result);
        }

        let operand = f.nodes.last();
        let inner = self.settle_untyped(inner, expected);
        let (ty, v) = self.rvalue(f, inner, span)?;

        self.apply_unary(f, op, operand, (ty, v), span)
    }

    /// `-x` of an unsigned `x` (`-n` with `n: u32`): the wrapped result is never what a negation
    /// means, so it is an error with the signed spelling as the help.
    fn unsigned_negation(&self, ty: TypeId, span: Span) -> Diagnostic {
        let name = self.ty.types.name(ty);
        let bits = match self.ty.types.wide_int(ty) {
            Some(_) => 128,
            None => self.ty.types.int_info(ty).map_or(64, |(bits, _)| bits),
        };

        Diagnostic::new(
            Code::CannotNegateUnsigned,
            span,
            "unary minus only applies to signed numbers",
        )
        .with_note(span, format!("the operand is `{name}`"))
        .with_help(format!(
            "cast the operand to a signed type first (`cast(s{bits})`), or use `~x + 1` for the wrapped negation"
        ))
    }

    /// The constant `op value` folds to, if it does.
    fn fold_unary_const(
        &mut self,
        op: UnOp,
        (ty, value, untyped, origin): (TypeId, &Value, bool, Origin),
        expected: Option<TypeId>,
    ) -> Option<Operand> {
        let folded = match (op, value) {
            // A sign before a literal negates the number written; a constant read by name is
            // the number its type says.
            (UnOp::Neg, Value::Int(v)) if matches!(origin, Origin::Literal(_)) => {
                Some(Value::Int(v.wrapping_neg()))
            }
            (UnOp::Neg, Value::Int(v)) => {
                let negated = high_bit::read_as(ty, *v).wrapping_neg();

                // A typed constant keeps its type, so it wraps there as a variable would.
                Some(Value::Int(match self.ty.types.int_info(ty) {
                    Some((bits, signed)) if !untyped => wrap(negated, bits, signed),
                    _ => negated,
                }))
            }
            (UnOp::Neg, Value::Float(v)) => Some(Value::Float(v.negated())),
            (UnOp::Not, Value::Bool(v)) => Some(Value::Bool(!v)),
            (UnOp::Not, Value::Int(v)) => Some(Value::Bool(*v == 0)),
            (UnOp::Not, Value::Null) => Some(Value::Bool(true)),
            (UnOp::BitNot, Value::Int(v)) => {
                // Non-integer constant types (an enum value) complement as 64-bit signed.
                let (bits, signed) = self.ty.types.int_info(ty).unwrap_or((64, true));
                // An untyped one takes the width its context asks for when that drops nothing
                // but repeated sign bits; otherwise it stays a 64-bit pattern.
                let bits = if untyped {
                    let pattern = wrap(!v, 64, false);

                    expected
                        .and_then(|e| self.ty.types.int_info(e))
                        .map(|i| i.0)
                        .filter(|&b| b >= 64 || complement_in(pattern, b, false).is_some())
                        .unwrap_or(64)
                } else {
                    bits
                };

                Some(Value::Int(wrap(!v, bits, signed && !untyped)))
            }
            _ => None,
        }?;

        // `~(C / 10)` of the number written, where the constant has one.
        let (folded, written) = match (op, folded, origin) {
            (UnOp::BitNot, Value::Int(v), Origin::Unsigned(w)) if untyped => {
                let complement = wrap(!self.ty.written.get(w), 64, false);
                let (value, second) =
                    high_bit::untyped_result(high_bit::read_as(ty, v), complement);

                (
                    Value::Int(value),
                    Some(second.map_or(Origin::Computed, |n| {
                        Origin::Unsigned(self.ty.written.add(n))
                    })),
                )
            }
            (_, folded, _) => (folded, None),
        };

        Some(Operand::Const {
            ty: if op == UnOp::Not {
                TypeId::BOOL
            } else {
                ty
            },
            value: folded,
            untyped: untyped && op != UnOp::Not,
            // A sign keeps the spelling of the number it applies to, a complement is a pattern
            // by its operator; any other operator leaves nothing to say.
            origin: match op {
                _ if written.is_some() => written.unwrap_or_default(),
                UnOp::Neg if !matches!(origin, Origin::Unsigned(_)) => origin,
                UnOp::BitNot => Origin::Complement,
                _ => Origin::Computed,
            },
        })
    }

    /// Apply `op` to the value `v` of type `ty`, that of `operand`.
    fn apply_unary(
        &mut self,
        f: &mut FnCtx,
        op: UnOp,
        operand: NodeId,
        (ty, v): (TypeId, ir::Val),
        span: Span,
    ) -> Result<Operand> {
        if op == UnOp::Not {
            let truth = self.test_operand(f, operand, ty, v, span)?;

            return Ok(Operand::Value {
                ty: TypeId::BOOL,
                val: self.lower_operation(f, Scalar::Not, (truth, truth)),
            });
        }

        // `-` and `~` are arithmetic: a `Type`, `bool`, pointer or other non-number has no meaning
        // under them, and a `Type` would otherwise become a garbage type id at run time.
        let (negate, what) = match op {
            UnOp::Neg => (true, "negate"),
            _ => (false, "bit-complement"),
        };
        let number =
            self.ty.types.is_integer(ty) || self.ty.types.is_float(ty) || self.ty.types.is_wide(ty);

        if number && let Some(wide) = self.ty.wide(ty) {
            return self.wide_unary(f, wide, (ty, !negate), v, span);
        }

        let operation = self
            .ir_ty(ty)
            .filter(|t| number && (negate || !t.is_float()))
            .map(|t| match (negate, t.is_float()) {
                (true, true) => (ir::UnOp::FNeg, t),
                (true, false) => (ir::UnOp::Neg, t),
                (false, _) => (ir::UnOp::Not, t),
            });
        let Some((operation, t)) = operation else {
            return Err(Box::new(Diagnostic::new(
                Code::UnsupportedOperation,
                span,
                format!("cannot {what} {}", self.ty.types.name(ty)),
            )));
        };

        Ok(Operand::Value {
            ty,
            val: self.lower_operation(f, Scalar::Unary(operation, t), (v, v)),
        })
    }

    /// Give an untyped constant a concrete type from context (or its default).
    pub fn settle_untyped(&self, op: Operand, expected: Option<TypeId>) -> Operand {
        match op {
            Operand::Const {
                ty,
                value,
                untyped: true,
                ..
            } => {
                let target = expected.filter(|&e| {
                    let r = self.ty.types.repr(e);

                    match &value {
                        Value::Int(_) => self.ty.types.is_integer(r) || self.ty.types.is_float(r),
                        Value::Float(v) => {
                            self.ty.types.is_float(r)
                                && !(v.precision() == crate::lexer::FloatLiteralPrecision::Float64
                                    && r == TypeId::F32)
                        }
                        Value::Null => {
                            self.ty.types.is_pointer(r)
                                || matches!(self.ty.types.kind(r), TypeKind::Proc(_))
                        }
                        _ => false,
                    }
                });

                // An integer literal meeting `s128` or `u128` takes it, when it fits.
                if let Value::Int(_) = value
                    && let Some(to) = expected
                    && let Some(signed) = self.ty.types.wide_int(to)
                    && let Some(bytes) = self.wide_int_const(signed, &value)
                {
                    return Operand::Const {
                        ty: to,
                        value: bytes,
                        untyped: false,
                        origin: Origin::Computed,
                    };
                }

                let ty = target.unwrap_or_else(|| self.ty.default_untyped(ty, &value));
                let value = match value {
                    Value::Int(i) if self.ty.types.is_float(ty) => Value::float(i as f64),
                    Value::Float(v) if self.ty.types.is_float(ty) => Value::Float(v.typed()),
                    v => v,
                };

                Operand::Const {
                    ty,
                    value,
                    untyped: false,
                    origin: Origin::Computed,
                }
            }
            other => other,
        }
    }

    /// Convert a scalar value to a 0/1 `I8` condition.
    pub fn truthy(&mut self, f: &mut FnCtx, ty: TypeId, v: ir::Val, span: Span) -> Result<ir::Val> {
        if !self.is_stand_in(ty)
            && let Some(nonzero) = self.wide_truthy(f, ty, v, span)?
        {
            return Ok(nonzero);
        }

        Ok(self.decide_truth(ty, span)?.emit(&mut f.b, v))
    }

    /// [`Compiler::truthy`] of `operand`, which the node being checked tests.
    pub(in crate::sema) fn test_operand(
        &mut self,
        f: &mut FnCtx,
        operand: NodeId,
        ty: TypeId,
        v: ir::Val,
        span: Span,
    ) -> Result<ir::Val> {
        if !self.is_stand_in(ty)
            && let Some(nonzero) = self.wide_truthy(f, ty, v, span)?
        {
            return Ok(nonzero);
        }

        let truth = self.decide_truth(ty, span)?;

        Ok(self.lower_conversion(f, operand, Conversion::Test(truth), v))
    }

    /// How a value of type `ty`, not a wide number, is tested.
    fn decide_truth(&mut self, ty: TypeId, span: Span) -> Result<Truth> {
        if self.is_stand_in(ty) {
            return Ok(Truth::Always(true));
        }

        let Some(t) = self.ir_ty(ty) else {
            // A `#type,distinct` string or array is tested as the one it is made from.
            let repr = self.ty.types.repr(ty);

            if repr == TypeId::STRING {
                return Ok(Truth::Count);
            }

            if let TypeKind::Array {
                kind, ..
            } = self.ty.types.kind(repr)
            {
                // A fixed array's count is part of its type.
                return Ok(match kind {
                    ArrayKind::Fixed(n) => Truth::Always(*n != 0),
                    _ => Truth::Count,
                });
            }

            return Err(Box::new(
                Diagnostic::new(Code::ValueType,
                    span,
                    format!(
                        "a value of type {} cannot be used as a condition",
                        self.ty.types.name(ty)
                    ),
                )
                .with_help(
                    "a condition is a bool, a number, a pointer, a string or an array: test or compare a member instead",
                ),
            ));
        };

        Ok(match t {
            _ if ty == TypeId::BOOL => Truth::Itself,
            t if t.is_float() => Truth::Float(t),
            t => Truth::Int(t),
        })
    }

    /// Check an expression used as a condition, producing an `I8`.
    pub fn check_condition(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<ir::Val> {
        let op = self.check_expr(f, scope, expr, Some(TypeId::BOOL))?;
        let operand = f.nodes.last();
        let op = self.settle_untyped(op, None);
        let (ty, v) = self.rvalue(f, op, expr.span)?;

        self.test_operand(f, operand, ty, v, expr.span)
    }

    /// Resolve the compiler-private native error reporter from the runtime's own
    /// file scopes. This transport hook is not a public library export.
    pub(crate) fn note_check_handler(&mut self, span: Span) -> Result<()> {
        if self.ns.check_handler_resolved {
            // Each body that reports a failed check uses the reporter, not only the first.
            if let Some(proc) = self.ns.check_handler {
                self.ide_note_proc_use(proc);
            }

            return Ok(());
        }

        self.resolve_check_handler(span)
    }

    /// The first run of [`Compiler::note_check_handler`].
    pub(crate) fn resolve_check_handler(&mut self, span: Span) -> Result<()> {
        self.ns.check_handler_resolved = true;
        let result = (|| {
            let Some(proc) =
                self.private_runtime_procedure(crate::sema::private_names::CHECK_FAILED, span)?
            else {
                return Ok(());
            };

            self.ns.check_handler = Some(proc);
            let signature = self.signature(proc, span)?;
            let expected = [
                TypeId::S64,
                TypeId::S64,
                TypeId::S64,
                TypeId::BOOL,
                TypeId::S64,
            ];

            if signature.has_context
                || signature.c_call
                || signature.c_varargs
                || !signature.returns.is_empty()
                || signature.params.len() != 6
                || signature.params.iter().any(|p| p.variadic || p.discard)
                || signature.params[..5]
                    .iter()
                    .zip(expected)
                    .any(|(p, ty)| p.ty != ty)
                || !matches!(self.ty.types.kind(signature.params[5].ty), TypeKind::Pointer(ty) if *ty == TypeId::U8)
            {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: private native check reporter must take (s64, s64, s64, bool, s64, *u8), return nothing, and have no context",
                );
            }

            let crate::sema::procs::ProcTarget::Func(func) = self.proc_func(proc, span)? else {
                return err(
                    Code::InternalError,
                    span,
                    "internal compiler error: private native check reporter must be defined in Jai",
                );
            };

            self.out.program.check_failed = Some(func);
            Ok(())
        })();

        if result.is_err() {
            self.ns.check_handler_resolved = false;
            self.ns.check_handler = None;
        }

        result
    }

    /// Stop the program at a failed check that has no details (`ir::Intrinsic::Trap` with an
    /// `ir::CheckReason` reason), ending the current block. Every trap with a reason goes through
    /// here or `emit_check_failed`, so native code always has the reporting procedure.
    pub(crate) fn emit_trap(
        &mut self,
        f: &mut FnCtx,
        reason: ir::CheckReason,
        span: Span,
    ) -> Result<()> {
        self.note_check_handler(span)?;
        let reason = f.b.iconst(Ty::I64, reason as u64);

        f.b.intrinsic(ir::Intrinsic::Trap, vec![reason], &[]);
        f.b.terminate(ir::Term::Unreachable);
        Ok(())
    }

    /// Report a failed check (`ir::Intrinsic::CheckFailed`): `reason` is an `ir::CheckReason`, `a`
    /// and `b` its `I64` details. A fatal failure stops the program; the caller ends the block
    /// (`emit_stopping_check`) unless the failure can go on, as a non-fatal one does.
    pub(crate) fn emit_check_failed(
        &mut self,
        f: &mut FnCtx,
        reason: ir::CheckReason,
        a: ir::Val,
        b: ir::Val,
        fatal: bool,
        span: Span,
    ) -> Result<()> {
        self.note_check_handler(span)?;
        report_failed_check(&mut f.b, reason, (a, b), fatal);
        Ok(())
    }

    /// `emit_check_failed` for a fatal failure, which ends the current block: no path (in the
    /// backends or the lifetime model) goes on past it.
    pub(crate) fn emit_stopping_check(
        &mut self,
        f: &mut FnCtx,
        reason: ir::CheckReason,
        a: ir::Val,
        b: ir::Val,
        span: Span,
    ) -> Result<()> {
        self.emit_check_failed(f, reason, a, b, true, span)?;
        f.b.terminate(ir::Term::Unreachable);
        Ok(())
    }
}

/// The report of a failed check ([`Compiler::emit_check_failed`]), once
/// [`Compiler::note_check_handler`] has found the reporter.
pub(in crate::sema) fn report_failed_check(
    b: &mut Builder,
    reason: ir::CheckReason,
    (x, y): (ir::Val, ir::Val),
    fatal: bool,
) {
    b.repeat_loc();
    let reason = b.iconst(Ty::I64, reason as u64);
    let fatal = b.iconst(Ty::I8, u64::from(fatal));

    b.intrinsic(ir::Intrinsic::CheckFailed, vec![reason, x, y, fatal], &[]);
}

/// How a value is tested as a condition.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) enum Truth {
    Always(bool),
    /// A `bool`, which is the condition already.
    Itself,
    /// A number or a pointer, against zero.
    Int(Ty),
    Float(Ty),
    /// A string or an array with a count, which is tested.
    Count,
}

impl Truth {
    pub(in crate::sema) fn emit(self, b: &mut Builder, v: ir::Val) -> ir::Val {
        match self {
            Self::Always(truth) => b.iconst(Ty::I8, u64::from(truth)),
            Self::Itself => v,
            Self::Int(t) => {
                let zero = b.iconst(t, 0);

                b.cmp(CmpOp::Ne, t, v, zero)
            }
            Self::Float(t) => {
                let zero = b.fconst(t, 0.0);

                b.cmp(CmpOp::FNe, t, v, zero)
            }
            Self::Count => {
                let count = b.load(Ty::I64, v);
                let zero = b.iconst(Ty::I64, 0);

                b.cmp(CmpOp::Ne, Ty::I64, count, zero)
            }
        }
    }
}

/// Default precision follows `lexer::float_literal_precision`: the fractional-digit count for
/// decimal spellings and the digit width for `0h` bit patterns.
pub(in crate::sema) fn float_literal_type(
    precision: crate::lexer::FloatLiteralPrecision,
) -> TypeId {
    match precision {
        crate::lexer::FloatLiteralPrecision::Float32 => TypeId::F32,
        crate::lexer::FloatLiteralPrecision::Either
        | crate::lexer::FloatLiteralPrecision::Float64 => TypeId::F64,
    }
}
