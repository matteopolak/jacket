//! Implicit conversions of operands and constants.
use super::classify::Facts;
use super::wrap::Site;
use super::{complement_in, int_constant_fits, int_to_float};
use crate::diagnostics::{BoolRole, Code, Data};
use crate::sema::TypeState;
use crate::sema::binary::high_bit;
use crate::sema::lower::{FnCtx, Operand, Origin};
use crate::sema::modules::INFERRED_PARAM;
use crate::sema::{Compiler, Diagnostic, ProcId, Result, Span, TypeId, Value, err};
use crate::source::{Applicability, Suggestion};
use crate::types::TypeKind;

impl Compiler {
    /// Implicitly convert `op` to `to`, or fail with a type mismatch.
    pub(in crate::sema) fn convert<'a>(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        at: impl Into<Site<'a>>,
    ) -> Result<Operand> {
        let at = at.into();
        let untyped = matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        );
        let result = self.convert_inner(f, op, to, at);

        // Boxing into `Any` wraps the value; the expression keeps the type it checked to.
        if let Some(expression) = at.converted
            && to != TypeId::ANY
            && let Ok(op) = &result
        {
            self.note_type(f, expression, op.ty());

            if untyped {
                self.ide_note_constant_typed(at.span, op.ty());
            }
        }

        result
    }

    fn convert_inner(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        to: TypeId,
        at: Site<'_>,
    ) -> Result<Operand> {
        let span = at.span;

        if let Operand::Callable {
            operand,
            parameters,
        } = op
        {
            let converted = self.convert(f, *operand, to, at)?;

            return Ok(if matches!(self.ty.types.kind(to), TypeKind::Proc(_)) {
                converted.with_callable(Some(parameters))
            } else {
                converted
            });
        }

        let from = op.ty();

        if from == to
            && !matches!(
                op,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
        {
            return Ok(op);
        }

        if self.is_stand_in(from) || self.is_stand_in(to) {
            return Ok(self.ide_sketch_value(f, to, span));
        }

        self.note_conversion(from, to, span.file);

        // `#from`: the same bits, typed `to`.
        if !matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        ) && self.same_bits(from, to)
        {
            return Ok(self.retype_same_bits(op, to));
        }

        // A one-character string constant is a `u8` (`case "'";` on a byte).
        if to == TypeId::U8
            && let Operand::Const {
                value: Value::String(s),
                ..
            } = &op
            && s.len() == 1
        {
            return Ok(Operand::int(s[0] as i128, TypeId::U8));
        }

        match op {
            Operand::PolyStruct(ps) if to == TypeId::TYPE || to == TypeId::ANY => {
                let t = self.ty.poly_struct_type(ps);
                return self.convert(f, Operand::Type(t), to, at);
            }
            Operand::Type(t) if to == TypeId::TYPE => return Ok(Operand::Type(t)),
            Operand::Type(t) if to == TypeId::ANY => {
                return self.box_any(f, Operand::Type(t), span);
            }
            Operand::Procs(ref procs) => {
                if let TypeKind::Proc(_) = self.ty.types.kind(to) {
                    let mut matching: Vec<ProcId> = Vec::new();

                    for &p in procs {
                        if self.proc(p).is_poly {
                            if let Some(inst) = self.instantiate_for_proc_type(p, to, span) {
                                matching.push(inst);
                            }

                            continue;
                        }

                        let pt = self.proc_type(p, span)?;

                        if pt == to || self.ty.proc_types_compatible(pt, to) {
                            matching.push(p);
                        }
                    }

                    let mut unique: Vec<ProcId> = Vec::new();

                    for p in matching {
                        if !unique.contains(&p) {
                            unique.push(p);
                        }
                    }

                    let matching = unique;
                    // A procedure declared inside a procedure hides module-level ones of its name.
                    let depth = |c: &Self, p: ProcId| c.scope(c.proc(p).scope).proc_depth;
                    let deepest = matching.iter().map(|&p| depth(self, p)).max().unwrap_or(0);
                    let nearest: Vec<ProcId> = matching
                        .iter()
                        .copied()
                        .filter(|&p| depth(self, p) == deepest)
                        .collect();
                    let matching = if deepest > 0 && nearest.len() == 1 {
                        nearest
                    } else {
                        matching
                    };
                    // A procedure the module declares itself is preferred to one it imports, as in
                    // a call.
                    let caller = f
                        .proc
                        .map(|p| self.scope(self.proc(p).scope).module)
                        .or_else(|| f.expression_scope.map(|s| self.scope(s).module));
                    let own: Vec<ProcId> = matching
                        .iter()
                        .copied()
                        .filter(|&p| Some(self.scope(self.proc(p).scope).module) == caller)
                        .collect();
                    let matching = if own.len() == 1 && matching.len() > 1 {
                        own
                    } else {
                        matching
                    };

                    return match matching.as_slice() {
                        [one] => Ok(Operand::Procs(vec![*one])),
                        [] => {
                            let mut d = Diagnostic::new(
                                Code::ConvertNoOverloadMatches,
                                span,
                                format!(
                                    "no overload matches the procedure type `{}`",
                                    self.ty.types.name(to)
                                ),
                            );

                            for &p in procs {
                                let shown = if self.proc(p).is_poly {
                                    "this one is polymorphic and cannot take that type".to_string()
                                } else {
                                    self.proc_type(p, span).map_or_else(
                                        |_| "its type could not be resolved".to_string(),
                                        |t| format!("this one is `{}`", self.ty.types.name(t)),
                                    )
                                };

                                d = d.with_note(self.proc(p).span, shown);
                            }

                            return Err(Box::new(d));
                        }
                        [first, rest @ ..] => {
                            let mut d = Diagnostic::new(
                                Code::AmbiguousProcedureValue,
                                span,
                                format!(
                                    "{} overloads fit procedure type {}",
                                    matching.len(),
                                    self.ty.types.name(to)
                                ),
                            )
                            .with_label("it is not clear which one is meant")
                            .with_note(self.proc(*first).span, "this one fits");

                            for &other in rest {
                                d = d.with_note(self.proc(other).span, "and so does this one");
                            }

                            Err(Box::new(d.with_help(
                                "name the overload you mean: give it its own name and use that, or cast the call you need into a procedure of its own",
                            )))
                        }
                    };
                }

                if to == TypeId::VOID_PTR {
                    let (_, v) = self.rvalue(f, op, span)?;

                    return Ok(Operand::Value {
                        ty: to,
                        val: v,
                    });
                }

                if to == TypeId::ANY {
                    return self.box_any(f, op, span);
                }
            }
            Operand::Const {
                value: Value::String(ref bytes),
                ..
            } if self.ty.types.pointee(to) == Some(TypeId::U8) => {
                // String literals are NUL-terminated: their data pointer is a C string.
                let global = self.out.string_global(bytes);
                let val = f.b.global_addr(global);

                return Ok(Operand::Value {
                    ty: to,
                    val,
                });
            }
            Operand::Const {
                ty,
                ref value,
                untyped,
                origin,
                ..
            } => {
                if let Some(c) = self.convert_const((ty, value, untyped, origin), to, span)? {
                    return Ok(c);
                }
            }
            _ => {}
        }

        let untyped = matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        );

        let Some(conv) = self.classify(from, Facts::value(untyped), to) else {
            let mut d = Diagnostic::new(
                Code::TypeMismatch,
                span,
                format!(
                    "type mismatch: expected `{}`, found `{}`",
                    self.mismatch_name(to, from),
                    self.mismatch_name(from, to)
                ),
            );

            if let Some(role) = BoolRole::of(from == TypeId::BOOL, to == TypeId::BOOL) {
                d = d.with_data(Data::Bool(role));
            }

            if to == TypeId::U8
                && let Operand::Const {
                    value: Value::String(s),
                    ..
                } = &op
            {
                d = d.with_help(format!(
                    "only a one-character string converts to a `u8`, and this one has {} bytes",
                    s.len()
                ));
            } else {
                d = self.with_conversion_hint(d, from, to, at);
            }

            let d = self.with_declaration_notes(d, (to, "expected"), (from, "found"));

            return Err(Box::new(d));
        };

        self.coerce(f, op, conv, to, span)
    }

    /// Constant-to-constant conversions (returns None when a runtime conversion is needed).
    pub(in crate::sema) fn convert_const(
        &mut self,
        (ty, value, untyped, origin): (TypeId, &Value, bool, Origin),
        to: TypeId,
        span: Span,
    ) -> Result<Option<Operand>> {
        let tr = self.ty.types.repr(to);
        // A constant with a second reading gives it to the types that take one.
        let written;
        let value = match origin {
            Origin::Unsigned(w) if self.ty.takes_unsigned(to) => {
                written = Value::Int(self.ty.written.get(w));
                &written
            }
            _ => value,
        };

        if let Some(fmt) = self.ty.types.wide_float(to) {
            if self.ty.types.wide_float(ty).is_none()
                && (untyped || self.classify(ty, Facts::value(false), to).is_some())
                && let Some(converted) = self.wide_const(fmt, value)
            {
                if untyped && tr == TypeId::F16 {
                    Self::check_float16_constant(value, origin, span)?;
                }

                return Ok(Some(Operand::Const {
                    ty: to,
                    value: converted,
                    untyped: false,
                    origin: Origin::Computed,
                }));
            }

            return Ok(None);
        }

        if let Some(signed) = self.ty.types.wide_int(to) {
            if !self.ty.types.is_wide(ty)
                && (untyped || self.classify(ty, Facts::value(false), to).is_some())
                && let Value::Int(i) = value
            {
                let Some(value) = self.wide_int_const(signed, value) else {
                    return err(
                        Code::ConstantOutOfRange,
                        span,
                        format!("constant {i} does not fit in {}", self.ty.types.name(to)),
                    );
                };

                return Ok(Some(Operand::Const {
                    ty: to,
                    value,
                    untyped: false,
                    origin: Origin::Computed,
                }));
            }

            return Ok(None);
        }

        let result = match value {
            Value::Int(i)
                if self.ty.types.is_integer(tr)
                    && (untyped || self.classify(ty, Facts::value(false), to).is_some()) =>
            {
                let (bits, signed) = self.ty.types.int_info(tr).unwrap();

                let complement = untyped
                    .then(|| origin.is_complement())
                    .filter(|&c| c)
                    .and_then(|_| complement_in(*i, bits, signed));

                if untyped
                    && complement.is_none()
                    && !int_constant_fits(*i, bits, signed, origin.bit_pattern())
                {
                    let written = match origin {
                        Origin::NamedDecimal(name) => format!("`{name}` ({i})"),
                        _ => i.to_string(),
                    };

                    return err(
                        Code::ConstantOutOfRange,
                        span,
                        format!(
                            "constant {written} does not fit in {}",
                            self.ty.types.name(to)
                        ),
                    );
                }

                let value = complement.unwrap_or(*i);

                // A bit pattern that fills a signed type (`0x8000_0000` for `s32`) is the
                // negative number its sign bit makes.
                Value::Int(if signed {
                    crate::int_arith::wrap(value, bits, signed)
                } else {
                    value
                })
            }
            Value::Int(i) if self.ty.types.is_float(tr) && untyped => {
                Value::float(int_to_float(high_bit::read_as(ty, *i), tr))
            }
            Value::Float(x)
                if self.ty.types.is_float(tr)
                    && (untyped || self.classify(ty, Facts::value(false), to).is_some()) =>
            {
                if tr == TypeId::F32 {
                    if untyped && value.requires_float64() {
                        return err(
                            Code::BinaryFloatingLiteral,
                            span,
                            "this floating literal requires float64 precision (use an explicit cast to round it)",
                        );
                    }

                    // A literal outside float32's normal range would become infinity or lose
                    // its precision: it needs an explicit cast.
                    let (x, precision) = (x.value(), x.precision());
                    let magnitude = x.abs();

                    // An 8 digit `0h` bit pattern, the only float constant that does not default
                    // to `float64`, is float32's own value (a denormal included) and not rounded.
                    let exact_bits = precision == crate::lexer::FloatLiteralPrecision::Float32
                        && f64::from(x as f32).to_bits() == x.to_bits();

                    if untyped
                        && !exact_bits
                        && magnitude.is_finite()
                        && magnitude != 0.0
                        && (magnitude > f32::MAX as f64 || magnitude < f32::MIN_POSITIVE as f64)
                    {
                        return err(
                            Code::ConstantOutOfRange,
                            span,
                            format!(
                                "constant {x:e} does not fit in {} (convert with `cast({})` to round it)",
                                self.ty.types.name(to),
                                self.ty.types.name(to)
                            ),
                        );
                    }

                    if untyped {
                        self.warn_float32_rounding(x, origin, span);
                    }

                    Value::float(x as f32 as f64)
                } else {
                    Value::Float(x.typed())
                }
            }
            Value::Null
                if matches!(
                    self.ty.types.kind(tr),
                    TypeKind::Pointer(_) | TypeKind::Proc(_) | TypeKind::Type
                ) =>
            {
                Value::Null
            }
            Value::Bool(b) if tr == TypeId::BOOL => Value::Bool(*b),
            Value::String(s) if tr == TypeId::STRING => Value::String(s.clone()),
            Value::Type(t) if to == TypeId::TYPE => Value::Type(*t),
            Value::Proc(p) if self.classify(ty, Facts::value(false), to).is_some() => {
                Value::Proc(*p)
            }
            _ => return Ok(None),
        };

        Ok(Some(Operand::Const {
            ty: to,
            value: result,
            untyped: false,
            origin: Origin::Computed,
        }))
    }
}

