//! Expression checking and lowering.
mod idents;
mod ifx;
mod indexing;
mod scopes;
mod unary;

use super::binary::Binary;
use super::cast_shift::starts_with_shift;
use super::code_export::Recorded;
use super::lower::{FnCtx, Operand, Origin};
use super::{Arc, Compiler, Result, ScopeId, Sym, TypeId, Value, ast, err, err_help, ir};
use crate::ast::{BinOp, ExprKind as E};
use crate::diagnostics::{Code, Data};
use crate::ide::Recorder;
use crate::ir::Ty;
use crate::types::{ArrayKind, TypeKind};

/// An expression with no type of its own, which takes the type of context: the other branch of an
/// `ifx`, the other operand of an operator, the parameter of a candidate overload or the target of
/// a cast. `.NAME`, `.{...}` and `.[...]` are these; everything else is typed from its own parts.
pub(super) fn takes_context_type(e: &ast::Expr) -> bool {
    matches!(
        e.kind,
        E::InferredMember(_)
            | E::StructLit {
                ty: None,
                ..
            }
            | E::ArrayLit {
                ty: None,
                ..
            }
    )
}

/// A bare `xx`: it converts to whatever type its context gives it.
pub(super) fn is_bare_cast(e: &ast::Expr) -> bool {
    matches!(
        e.kind,
        E::Cast {
            ty: None,
            ..
        }
    )
}

/// Whether `e` waits for its sibling: it takes its type from context (or is a bare `xx`) while
/// the sibling is typed on its own, so the sibling is checked first and `e` is checked with its
/// type as a hint.
pub(super) fn takes_sibling_type(e: &ast::Expr, sibling: &ast::Expr) -> bool {
    let waits = |x: &ast::Expr| takes_context_type(x) || is_bare_cast(x);
    waits(e) && !waits(sibling)
}

/// `ifx cond else e` without a `then`: the interesting part of the condition is the value.
/// `!x` and `!f(x)` give `x`, `x >= y` gives `x` and a call `f(x, ...)` gives `x`.
fn implicit_then_expr(cond: &ast::Expr) -> Option<&ast::Expr> {
    match &cond.kind {
        E::Unary(ast::UnOp::Not, inner) => Some(implicit_then_expr(inner).unwrap_or(inner)),
        E::Binary(
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
            lhs,
            _,
        ) => Some(lhs),
        E::Call {
            args, ..
        } => args.first().map(|a| &a.value),
        _ => None,
    }
}

/// Expressions checked between two questions to the check's time limit.
pub(in crate::sema) const EXPR_POLL_INTERVAL: u8 = 63;

impl Compiler {
    /// `cast(T, trunc)` casts the value of `trunc`: the modifiers go after `cast,`. Says so when
    /// that name is not declared.
    fn modifier_as_value<T>(
        &self,
        value: &ast::Expr,
        target: TypeId,
        checked: Result<T>,
    ) -> Result<T> {
        checked.map_err(|mut error| {
            if let E::Ident(name) = &value.kind
                && error.code == Code::UnknownIdentifier
                && matches!(name.as_str(), "trunc" | "no_check")
            {
                let name = name.as_str();

                error.help.push(format!(
                    "`{name}` is a cast modifier, not an argument: write `cast,{name}({}) value`",
                    self.ty.types.name(target)
                ));
                // The modules that declare the name are not what was meant.
                error.data = Data::None;
            }

            error
        })
    }

    /// The place `#location(target)` names: where the code of a `Code` value named by
    /// `target` was written, else where `target` itself is.
    fn location_span(&mut self, scope: ScopeId, target: &ast::Expr) -> crate::source::Span {
        if matches!(target.kind, E::Ident(_))
            && let Ok(Operand::Const {
                value: Value::Code(code),
                ..
            }) = self.check_expr_no_emit(scope, target)
        {
            return match &*self.pr.codes[code.0 as usize] {
                ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => e.span,
                ast::CodeBody::Stmt(s) => s.span,
                ast::CodeBody::Block(b) => b.span,
            };
        }

        target.span
    }

    /// What an expression that checked to `op` has for typed code: its type, or for a name that
    /// stands for one procedure, not a polymorphic one, the procedure, whose type is made when
    /// typed code reads it, as the callee of a call has it.
    fn expression_type(&self, op: &Operand) -> Recorded {
        if op.ty() == TypeId::COMPILE_TIME
            && let Operand::Procs(procs) = op
            && let [procedure] = procs.as_slice()
            && !self.proc(*procedure).is_poly
        {
            return Recorded::Procedure(*procedure);
        }

        Recorded::Type(op.ty())
    }

