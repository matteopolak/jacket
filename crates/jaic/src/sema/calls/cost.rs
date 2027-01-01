//! The conversion cost of an argument against a parameter.
use super::poly_hints::CANNOT_INFER;
use super::{CallArg, OwnType, arithmetic_literal, inferred_flags, is_deferred};
use crate::ast::ExprKind as E;
use crate::diagnostics::{ArgumentFault, Code, Data};
use crate::sema::convert::{self, Facts};
use crate::sema::lower::Operand;
use crate::sema::structs::LitMisfit;
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, Sym, TypeId, Value, ast, err};
use crate::types::TypeKind;

impl Compiler {
    /// The operand an `ifx` argument offers to polymorphic inference: its first branch with a
    /// type of its own (`ifx c then x else y` with `x: s16` binds `$T` to `s16`), else its first
    /// branch that checks at all (an untyped constant, defaulted like a plain literal argument).
    pub(super) fn ifx_binding_operand(&mut self, arg: &CallArg) -> Option<Operand> {
        let expr = arg.expr.as_ref()?;
        let mut fallback = None;
        let typed = self.ifx_branch_operand(arg.scope, expr, &mut fallback);

        typed.or(fallback)
    }

    /// [`Self::ifx_binding_operand`] for one `ifx` expression. A branch that is itself an `ifx`
    /// (`ifx a then (ifx b then x else y) else z`) offers its own branches, so nesting binds too.
    fn ifx_branch_operand(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        fallback: &mut Option<Operand>,
    ) -> Option<Operand> {
        let E::Ifx {
            then_value,
            else_value,
            ..
        } = &expr.kind
        else {
            return None;
        };

        for branch in [then_value, else_value].into_iter().flatten() {
            if matches!(branch.kind, E::Ifx { .. }) {
                if let Some(op) = self.ifx_branch_operand(scope, branch, fallback) {
                    return Some(op);
                }

                continue;
            }

            if is_deferred(branch) {
                continue;
            }

            let Ok(op) = self.check_expr_no_emit(scope, branch) else {
                continue;
            };

            match op {
                Operand::Const {
                    untyped: true, ..
                } => {
                    fallback.get_or_insert(op);
                }
                Operand::Value {
                    ..
                }
                | Operand::Place {
                    ..
                }
                | Operand::Const {
                    ..
                } => {
                    return Some(op);
                }
                _ => {}
            }
        }

        None
    }

    /// How well the arguments of an untyped `.{...}` fit the members of `param`: `None` when
    /// they cannot fill it, else the number of members left to their defaults (a literal with no
    /// values says nothing about the shape, so it fits every type alike). A named member must
    /// exist; positional values must not outnumber the members that take them, must reach the
    /// last member without an initializer, and an array literal needs an array member.
    pub(super) fn struct_lit_fit(
        &mut self,
        param: TypeId,
        fields: &[ast::Arg],
        scope: ScopeId,
        span: Span,
    ) -> Result<std::result::Result<u32, LitMisfit>> {
        if self.size_of(param, span).is_err() || fields.is_empty() {
            return Ok(Ok(0));
        }

        let members = self.positional_members(param, span)?;
        let mut positional = 0;
        let mut named = 0;

        for field in fields {
            if let Some(name) = field.name {
                let Some((_, member)) = self.find_member(param, name.name, name.span)? else {
                    return Ok(Err(LitMisfit::NoMember(name.name)));
                };

                if let Err(found) = self.value_fits_member(scope, &field.value, member) {
                    return Ok(Err(LitMisfit::Value {
                        member: Some(name.name),
                        found,
                    }));
                }

                named += 1;
            } else if field.target.is_none() {
                let Some(&(member_name, member, _)) = members.get(positional) else {
                    return Ok(Err(LitMisfit::TooMany));
                };

                if matches!(field.value.kind, E::ArrayLit { .. })
                    && !matches!(
                        self.ty.types.kind(self.ty.types.repr(member)),
                        TypeKind::Array { .. }
                    )
                {
                    return Ok(Err(LitMisfit::Value {
                        member: member_name,
                        found: None,
                    }));
                }

                if let Err(found) = self.value_fits_member(scope, &field.value, member) {
                    return Ok(Err(LitMisfit::Value {
                        member: member_name,
                        found,
                    }));
                }

                positional += 1;
            }
        }

        // All values positional and fewer than the fields without initializers: the literal
        // itself would be rejected, so it is not this type.
        if positional > 0 && positional == fields.len() {
            let needed = self.positional_values_needed(param);

            if positional < needed {
                return Ok(Err(LitMisfit::NotEnough {
                    given: positional,
                    needed,
                }));
            }
        }

        // Positional values fill members from the front, so a type with exactly that many
        // members is closer. Named values pick their members, and a member left to its
        // initializer is not a shortfall.
        let unfilled = if named == 0 {
            members.len().saturating_sub(positional)
        } else {
            let defaults = self.positional_member_defaults(param);
            let named_here = |name: Option<Sym>| {
                fields
                    .iter()
                    .any(|f| f.name.is_some_and(|n| Some(n.name) == name))
            };

            members
                .iter()
                .enumerate()
                .skip(positional)
                .filter(|&(i, &(name, ..))| {
                    !named_here(name) && !defaults.get(i).copied().unwrap_or(false)
                })
                .count()
        };
        Ok(Ok(u32::try_from(unfilled).unwrap_or(u32::MAX)))
    }