impl TypeState {
    /// Structurally identical procedure types (ignoring parameter names).
    pub(in crate::sema) fn proc_types_compatible(&self, a: TypeId, b: TypeId) -> bool {
        match (self.types.kind(a), self.types.kind(b)) {
            (TypeKind::Proc(x), TypeKind::Proc(y)) => {
                x.params == y.params && x.returns == y.returns && x.c_call == y.c_call
            }
            _ => false,
        }
    }
}

/// Whether a `float32` holds `value` as it is written: it is the same number, or the shortest
/// text that reads back as the `float32` is the number (`0.1`).
pub(in crate::sema) fn float32_holds(value: f64) -> bool {
    let rounded = value as f32;

    f64::from(rounded).to_bits() == value.to_bits()
        || rounded.to_string().parse::<f64>() == Ok(value)
}

impl Compiler {
    /// A decimal literal that becomes a `float32` with a different value (`16777217.0` is
    /// 16777216 there): the digits written are not the number the program gets. A literal that
    /// float32 holds exactly (`200000.125`) is fine even when float32 prints it shorter.
    pub(in crate::sema) fn warn_float32_rounding(
        &mut self,
        value: f64,
        origin: Origin,
        span: Span,
    ) {
        let rounded = value as f32;

        if !origin.decimal_fraction() || !rounded.is_finite() || float32_holds(value) {
            return;
        }

        let spelled = format!("{rounded:?}");

        self.warn(
            Diagnostic::new(
                Code::ConvertLiteralFloat32,
                span,
                format!("this literal is {} as a float32", rounded as f64),
            )
            .with_label("float32 cannot hold these digits")
            .with_suggestion(Suggestion::replace(
                format!("write `{spelled}`, the float32 the program gets"),
                span,
                spelled,
                Applicability::MachineApplicable,
            ))
            .with_help("or make it a float64"),
        );
    }
}