    /// A procedure name casts like the procedure value it denotes, and has that value's type as
    /// an expression (`cast(*void) Module.procedure`). An integer is not a `target` for one.
    fn cast_procedure_operand(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        target: TypeId,
        (span, cast): (crate::source::Span, crate::source::Span),
    ) -> Result<Operand> {
        if self.ty.types.is_integer(target)
            && (matches!(op, Operand::Procs(_))
                || matches!(self.ty.types.kind(op.ty()), TypeKind::Proc(_)))
        {
            self.reject_procedure_cast_to_integer(cast, target);
        }

        let Operand::Procs(_) = op else {
            return Ok(op);
        };
        let (ty, val) = self.rvalue(f, op, span)?;

        self.record_expression_type(f, span, ty, false);

        Ok(Operand::Value {
            ty,
            val,
        })
    }

    /// Checks `expr` in `scope`, emits its code into `f` and returns what it denotes: a value, place, constant, type, procedure set, module and so on. `expected` is the type the context wants, if known; it guides literals and inference.
    ///
    /// Every so often it asks whether the check should stop (see [`Compiler::check_not_stopped`]).
    pub fn check_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        // One expression can be as wide as a metaprogram made it (a million-element literal):
        // ask the time limit now and then, not for each one.
        if self.ct.expr_polls == 0 {
            self.ct.expr_polls = EXPR_POLL_INTERVAL;
            self.check_not_stopped(expr.span)?;
        } else {
            self.ct.expr_polls -= 1;
        }

        let address = std::ptr::from_ref(expr) as usize;

        if let Some((wanted, Some(first))) = &f.reused
            && *wanted == address
        {
            return Ok(first.clone());
        }

        // `c: Cursor = ARROW;`: nothing is called `ARROW`, so it is the member of the enum wanted.
        let member = match (&expr.kind, expected) {
            (E::Ident(_), Some(t)) => self.bare_member_expr(scope, expr, Some(t))?,
            _ => None,
        };
        let expr = member.as_ref().unwrap_or(expr);

        let nonuses = f.lifetimes.as_ref().map(|_| f.lifetime_nonuses);
        let comparing = f.lifetime_comparing;
        let metadata_base = f.lifetime_metadata_base;

        if nonuses.is_some()
            && let E::Member(base, _) = &expr.kind
        {
            f.lifetime_metadata_base = Some(base.span);
        }

        if nonuses.is_some()
            && let E::Binary(BinOp::Eq | BinOp::Ne, a, b) = &expr.kind
        {
            f.lifetime_nonuses = [a, b].map(|e| Some(e.span));
            f.lifetime_comparing = true;
        }

        self.ed.sketch_tried(expr.span);
        let target_reads = self.epochs.target_reads;
        let mut result = self.check_expr_kind(f, scope, expr, expected);
        let target_made = self.epochs.target_reads != target_reads;

        if matches!(expr.kind, E::Ident(..) | E::Member(..)) {
            result = result.map(Operand::named_constant);
        }

        if let (Ok(op), Some(expected)) = (&mut result, expected) {
            self.ty.read_for(op, expected);
        }

        if result.is_err() && matches!(expr.kind, E::Member(..)) {
            result = result.map_err(|d| Box::new(self.note_hidden_it(scope, expr, *d)));
        }

        self.ed.expr_checked(expr.span, result.is_ok());

        // Only what has code behind it: a constant is cheaply checked again, and by its new context.
        if let Some((wanted, first)) = &mut f.reused
            && *wanted == address
            && let Ok(
                op @ (Operand::Value {
                    ..
                }
                | Operand::Place {
                    ..
                }
                | Operand::Multi(_)),
            ) = &result
        {
            *first = Some(op.clone());
        }

        if result.is_err()
            && self.ed.recovers_exprs()
            && let Some(op) = self.ide_sketch_recover(f, scope, expr)
        {
            result = Ok(op);
        }

        if let Ok(op) = &result {
            let ty = self.expression_type(op);

            self.record_expression_type(f, expr.span, ty, false);
        }

        f.lifetime_metadata_base = metadata_base;

        if self.ed.is_live()
            && let Ok(op) = &result
        {
            self.lifetime_expression(f, expr, op);
            self.ide_note_expr(expr, op, target_made);

            if self.ed.sketching() {
                self.ide_note_sketch_type(expr.span, op);
            }
        }

        if let Some(saved) = nonuses {
            f.lifetime_nonuses = saved;
            f.lifetime_comparing = comparing;
        }