    /// Whether a value of a literal can be stored in a member of type `member`. A value that
    /// takes its type from the member (`.A`, `.{...}`) always can. When it cannot, the error
    /// holds the value's own type and the member's, unless the value is an untyped constant
    /// (out of range rather than of the wrong type).
    fn value_fits_member(
        &mut self,
        scope: ScopeId,
        value: &ast::Expr,
        member: TypeId,
    ) -> std::result::Result<(), Option<(TypeId, TypeId)>> {
        if is_deferred(value) {
            return Ok(());
        }

        let Ok(op) = self.check_expr_no_emit(scope, value) else {
            return Ok(());
        };
        let found = match op {
            Operand::Value {
                ty, ..
            }
            | Operand::Place {
                ty, ..
            }
            | Operand::Const {
                ty, ..
            } => Some((ty, member)),
            _ => None,
        };
        let probe = CallArg {
            name: None,
            spread: false,
            expr: Some(value.clone()),
            op: Some(op),
            span: value.span,
            scope,
            written: None,
            own: OwnType::Unknown,
        };

        self.arg_cost(&probe, member, false)
            .map(drop)
            .map_err(|_| found)
    }

    /// The fit of a deferred argument to `param` that breaks ties between equally cheap
    /// candidates: see [`Self::struct_lit_fit`]. Arguments of any other shape fit alike.
    pub(super) fn arg_fit(&mut self, arg: &CallArg, param: TypeId) -> Result<u32> {
        if arg.op.is_none()
            && let Some(ast::Expr {
                kind:
                    E::StructLit {
                        ty: None,
                        fields,
                    },
                ..
            }) = &arg.expr
        {
            return Ok(self
                .struct_lit_fit(param, fields, arg.scope, arg.span)?
                .unwrap_or(0));
        }

        Ok(0)
    }