impl Compiler {
    /// `ty` spelled for a mismatch with `other`. Two instances of one parameterized module
    /// declare distinct types with the same name; when `ty` and `other` differ only there, the
    /// struct is followed by `in` and its module instance, e.g. `*Generator in Bindings_Generator(TARGET_OS = .LINUX)`.
    fn mismatch_name(&self, ty: TypeId, other: TypeId) -> String {
        let name = self.ty.types.name(ty);

        if name != self.ty.types.name(other) {
            return name;
        }

        let (mut a, mut b) = (ty, other);

        while let (Some(x), Some(y)) = (self.ty.types.pointee(a), self.ty.types.pointee(b)) {
            (a, b) = (x, y);
        }

        match self.struct_instance(a) {
            Some(instance) => format!("{name} in {instance}"),
            None => name,
        }
    }

    /// The module instance that declares struct type `ty`, spelled with its parameters.
    fn struct_instance(&self, ty: TypeId) -> Option<String> {
        let TypeKind::Struct(id) = self.ty.types.kind(ty) else {
            return None;
        };
        let source = self.ty.struct_asts.get(id)?;
        let module = &self.ns.modules[self.scope(source.scope).module.0 as usize];
        let mut text = module.name.clone();

        if !module.params.is_empty() {
            let args: Vec<String> = module
                .params
                .iter()
                .map(|(name, value, _)| {
                    // An enum member written bare (`.LINUX`) is stored behind a marker.
                    let bare = match value {
                        Value::String(s) => std::str::from_utf8(s)
                            .ok()
                            .and_then(|t| t.strip_prefix(INFERRED_PARAM)),
                        _ => None,
                    };

                    match bare {
                        Some(member) => format!("{name} = .{member}"),
                        None => format!("{name} = {}", value.render(&self.ty.types, true)),
                    }
                })
                .collect();

            text.push_str(&format!("({})", args.join(", ")));
        }

        Some(text)
    }
}