        result
    }

    fn check_expr_kind(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        match &expr.kind {
            E::Ident(..)
            | E::PolyVar {
                ..
            }
            | E::PolyRestricted {
                ..
            }
            | E::Int(..)
            | E::Float(..)
            | E::Char(..)
            | E::Str(..)
            | E::Bool(..)
            | E::Null
            | E::Uninit
            | E::Context => self.check_literal_expr(f, scope, expr, expected),
            E::Assign {
                ..
            } => err_help(
                Code::AssignNoValue,
                expr.span,
                "an assignment has no value",
                "assign on a line of its own, then use the variable",
            ),
            E::Binary(..)
            | E::Unary(..)
            | E::Call {
                ..
            }
            | E::Member(..)
            | E::InferredMember(..)
            | E::Index(..)
            | E::Cast {
                ..
            }
            | E::Ifx {
                ..
            }
            | E::StructLit {
                ..
            }
            | E::ArrayLit {
                ..
            }
            | E::Lambda {
                ..
            }
            | E::Block(..) => self.check_operator_expr(f, scope, expr, expected),
            E::ArrayType {
                ..
            }
            | E::ProcType(..)
            | E::Proc(..)
            | E::Struct(..)
            | E::Enum(..)
            | E::TypeDirective {
                ..
            } => self.check_type_expr(f, scope, expr, expected),
            E::Run {
                ..
            }
            | E::Code(..)
            | E::Insert(..)
            | E::Location(..)
            | E::CallerLocation
            | E::File
            | E::Filepath
            | E::Line
            | E::ProcedureName(..)
            | E::This
            | E::CompileTime
            | E::Exists(..)
            | E::Bytes(..)
            | E::Backtick(..)
            | E::Bake {
                ..
            }
            | E::ProcedureOfCall(..)
            | E::CallerCode
            | E::ScopeValue(_)
            | E::UnknownDirective(..)
            | E::Asm(..) => self.check_directive_expr(f, scope, expr, expected),
        }
    }

    fn check_literal_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let span = expr.span;

        match &expr.kind {
            E::Ident(name) => self.check_ident(f, scope, *name, span),
            E::PolyVar {
                name, ..
            } => self.check_ident(f, scope, *name, span),
            E::PolyRestricted {
                name, ..
            } => self.check_ident(f, scope, *name, span),
            E::Int(v, spelling) => {
                let origin = Origin::Literal(*spelling);

                // Past `s128`'s range only a `u128` holds the literal.
                let big = v.get();

                if big > i128::MAX as u128 {
                    let to = expected
                        .filter(|&t| self.ty.types.wide_int(t) == Some(false))
                        .unwrap_or(TypeId::U128);

                    return Ok(Operand::Const {
                        ty: to,
                        value: self.wide_int_value(big),
                        untyped: false,
                        origin,
                    });
                }

                let v = v.get() as i128;

                match expected.map(|t| self.ty.types.repr(t)) {
                    Some(t) if self.ty.types.is_float(t) => Ok(Operand::Const {
                        ty: t,
                        value: Value::float(v as f64),
                        untyped: true,
                        origin,
                    }),
                    _ => Ok(Operand::Const {
                        ty: TypeId::S64,
                        value: Value::Int(v),
                        untyped: true,
                        origin,
                    }),
                }
            }
            // A decimal literal meeting a wide float is read again from its text, so it holds
            // that format's nearest value rather than float64's.
            E::Float(_, _, ast::Spelling::Decimal | ast::Spelling::Fractional)
                if let Some(to) = expected
                    && let Some(fmt) = self.ty.types.wide_float(to)
                    && let Some(bytes) = crate::wide_float::parse_decimal(
                        fmt,
                        self.src.sources.snippet(span).trim_start_matches('-'),
                    ) =>
            {
                Ok(Operand::Const {
                    ty: to,
                    value: self.float_value(fmt, bytes),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            // A 4 or 32 digit `0h` bit pattern is a `float16` or `float128` with exactly those
            // bits, which the `f64` the lexer keeps cannot hold.
            E::Float(_, _, ast::Spelling::Radix)
                if let Some((ty, fmt, bits)) = hex_wide_float(self.src.sources.snippet(span)) =>
            {
                let mut bytes = [0u8; 16];
                let size = fmt.size();

                bytes[..size].copy_from_slice(&bits.to_le_bytes()[..size]);

                Ok(Operand::Const {
                    ty,
                    value: self.float_value(fmt, bytes),
                    untyped: false,
                    origin: Origin::Literal(ast::Spelling::Radix),
                })
            }
            E::Float(v, precision, spelling) => Ok(Operand::Const {
                ty: unary::float_literal_type(*precision),
                value: Value::Float(*v, *precision),
                untyped: true,
                origin: Origin::Literal(*spelling),
            }),
            E::Char(c) => Ok(Operand::Const {
                ty: TypeId::U8,
                value: Value::Int(*c as i128),
                untyped: true,
                origin: Origin::Char,
            }),
            E::Str(s) => Ok(Operand::Const {
                ty: TypeId::STRING,
                value: Value::String(s.clone()),
                untyped: false,
                origin: Origin::Computed,
            }),
            E::Bool(b) => Ok(Operand::bool(*b)),
            E::Null => Ok(Operand::Const {
                ty: TypeId::NULL,
                value: Value::Null,
                untyped: true,
                origin: Origin::Computed,
            }),
            E::Uninit => crate::sema::err_help(
                Code::OnlyAllowedDeclaration,
                span,
                "`---` is only allowed as a declaration initializer",
                "write `---` as the whole initial value of a declaration: `x: int = ---;`",
            ),
            E::Context => {
                let ty = self.context_type(span)?;
                let Some(ctx) = f.lifetime_current_context() else {
                    return err(
                        Code::ContextNotAvailable,
                        span,
                        "`context` is not available here (procedure is #c_call or #no_context; use push_context)",
                    );
                };

                Ok(Operand::Place {
                    ty,
                    addr: ctx,
                })
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    /// A struct's constant members (types, constants, procedures) are named through a variable
    /// of that struct type without reading it: `Sys.Window` with `Sys: Lib;` is a type. `None`
    /// when this is not a constant-only context or the member is not constant.
    fn constant_member_of_variable(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        base: &ast::Expr,
        member: &ast::Ident,
    ) -> Option<Operand> {
        if f.constant_only.is_none() || !names_variable_path(base) {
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

        self.member_access(f, scope, op, member.name, member.span)
            .ok()
            .filter(|found| {
                matches!(
                    found,
                    Operand::Type(_) | Operand::Const { .. } | Operand::Procs(_)
                )
            })
    }

    /// A fixed array's count is part of its type, so `variable.count` is constant although the
    /// variable is not: naming it reads no value.
    fn fixed_count_of_variable(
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

    fn check_operator_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let span = expr.span;

        match &expr.kind {
            E::Binary(op, a, b) => {
                let node = Binary {
                    op: *op,
                    a,
                    b,
                };
                self.check_binary(f, scope, node, expected, span)
            }
            E::Unary(op, a) => self.check_unary(f, scope, *op, a, expected, span),
            E::Call {
                ..
            } => self.check_call_expr(f, scope, expr, expected),
            E::Member(base, member) => {
                let is_base = self.pr.member_base.take_if(|s| *s == expr.span).is_some();

                if let Some(op) = self.enclosing_local_constant(f, scope, base, member)? {
                    return Ok(op);
                }

                if !self.pr.const_macro_params.is_empty()
                    && member.name.as_str() == "count"
                    && let E::Ident(name) = &base.kind
                    && let Some(&id) = self.lookup(scope, *name)?.first()
                    && let Some((Value::String(s), _)) = self.pr.const_macro_params.get(&id)
                {
                    let count = s.len();

                    return Ok(Operand::Const {
                        ty: TypeId::S64,
                        value: Value::Int(count as i128),
                        untyped: true,
                        origin: Origin::Computed,
                    });
                }

                // Compile-time code may read type-level constants through a runtime local
                // (`#if table.FLAG`): only the local's type is needed.
                if f.compile_time
                    && let Some(ty) = self.outer_local_type(scope, base)?
                    && !self.names_field(self.ty.types.pointee(ty).unwrap_or(ty), member.name)?
                    && let Ok(op) = self.member_access(
                        f,
                        scope,
                        Operand::Type(self.ty.types.pointee(ty).unwrap_or(ty)),
                        member.name,
                        member.span,
                    )
                {
                    return Ok(op);
                }

                // Code nested in a procedure may also ask for the count of an enclosing
                // procedure's fixed array (`#insert -> string { ... result.base.count ... }`):
                // only its type is read.
                if member.name.as_str() == "count"
                    && names_variable_path(base)
                    && matches!(base.kind, E::Member(..))
                    && self.path_starts_at_outer_local(scope, base)?
                    && let Ok(named) = self.check_expr_no_emit(scope, base)
                    && let TypeKind::Array {
                        kind: ArrayKind::Fixed(n),
                        ..
                    } = self.ty.types.kind(self.ty.types.repr(named.ty()))
                {
                    return Ok(Operand::Const {
                        ty: TypeId::S64,
                        value: Value::Int(*n as i128),
                        untyped: true,
                        origin: Origin::Computed,
                    });
                }

                if let Some(count) = self.fixed_count_of_variable(f, scope, base, member) {
                    return Ok(count);
                }

                // A fixed array's `data` is the address of its storage, constant although the
                // variable is not: `view : []T = .{ 0, buffer.data }`.
                let mut fixed_array_base = None;

                if f.constant_only.is_some()
                    && member.name.as_str() == "data"
                    && names_variable_path(base)
                {
                    let saved = f.constant_only.take();
                    let named = self.check_expr(f, scope, base, None);

                    f.constant_only = saved;

                    if let Ok(op) = named
                        && matches!(
                            self.ty.types.kind(self.ty.types.repr(op.ty())),
                            TypeKind::Array {
                                kind: ArrayKind::Fixed(_),
                                ..
                            }
                        )
                    {
                        fixed_array_base = Some(op);
                    }
                }

                if fixed_array_base.is_none()
                    && let Some(found) = self.constant_member_of_variable(f, scope, base, member)
                {
                    return Ok(found);
                }

                let checked = if let Some(op) = fixed_array_base {
                    Ok(op)
                } else {
                    self.pr.member_base = Some(base.span);
                    self.check_expr(f, scope, base, None)
                };
                let base_op = match checked {
                    Ok(op) => op,
                    Err(e) => {
                        // A constant whose `#run` failed still has the type the run returns, so
                        // its members are colored and hovered as fields. Nothing is lowered: the
                        // expression fails either way.
                        if self.ed.is_live()
                            && let Some(ty) = self.failed_run_type(scope, base, 8)
                        {
                            let addr = f.b.iconst(Ty::Ptr, 0);
                            let stand_in = Operand::Place {
                                ty,
                                addr,
                            };

                            self.ide_note_receiver(member.span, &stand_in);

                            if let Ok(op) =
                                self.member_access(f, scope, stand_in, member.name, member.span)
                            {
                                self.ide_note_member_use(member.span, ty, member.name);
                                self.ide_note_member_ref(member.span, member.name, op.ty());
                            }
                        }

                        return Err(e);
                    }
                };

                if self.ed.is_live() {
                    self.ide_note_receiver(member.span, &base_op);
                }

                let base_ty = match &base_op {
                    Operand::Type(t) => *t,
                    other => other.ty(),
                };
                let note = self.ed.is_live().then_some(base_ty);
                let base_is_type = matches!(base_op, Operand::Type(_));
                let result = self.member_access(f, scope, base_op, member.name, member.span);

                if let (Some(ty), Ok(_)) = (note, &result) {
                    self.ide_note_member_use(member.span, ty, member.name);
                }

                // `Struct.field` names the field's type where a type is wanted, or where a member
                // of that type follows (`Anim.joint_map.Entry`). There is no value to read.
                if base_is_type
                    && !is_base
                    && expected != Some(TypeId::TYPE)
                    && matches!(result, Ok(Operand::Type(_)))
                    && self.names_field(base_ty, member.name)?
                {
                    return Err(Box::new(self.member_without_instance(
                        base_ty,
                        member.name,
                        expr.span,
                    )));
                }

                result
            }
            E::InferredMember(name) => {
                // Written `.NAME`, the name starts after the dot; a bare name rewritten to it
                // (`bare_member_expr`) covers the same text.
                let bare = name.span == span;

                self.check_inferred_member(f, scope, name, expected, bare)
            }
            E::Index(base, index) => {
                let element = self.check_index(f, scope, base, index, span)?;

                // An element of a constant array of types (`types[0]`) names a type, not a
                // `Type` variable to read.
                if element.ty() == TypeId::TYPE
                    && f.constant_only.is_none()
                    && !matches!(element, Operand::Type(_) | Operand::Const { .. })
                    && let Ok(known) = self.eval_const(scope, expr, Some(TypeId::TYPE))
                    && let Operand::Type(_)
                    | Operand::Const {
                        ..
                    } = known
                {
                    return Ok(known);
                }

                Ok(element)
            }
            E::Cast {
                ty,
                value,
                flags,
            } => {
                let target = match ty {
                    Some(t) => self.eval_type_in(f, scope, t)?,
                    None => match expected {
                        Some(t) => t,
                        None => {
                            // `xx` without a target: leave the value as-is (the caller converts).
                            return self.check_expr(f, scope, value, None);
                        }
                    },
                };
                // Types flow up through a cast: the operand is typed on its own and then
                // converted, so `cast(float32) (0 - w)` subtracts in `w`'s type. Only literals that
                // have no type of their own (`.NAME`, `.{...}`, `.[...]`) are matched against
                // the target.
                let operand_expected = (cast_operand_needs_target(value)
                    || (self.ty.types.wide_float(target).is_some() && is_decimal_literal(value)))
                .then_some(target);
                let op = self.check_expr(f, scope, value, operand_expected);
                let op = self.say_what_cast_covers(op, span, ty.is_some().then_some(target), value);
                let op = self.modifier_as_value(value, target, op)?;
                let op = self.ty.seen_by(op, target);

                if self.ed.is_live() {
                    self.ide_note_cast(span, target, &op);
                }

                if ty.is_some() {
                    self.warn_cast_shift_precedence(span, value, op.ty(), target);
                }

                let op = self.cast_procedure_operand(f, op, target, (value.span, span))?;
                let op = if flags.no_check || flags.truncate || flags.force {
                    op
                } else {
                    self.check_constant_cast(&op, target, (value.span, span))?;
                    self.emit_cast_check(f, op, target, span, starts_with_shift(value))?
                };
                let result = self.explicit_cast(f, op, target, *flags, span)?;
                let parameters = if matches!(self.ty.types.kind(target), TypeKind::Proc(_)) {
                    self.callable_expression_parameters(scope, ty.as_deref())?
                } else {
                    None
                };

                Ok(result.with_callable(parameters))
            }
            E::Ifx {
                cond,
                then_value,
                else_value,
                is_static,
            } => match else_value {
                Some(e) => self.check_ifx(
                    f,
                    scope,
                    (cond, *is_static),
                    (then_value.as_deref(), Some(e)),
                    expected,
                    span,
                ),
                // `ifx c then a` / `ifx c`: the value, or zero when the condition is false.
                None => self.check_ifx(
                    f,
                    scope,
                    (cond, *is_static),
                    (then_value.as_deref(), None),
                    expected,
                    span,
                ),
            },
            E::StructLit {
                ty,
                fields,
            } => self.check_struct_literal(f, scope, (ty.as_deref(), fields), expected, span),
            E::ArrayLit {
                ty,
                elems,
            } => self.check_array_literal(f, scope, (ty.as_deref(), elems), expected, span),
            E::Lambda {
                header,
                body,
            } => self.check_lambda(scope, header, body, expected, span),
            E::Block(block) => self.check_block_value(f, scope, block, expected, span),
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    fn check_type_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        _expected: Option<TypeId>,
    ) -> Result<Operand> {
        let span = expr.span;

        match &expr.kind {
            E::ArrayType {
                size,
                elem,
            } => {
                let elem = self.eval_type_in(f, scope, elem)?;
                let kind = match size {
                    ast::ArraySize::View => ArrayKind::View,
                    ast::ArraySize::Resizable => ArrayKind::Resizable,
                    ast::ArraySize::Fixed(size_expr) => {
                        let n = self.check_expr(f, scope, size_expr, Some(TypeId::S64))?;
                        let count = match &n {
                            Operand::Const {
                                value: Value::Int(v),
                                ..
                            } => Some(*v),
                            // An element of a constant array, or another constant that only
                            // evaluating the expression shows.
                            _ => match self.const_value_of_type(scope, size_expr, TypeId::S64) {
                                Ok(Value::Int(n)) => Some(n),
                                _ => None,
                            },
                        };

                        match count {
                            Some(n) if n >= 0 => ArrayKind::Fixed(n as u64),
                            _ => {
                                return err(
                                    Code::ArraySize,
                                    span,
                                    format!(
                                        "array size must be a non-negative constant, found {}",
                                        self.describe(&n)
                                    ),
                                );
                            }
                        }
                    }
                };

                Ok(Operand::Type(self.ty.types.array(elem, kind)))
            }
            E::ProcType(header) => Ok(Operand::Type(self.proc_type_from_header(f, scope, header)?)),
            E::Proc(lit) => {
                let name = Sym::intern("anonymous_procedure");
                let key = lit.header.id;
                let proc = if let Some(&p) = self.pr.anonymous_procs.get(&(key, scope)) {
                    p
                } else {
                    let p = self.new_source_proc(name, lit.clone(), scope, span);

                    self.check_foreign_not_poly(p, lit, span)?;

                    self.pr.anonymous_procs.insert((key, scope), p);
                    p
                };

                Ok(Operand::Procs(vec![proc]))
            }
            E::Struct(lit) => {
                if let Some(&t) = self.ty.anonymous.get(&(lit.id, scope)) {
                    return Ok(Operand::Type(t));
                }

                self.check_struct_modify(Sym::intern("struct"), lit)?;
                let t = self.new_struct_type(
                    Sym::intern("struct"),
                    lit.clone(),
                    scope,
                    Vec::new(),
                    None,
                );

                self.ty.anonymous.insert((lit.id, scope), t);
                Ok(Operand::Type(t))
            }
            E::Enum(lit) => {
                if let Some(&t) = self.ty.anonymous.get(&(lit.id, scope)) {
                    return Ok(Operand::Type(t));
                }

                let t = self.new_enum_type(Sym::intern("enum"), lit, scope)?;

                self.ty.anonymous.insert((lit.id, scope), t);
                Ok(Operand::Type(t))
            }
            E::TypeDirective {
                modifier,
                ty,
                from,
            } => {
                if let (ast::TypeModifier::Plain, E::ProcType(header)) = (modifier, &ty.kind)
                    && from.is_empty()
                    && crate::sema::procs::has_poly(ty)
                {
                    return Ok(Operand::Type(self.poly_shape_alias(scope, header)));
                }

                let base = self.eval_type_in(f, scope, ty)?;
                let from = from
                    .iter()
                    .map(|t| Ok((self.eval_type_in(f, scope, t)?, t.span)))
                    .collect::<Result<Vec<_>>>()?;
                let from = self.distinct_from_types(*modifier, base, &from)?;

                if modifier == &ast::TypeModifier::Plain {
                    Ok(Operand::Type(base))
                } else {
                    let isa = *modifier == ast::TypeModifier::Isa;
                    let t = self.ty.types.new_distinct(crate::types::DistinctInfo {
                        name: Sym::intern("distinct"),
                        base,
                        isa,
                        from,
                    });

                    self.ty.nominal_origins.insert(t, (span, scope));
                    Ok(Operand::Type(t))
                }
            }
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }

    fn check_directive_expr(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        let span = expr.span;

        match &expr.kind {
            E::Run {
                body,
                flags,
            } => self.check_run(scope, body, flags, expected, span),
            E::Code(body, typed) => {
                if *typed {
                    self.check_typed_code(scope, body, expr.span)?;
                }

                let id = self.add_code(body.clone(), scope);

                Ok(Operand::Const {
                    ty: TypeId::CODE,
                    value: Value::Code(id),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            E::Insert(insert) => self.check_insert_expr(f, scope, insert, expected),
            E::Location(target) => {
                let loc_span = match target {
                    Some(e) => self.location_span(scope, e),
                    None => span,
                };
                self.location_operand(f, loc_span)
            }
            E::CallerLocation => {
                self.reject_caller_location_outside_default(span);
                self.location_operand(f, span)
            }
            // `#file` is the full path of the file, as loaded.
            E::File => {
                let path =
                    crate::paths::program_path(&self.src.sources.get(span.file).path.to_string());

                Ok(Operand::Const {
                    ty: TypeId::STRING,
                    value: Value::String(path.as_bytes().into()),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            E::Filepath => {
                let path = self.src.sources.get(span.file).path.to_path();
                let dir = path.parent().map_or_default(|p| {
                    format!("{}/", crate::paths::program_path(&p.display().to_string()))
                });

                Ok(Operand::Const {
                    ty: TypeId::STRING,
                    value: Value::String(dir.as_bytes().into()),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            E::Line => {
                let (line, _) = self.src.sources.get(span.file).line_col(span.start);
                Ok(Operand::untyped_int(line as i128))
            }
            E::ProcedureName(_) => {
                let name = f.proc.map_or_default(|p| self.proc(p).name.to_string());

                Ok(Operand::Const {
                    ty: TypeId::STRING,
                    value: Value::String(name.as_bytes().into()),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            E::This => {
                // In a macro body `#this` is the procedure the macro expanded into; the
                // module only answers when no struct or procedure does.
                let mut result = self.check_this_in(scope, span, false);

                for frame in f.macros.iter().rev() {
                    if result.is_ok() {
                        break;
                    }

                    result = self.check_this_in(frame.caller_scope, span, false);
                }

                if let (Err(_), Some(caller)) = (&result, f.backtick_scope) {
                    // A deferred macro statement runs after its frame is gone.
                    result = self.check_this_in(caller, span, false);
                }

                if result.is_err() {
                    result = self.check_this(scope, span);
                }

                result
            }
            E::CompileTime => {
                if f.compile_time {
                    return Ok(Operand::bool(true));
                }

                let v =
                    f.b.intrinsic(ir::Intrinsic::IsCompileTime, Vec::new(), &[Ty::I8]);

                Ok(Operand::Value {
                    ty: TypeId::BOOL,
                    val: v.get(0),
                })
            }
            E::Exists(e, other) => {
                // Only the types are asked: a local the operands read need not have a value.
                let type_only = std::mem::replace(&mut f.type_only, true);
                let other_checked = match other {
                    Some(other) => self.check_expr(f, scope, other, None).map(|_| ()),
                    None => Ok(()),
                };
                let exists = other_checked.is_ok()
                    && if let E::Ident(name) = &e.kind {
                        let found = !self.lookup(scope, *name)?.is_empty();

                        // A metaprogram may still add the name: the `#if` waits for it.
                        if !found
                            && self.epochs.in_static_condition
                            && self.epochs.code_may_arrive
                            && !self.epochs.exists_decided
                            && !self.epochs.placeholders_final
                        {
                            f.type_only = type_only;
                            self.epochs.placeholder_misses += 1;

                            return err(
                                Code::UnknownIdentifier,
                                span,
                                format!("unknown identifier `{name}`"),
                            );
                        }

                        found
                    } else {
                        // `#exists(S.field)` asks about the member, not for its value.
                        self.pr.member_base = Some(e.span);
                        self.check_expr(f, scope, e, None).is_ok()
                    };

                f.type_only = type_only;
                other_checked?;
                Ok(Operand::bool(exists))
            }
            E::Bytes(e) => {
                // Raw machine code cannot run here; the debug-trap encodings (x64 `int3`,
                // arm64 `brk #0`) still trap.
                if let E::ArrayLit {
                    elems, ..
                } = &e.kind
                {
                    let bytes: Vec<u128> = elems
                        .iter()
                        .filter_map(|el| match el.kind {
                            E::Int(v, ..) => Some(v.get()),
                            _ => None,
                        })
                        .collect();

                    if bytes == [0xCC] || bytes == [0x20, 0x00, 0x20, 0xD4] {
                        f.b.intrinsic(ir::Intrinsic::DebugBreak, Vec::new(), &[]);
                        return Ok(Operand::Void);
                    }
                }

                self.check_expr(f, scope, e, expected)
            }
            E::Backtick(inner) => {
                let caller = match (f.macros.last(), f.backtick_scope) {
                    (_, Some(s)) => s,
                    (Some(frame), None) => frame.caller_scope,
                    (None, None) => {
                        return crate::sema::err_help(
                            Code::BacktickNames,
                            span,
                            "backtick names are only valid inside macros",
                            "a backtick name reaches the caller of a macro: outside a macro, write the name without the backtick",
                        );
                    }
                };
                self.check_expr(f, caller, inner, expected)
            }
            E::Bake {
                callee,
                args,
                kind: ast::BakeKind::DynamicSpecialize,
            } => self.check_dynamic_specialize(f, scope, callee, args, span),
            E::Bake {
                callee,
                args,
                ..
            } => self.check_bake(scope, callee, args, span),
            E::ProcedureOfCall(call) => self.check_procedure_of_call(f, scope, call),
            E::CallerCode => {
                let Some((call, caller_scope)) = self.pr.calls_in_flight.last().cloned() else {
                    return err(
                        Code::CallerCode,
                        span,
                        "#caller_code is only valid as a parameter default",
                    );
                };
                let id =
                    self.add_code(Arc::new(ast::CodeBody::Expr((*call).clone())), caller_scope);

                Ok(Operand::Const {
                    ty: TypeId::CODE,
                    value: Value::Code(id),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
            E::ScopeValue(which) => self.check_scope_value(f, scope, which, span),
            E::UnknownDirective(d) if d.kind == ast::DirectiveKind::Context => {
                Ok(Operand::Type(self.context_type(span)?))
            }
            E::UnknownDirective(d) if d.kind == ast::DirectiveKind::JaicType => {
                Ok(Operand::Type(self.jaic_type(d.operand.as_ref(), span)?))
            }
            E::UnknownDirective(d) => crate::sema::err_help(
                Code::DirectiveNotSupported,
                d.name.span,
                format!(
                    "directive `#{}` is not supported in this position",
                    d.name.name
                ),
                "check the spelling of the directive, or move it to where it is allowed",
            ),
            E::Asm(block) => self.check_asm(f, scope, block),
            _ => unreachable!("dispatched only for this group's operations"),
        }
    }
}

/// A float literal written in decimal, which a wide float target reads again from its text.
fn is_decimal_literal(e: &ast::Expr) -> bool {
    matches!(
        e.kind,
        E::Float(_, _, ast::Spelling::Decimal | ast::Spelling::Fractional)
    )
}

/// Whether a cast operand has no type without context: an inferred `.NAME`, an untyped `.{...}`
/// or `.[...]`, or operators and `ifx` built only from those (`cast(Flags) (.A | .B)`).
/// Everything else is typed bottom-up before the cast converts it.
fn cast_operand_needs_target(e: &ast::Expr) -> bool {
    match &e.kind {
        _ if takes_context_type(e) => true,
        E::Unary(_, x) => cast_operand_needs_target(x),
        E::Binary(_, a, b) => cast_operand_needs_target(a) && cast_operand_needs_target(b),
        E::Ifx {
            then_value: Some(a),
            else_value: Some(b),
            ..
        } => cast_operand_needs_target(a) && cast_operand_needs_target(b),
        _ => false,
    }
}

/// The identifier a path of names (`a.b.c`), which only names storage, starts at.
fn path_root(expr: &ast::Expr) -> Option<&ast::Expr> {
    match &expr.kind {
        E::Ident(_) => Some(expr),
        E::Member(base, _) => path_root(base),
        _ => None,
    }
}

fn names_variable_path(expr: &ast::Expr) -> bool {
    path_root(expr).is_some()
}

/// The type, format and bits of the `0h` literal `text` when it has 4 hex digits (`float16`) or
/// 32 (`float128`).
fn hex_wide_float(text: &str) -> Option<(TypeId, crate::wide_float::WideFloat, u128)> {
    let digits = text.trim_start_matches('-');
    let digits = digits
        .strip_prefix("0h")
        .or_else(|| digits.strip_prefix("0H"))?;
    let digits: String = digits.chars().filter(|&c| c != '_').collect();
    let (ty, fmt) = match digits.len() {
        4 => (TypeId::F16, crate::wide_float::WideFloat::Binary16),
        32 => (TypeId::F128, crate::wide_float::WideFloat::Binary128),
        _ => return None,
    };

    Some((ty, fmt, u128::from_str_radix(&digits, 16).ok()?))
}