    /// `macro_call`: a Code parameter of a macro also binds a variable by name.
    pub(super) fn arg_cost(
        &mut self,
        arg: &CallArg,
        param: TypeId,
        macro_call: bool,
    ) -> Result<u32> {
        if self.is_register_operand_type(param, arg.span) {
            return self.register_arg_cost(arg, macro_call);
        }

        let Some(op) = &arg.op else {
            return self.deferred_arg_cost(arg, param, macro_call);
        };
        let untyped = matches!(
            op,
            Operand::Const {
                untyped: true,
                ..
            }
        );

        if let Some(cost) = self.special_operand_cost(op, arg, param)? {
            return Ok(cost);
        }

        let from = op.ty();

        // An untyped float constant that `float32` holds as written prefers a `float32`
        // parameter to a `float64` one (`log(2.0)` is `log(float32)`), though the type it has
        // with nothing to ask for one is `float64`.
        if untyped
            && let Operand::Const {
                value: Value::Float(x, precision),
                ..
            } = op
            && *precision != crate::lexer::FloatLiteralPrecision::Float64
            && crate::sema::convert::float32_holds(*x)
        {
            match self.ty.types.repr(param) {
                TypeId::F32 => return Ok(convert::EXACT),
                TypeId::F64 => return Ok(convert::LITERAL + 1),
                _ => {}
            }
        }

        // Code macro parameters may quote a caller variable by name.
        if param == TypeId::CODE
            && macro_call
            && matches!(op, Operand::Place { .. })
            && matches!(arg.expr.as_ref().map(|e| &e.kind), Some(E::Ident(_, _)))
            && self
                .classify(from, Facts::argument(untyped), param)
                .is_none()
        {
            return Ok(convert::TO_CODE);
        }

        self.classify(from, Facts::argument(untyped), param)
            .map(|c| c.cost())
            .ok_or_else(|| {
                let d = Diagnostic::new(
                    Code::CallMismatch,
                    arg.span,
                    format!(
                        "argument of type `{}` does not match parameter type `{}`",
                        self.ty.types.name(from),
                        self.ty.types.name(param)
                    ),
                )
                .with_data(Data::Argument(ArgumentFault::TypeMismatch));
                let d = self.with_declaration_notes(d, (from, "argument"), (param, "parameter"));

                Box::new(self.with_conversion_hint(d, from, param, arg.site()))
            })
    }

    /// `d` with a note saying where each of two types is declared, when they print the same
    /// (a module loaded twice has two `Vec2`s). Each type comes with how the message calls it
    /// (`argument`, `expected`, ...). Used by every diagnostic that names two types.
    pub(in crate::sema) fn with_declaration_notes(
        &self,
        d: Diagnostic,
        (first, first_role): (TypeId, &str),
        (second, second_role): (TypeId, &str),
    ) -> Diagnostic {
        let name = self.ty.types.name(first);

        if first == second || name != self.ty.types.name(second) {
            return d;
        }

        let (Some(a), Some(b)) = (self.declaration_span(first), self.declaration_span(second))
        else {
            return d;
        };

        let path = |span: Span| {
            self.src
                .sources
                .try_get(span.file)
                .map(|source| &source.path)
        };

        if path(a) == path(b) {
            return d.with_note(
                a,
                format!("both `{name}` types are declared here, in separate copies of this file"),
            );
        }

        d.with_note(a, format!("the {first_role}'s `{name}` is declared here"))
            .with_note(b, format!("the {second_role}'s `{name}` is declared here"))
    }

    /// Where the struct, enum or distinct type `ty` is declared, looking through the pointers
    /// and arrays that hold it.
    fn declaration_span(&self, ty: TypeId) -> Option<Span> {
        let mut inner = ty;

        loop {
            match self.ty.types.kind(inner) {
                TypeKind::Pointer(next) => inner = *next,
                TypeKind::Array {
                    elem, ..
                } => inner = *elem,
                _ => break,
            }
        }

        let span = match self.ty.types.kind(inner) {
            TypeKind::Distinct(_) => self.ty.nominal_origins.get(&inner)?.0,
            _ => self.ty.types.declaration(inner)?,
        };

        (span != Span::NONE).then_some(span)
    }

    /// The cost of an `#asm` register operand argument, which only a macro takes.
    fn register_arg_cost(&mut self, arg: &CallArg, macro_call: bool) -> Result<u32> {
        if !macro_call {
            return err(
                Code::CallMismatch,
                arg.span,
                "register operands require an expanded procedure",
            );
        }

        if let Some(expr) = &arg.expr
            && self.asm_reg_named(arg.scope, expr)?.is_some()
        {
            return Ok(convert::EXACT);
        }

        err(
            Code::CallMismatch,
            arg.span,
            "expected an #asm register operand, not a scalar or memory value",
        )
    }

    /// Whether the values of the array literal `elems` can be elements of `param`, when `param` is an
    /// array or slice. A value with no type of its own, or one that cannot be checked yet, fits.
    fn array_lit_elements_fit(
        &mut self,
        arg: &CallArg,
        elems: &[ast::Expr],
        param: TypeId,
        macro_call: bool,
    ) -> bool {
        let TypeKind::Array {
            elem, ..
        } = *self.ty.types.kind(self.ty.types.repr(param))
        else {
            return true;
        };

        // Any expression is a `Code` element, and its value need not check on its own.
        if elem == TypeId::CODE {
            return true;
        }

        elems.iter().all(|value| {
            if is_deferred(value) {
                return true;
            }

            let Ok(op) = self.check_expr_no_emit(arg.scope, value) else {
                return true;
            };
            let probe = CallArg {
                op: Some(op),
                expr: Some(value.clone()),
                span: value.span,
                ..arg.clone()
            };

            self.arg_cost(&probe, elem, macro_call).is_ok()
        })
    }

    /// The cost of an argument that is not checked yet (a lambda, `.{...}`, `ifx`, a `Code`
    /// argument): whether it fits at all, and how closely.
    fn deferred_arg_cost(&mut self, arg: &CallArg, param: TypeId, macro_call: bool) -> Result<u32> {
        if let Some(ast::Expr {
            kind: E::Lambda {
                header, ..
            },
            ..
        }) = &arg.expr
        {
            match self.ty.types.kind(param) {
                TypeKind::Proc(pt) if pt.params.len() == header.params.len() => {}
                TypeKind::Proc(_) => {
                    return Err(self.lambda_arity_error(header.params.len(), param, arg.span));
                }
                _ => {
                    return err(
                        Code::CallMismatch,
                        arg.span,
                        format!("a lambda cannot be passed as {}", self.ty.types.name(param)),
                    );
                }
            }
        }

        match &arg.own {
            OwnType::Value(op) if param != TypeId::CODE || op.ty() == TypeId::CODE => {
                let probe = CallArg {
                    op: Some(op.clone()),
                    ..arg.clone()
                };

                return self.arg_cost(&probe, param, macro_call);
            }
            OwnType::AutoCast(value) if param != TypeId::CODE => {
                return self.auto_cast_cost(arg, value, param, macro_call);
            }
            OwnType::OnlyCode(why) if param != TypeId::CODE => return Err(why.clone()),
            _ => {}
        }

        // Any expression converts to a `Code` parameter (plain procedures too), at a distance: a
        // parameter that takes its value is nearer.
        if param == TypeId::CODE {
            return Ok(convert::TO_CODE);
        }

        // A `#code` literal is `Code` and nothing else: it fits no value-typed parameter.
        if matches!(arg.expr.as_ref().map(|e| &e.kind), Some(E::Code(..)))
            && matches!(
                self.ty.types.kind(self.ty.types.repr_struct(param)),
                TypeKind::Bool
                    | TypeKind::Int { .. }
                    | TypeKind::Float { .. }
                    | TypeKind::String
                    | TypeKind::Type
                    | TypeKind::Pointer(_)
                    | TypeKind::Proc(_)
                    | TypeKind::Array { .. }
                    | TypeKind::Struct(_)
                    | TypeKind::Enum(_)
            )
        {
            return err(
                Code::CallMismatch,
                arg.span,
                format!(
                    "type mismatch: expected `{}`, found `Code`",
                    self.ty.types.name(param)
                ),
            );
        }

        // `ifx c then a else b`: each branch must fit (`"-->"` does not fit a `u8`).
        if let Some(ast::Expr {
            kind:
                E::Ifx {
                    cond,
                    then_value,
                    else_value,
                    ..
                },
            ..
        }) = &arg.expr
        {
            let mut cost = convert::LITERAL;
            // Without a `then` value the condition is the value it gives.
            let then_value = then_value.as_ref().unwrap_or(cond);

            for branch in [Some(then_value), else_value.as_ref()]
                .into_iter()
                .flatten()
            {
                // A branch that is an `ifx` costs what its own branches do.
                if matches!(branch.kind, E::Ifx { .. }) {
                    let probe = CallArg {
                        op: None,
                        expr: Some((**branch).clone()),
                        span: branch.span,
                        ..arg.clone()
                    };

                    cost = cost.max(self.arg_cost(&probe, param, macro_call)?);

                    continue;
                }

                if is_deferred(branch) {
                    continue;
                }

                let Ok(op) = self.check_expr_no_emit(arg.scope, branch) else {
                    continue;
                };
                let probe = CallArg {
                    op: Some(op),
                    expr: Some((**branch).clone()),
                    span: branch.span,
                    ..arg.clone()
                };

                cost = cost.max(self.arg_cost(&probe, param, macro_call)?);
            }

            return Ok(cost);
        }

        // Deferred arguments fit any plausible target; prefer exact-looking ones.
        let scalar = matches!(
            self.ty.types.kind(self.ty.types.repr_struct(param)),
            TypeKind::Bool
                | TypeKind::Int { .. }
                | TypeKind::Float { .. }
                | TypeKind::String
                | TypeKind::Type
        );
        let mut misfit = None;
        // `.{...} * s` builds its literal as the parameter's type, so the literal must fit it.
        let built = arg
            .expr
            .as_ref()
            .map(|e| arithmetic_literal(e).unwrap_or(e));
        let fits = match built.map(|e| &e.kind) {
            // `.{...}` and `.[...]` build aggregates, `.NAME` picks an enum member.
            Some(E::StructLit {
                fields: lit_args, ..
            }) => {
                if !scalar
                    || !self
                        .builtin_member_names(self.ty.types.repr(param))
                        .is_empty()
                {
                    misfit = self
                        .struct_lit_fit(param, lit_args, arg.scope, arg.span)?
                        .err();
                    misfit.is_none()
                } else {
                    false
                }
            }
            Some(E::ArrayLit {
                ty: None,
                elems,
            }) => !scalar && self.array_lit_elements_fit(arg, elems, param, macro_call),
            Some(E::ArrayLit {
                ..
            }) => !scalar,
            Some(_) if let Some(flags) = arg.expr.as_ref().filter(|e| inferred_flags(e)) => {
                if !matches!(self.ty.types.kind(param), TypeKind::Enum(_)) {
                    false
                } else if let Some((member, whole)) = self.missing_member(param, flags)? {
                    return Err(Box::new(
                        self.missing_member_error(arg.scope, param, member, whole),
                    ));
                } else {
                    true
                }
            }
            _ => true,
        };

        if !fits {
            let mut message = format!("{CANNOT_INFER} {}", self.ty.types.name(param));
            let fault = if misfit.is_some() {
                ArgumentFault::CannotInferBecause
            } else {
                ArgumentFault::CannotInfer
            };

            if let Some(misfit) = misfit {
                message.push_str(": ");
                message.push_str(&self.misfit_reason(param, &misfit, arg.span)?);
            }

            return Err(Box::new(
                Diagnostic::new(Code::CallMismatch, arg.span, message)
                    .with_data(Data::Argument(fault)),
            ));
        }

        // A bare `xx` names no type, so a scalar parameter is the likelier target than an
        // array or slice one (`Append(*view, xx byte)` beside an `Append(buf, items: []T)`).
        if matches!(
            arg.expr.as_ref().map(|e| &e.kind),
            Some(E::Cast {
                ty: None,
                ..
            })
        ) && matches!(
            self.ty.types.kind(self.ty.types.repr(param)),
            TypeKind::Array { .. }
        ) {
            return Ok(convert::WIDEN);
        }

        Ok(convert::LITERAL)
    }

    /// The first member that `flags` (see [`inferred_flags`]) names and the enum `param` lacks,
    /// with the span of the expression that names it.
    fn missing_member(
        &mut self,
        param: TypeId,
        flags: &ast::Expr,
    ) -> Result<Option<(ast::Ident, Span)>> {
        Ok(match &flags.kind {
            E::InferredMember(name) => {
                let found = self.enum_with_member(Some(param), name.name)?;

                (!found).then_some((*name, flags.span))
            }
            E::Unary(_, x) => self.missing_member(param, x)?,
            E::Binary(_, a, b) => match self.missing_member(param, a)? {
                Some(missing) => Some(missing),
                None => self.missing_member(param, b)?,
            },
            _ => None,
        })
    }

    /// Why the enum `param` cannot take `member`. A bare name (see `bare_member_expr`: its span
    /// is the whole expression's) is then a name nothing declares, not a `.NAME` the reader wrote.
    fn missing_member_error(
        &self,
        scope: ScopeId,
        param: TypeId,
        member: ast::Ident,
        whole: Span,
    ) -> Diagnostic {
        if member.span == whole {
            self.unknown_identifier(scope, member.name, member.span)
        } else {
            self.no_member(param, member.name, member.span)
        }
    }

    /// The cost of `xx value` for `param`: what `value` would cost by itself, and more than any
    /// implicit conversion where only the cast converts it.
    fn auto_cast_cost(
        &mut self,
        arg: &CallArg,
        value: &Operand,
        param: TypeId,
        macro_call: bool,
    ) -> Result<u32> {
        let Some(ast::Expr {
            kind:
                E::Cast {
                    value: expr,
                    flags,
                    ..
                },
            ..
        }) = &arg.expr
        else {
            return Ok(convert::CAST);
        };
        let probe = CallArg {
            op: Some(value.clone()),
            expr: Some((**expr).clone()),
            ..arg.clone()
        };

        if let Ok(cost) = self.arg_cost(&probe, param, macro_call) {
            return Ok(cost);
        }

        let from = value.ty();
        let number = self.ty.types.is_integer(from) || self.ty.types.is_float(from);
        let target = self.ty.types.repr(param);

        // A cast cannot make a struct of a number, so a struct overload is not a candidate.
        if number && !flags.force && matches!(self.ty.types.kind(target), TypeKind::Struct(_)) {
            return err(
                Code::CallMismatch,
                arg.span,
                format!(
                    "cannot auto cast `{}` to `{}`",
                    self.ty.types.name(from),
                    self.ty.types.name(param)
                ),
            );
        }

        // An integer prefers `float32` to `float64`, as a literal does. A single value is a
        // likelier target than an array or slice (`Append(*view, xx byte)` beside an
        // `Append(buf, items: []T)`).
        let farther =
            target == TypeId::F64 || matches!(self.ty.types.kind(target), TypeKind::Array { .. });

        Ok(convert::CAST + u32::from(farther))
    }

    /// The cost of an integer compile-time code computed (see `Origin::Run`) for the integer
    /// parameter `param`. It is exact for its own type and mild where that type converts. It
    /// converts elsewhere as a literal does, which ranks after both: a `u32` does not go to a
    /// `u16` overload while another takes a `u32` as it is.
    fn own_type_cost(&mut self, own: TypeId, param: TypeId) -> u32 {
        if own == param {
            convert::EXACT
        } else if self.classify(own, Facts::value(false), param).is_some() {
            convert::LITERAL
        } else {
            convert::WIDEN
        }
    }

    /// The cost of an operand with a conversion of its own (a type or procedure value, a
    /// literal that adapts to its parameter); `None` leaves it to the general rules.
    fn special_operand_cost(
        &mut self,
        op: &Operand,
        arg: &CallArg,
        param: TypeId,
    ) -> Result<Option<u32>> {
        match op {
            Operand::Void => {
                return err(Code::CallMismatch, arg.span, "the argument has no value");
            }
            Operand::Type(_) | Operand::PolyStruct(_) if param == TypeId::TYPE => {
                return Ok(Some(convert::EXACT));
            }
            Operand::PolyStruct(_) if param == TypeId::ANY => return Ok(Some(convert::TO_ANY)),
            Operand::Type(_) if param == TypeId::ANY => return Ok(Some(convert::TO_ANY)),
            Operand::Procs(procs) => {
                if let TypeKind::Proc(_) = self.ty.types.kind(param) {
                    for &p in &procs.clone() {
                        if !self.proc(p).is_poly && self.proc_type(p, arg.span)? == param {
                            return Ok(Some(convert::EXACT));
                        }
                    }

                    for &p in &procs.clone() {
                        if self.proc(p).is_poly
                            && self.instantiate_for_proc_type(p, param, arg.span).is_some()
                        {
                            return Ok(Some(convert::WIDEN));
                        }
                    }

                    if procs.len() == 1 && !self.proc(procs[0]).is_poly {
                        let pt = self.proc_type(procs[0], arg.span)?;

                        if let (TypeKind::Proc(a), TypeKind::Proc(b)) =
                            (self.ty.types.kind(pt), self.ty.types.kind(param))
                            && a.params == b.params
                            && a.returns == b.returns
                        {
                            return Ok(Some(convert::WIDEN));
                        }
                    }

                    return Err(Box::new(
                        Diagnostic::new(
                            Code::CallMismatch,
                            arg.span,
                            format!(
                                "procedure does not match parameter type {}",
                                self.ty.types.name(param)
                            ),
                        )
                        .with_data(Data::Argument(ArgumentFault::TypeMismatch)),
                    ));
                }

                if param == TypeId::VOID_PTR || param == TypeId::ANY {
                    return Ok(Some(convert::POINTER));
                }
            }
            // `split(s, ".")` into a `u8` parameter: a one-character string is that byte
            // (`convert` makes the value). A `string` overload is still the closer match.
            Operand::Const {
                value: Value::String(s),
                ..
            } if s.len() == 1 && param == TypeId::U8 => return Ok(Some(convert::WIDEN)),
            Operand::Const {
                value: Value::Int(v),
                untyped: true,
                origin,
                ..
            } if self.ty.types.is_integer(param) => {
                let (bits, signed) = self.ty.types.int_info(param).unwrap();
                let v = match origin {
                    crate::sema::lower::Origin::Unsigned(w) if self.ty.takes_unsigned(param) => {
                        &self.ty.written.get(*w)
                    }
                    _ => v,
                };

                let complement =
                    origin.is_complement() && convert::complement_in(*v, bits, signed).is_some();

                if !(complement
                    || convert::int_constant_fits(*v, bits, signed, origin.bit_pattern()))
                {
                    return err(
                        Code::ConstantOutOfRange,
                        arg.span,
                        format!("constant {v} does not fit in {}", self.ty.types.name(param)),
                    );
                }

                // Jai lets an untyped integer constant (`#char ","`, `3`) stand for an
                // enum value; rank it below every ordinary integer conversion.
                if matches!(self.ty.types.kind(param), TypeKind::Enum(_))
                    && !self.ty.types.is_loose_enum(param)
                {
                    return Ok(Some(convert::SUBTYPE));
                }

                if op.has_own_type() {
                    return Ok(Some(self.own_type_cost(op.ty(), param)));
                }

                return Ok(Some(if param == TypeId::S64 {
                    convert::EXACT
                } else {
                    convert::LITERAL
                }));
            }
            Operand::Const {
                value: Value::Float(_, crate::lexer::FloatLiteralPrecision::Float64),
                untyped: true,
                ..
            } if self.ty.types.repr(param) == TypeId::F32 => {
                return err(
                    Code::BinaryFloatingLiteral,
                    arg.span,
                    "this floating literal requires float64 precision (use an explicit cast to round it)",
                );
            }
            // A string literal is NUL-terminated, so it converts to a C string.
            Operand::Const {
                value: Value::String(_),
                ..
            } if self.ty.types.pointee(param) == Some(TypeId::U8) => {
                return Ok(Some(convert::POINTER));
            }
            // A string literal converts to a `#type,distinct` / `#type,isa` string variant.
            Operand::Const {
                value: Value::String(_),
                ..
            } if matches!(self.ty.types.kind(param), TypeKind::Distinct(_))
                && self.ty.types.repr(param) == TypeId::STRING =>
            {
                return Ok(Some(convert::LITERAL));
            }
            _ => {}
        }

        Ok(None)
    }
}
