//! Evaluating constant expressions: integers, types, conditions and values, with or without
//! running compile-time code.
use super::lower::Operand;
use super::{Compiler, Result, ScopeId, TypeId, Value, ast, err, ir};
use crate::diagnostics::Code;
use crate::types::TypeKind;

/// A constant expression's value, as an argument of an `#import` passes it on.
pub(in crate::sema) struct ConstLiteral {
    pub value: Value,
    /// `VOID` when it has none.
    pub ty: TypeId,
    /// An untyped literal (`3`, `N` for `N :: 3`), which converts to any numeric type it fits.
    pub untyped: bool,
    /// An untyped integer with a type of its own (`Origin::Run`).
    pub own_type: bool,
    /// The second number of a constant that has one (`Origin::Unsigned`).
    pub written: Option<i128>,
}

impl Compiler {
    /// Evaluates `expr` in `scope` as a constant integer; a bool gives 0 or 1. Fails with `ExpectedConstantInteger` for anything else.
    pub fn eval_int(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<i128> {
        match self.eval_const(scope, expr, None)? {
            Operand::Const {
                value: Value::Int(v),
                ..
            } => Ok(v),
            Operand::Const {
                value: Value::Bool(v),
                ..
            } => Ok(v as i128),
            other => crate::sema::err_help(
                Code::ExpectedConstantInteger,
                expr.span,
                format!(
                    "expected a constant integer, found {}",
                    self.describe(&other)
                ),
                "write a number, or an expression the compiler can compute, such as `16`",
            ),
        }
    }

    /// Evaluates `expr` in `scope` as a constant, running `#run` code if needed. Fails with `ExpectedConstant` if it is not one.
    pub fn eval_const_value(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<Value> {
        Ok(self.eval_const_typed(scope, expr)?.0)
    }

    /// Like `eval_const_value`, also giving the constant's type (`VOID` when it has none).
    pub fn eval_const_typed(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<(Value, TypeId)> {
        let literal = self.eval_const_literal(scope, expr)?;
        Ok((literal.value, literal.ty))
    }

    /// `eval_const_typed`, with what else is known about the constant.
    pub(in crate::sema) fn eval_const_literal(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<ConstLiteral> {
        let literal = |value, ty| ConstLiteral {
            value,
            ty,
            untyped: false,
            own_type: false,
            written: None,
        };
        let op = self.eval_const_or_run(scope, expr, None)?;

        match op {
            Operand::Type(t) => Ok(literal(Value::Type(t), TypeId::VOID)),
            constant @ Operand::Const {
                ..
            } => {
                let own = constant.has_own_type();
                let Operand::Const {
                    value,
                    ty,
                    untyped,
                    origin,
                } = constant
                else {
                    unreachable!("matched as a constant")
                };

                Ok(ConstLiteral {
                    value,
                    ty,
                    untyped,
                    own_type: own,
                    written: match origin {
                        crate::sema::lower::Origin::Unsigned(w) => Some(self.ty.written.get(w)),
                        _ => None,
                    },
                })
            }
            Operand::Procs(p) if p.len() == 1 => Ok(literal(Value::Proc(p[0]), TypeId::VOID)),
            other => err(
                Code::InternalError,
                expr.span,
                format!(
                    "internal compiler error: expected a constant, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// Evaluates the condition of an `#if` as a compile-time bool. Reading a variable is an error.
    pub fn eval_static_condition(&mut self, scope: ScopeId, expr: &ast::Expr) -> Result<bool> {
        self.eval_static_condition_as(scope, expr, Some("#if condition must be a constant"))
    }

    /// `eval_static_condition`, with `what` starting the error for a variable read (`None`
    /// allows variables: a `#assert` executes its condition, so it may read what compile-time
    /// code wrote).
    /// Whether the condition of an `#assert` holds: the layout comparisons bindings write by
    /// the thousand are answered directly (`Self::constant_layout_condition`), the rest are
    /// evaluated as a constant that may read compile-time state.
    pub(in crate::sema) fn eval_assert_condition(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<bool> {
        // `#if #exists` reads this flag while a layout is computed.
        let outer = std::mem::replace(&mut self.epochs.in_static_condition, true);
        let direct = self.constant_layout_condition(scope, expr);

        self.epochs.in_static_condition = outer;

        match direct? {
            Some(holds) => Ok(holds),
            None => self.eval_static_condition_as(scope, expr, None),
        }
    }

    pub fn eval_static_condition_as(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        what: Option<&'static str>,
    ) -> Result<bool> {
        let outer = std::mem::replace(&mut self.epochs.in_static_condition, true);
        let target_reads = self.epochs.target_reads;
        let holds = self.static_condition(scope, expr, what);

        self.epochs.in_static_condition = outer;
        self.epochs.condition_read_target = self.epochs.target_reads != target_reads;

        if self.ed.is_live()
            && let Ok(holds) = holds
        {
            self.ide_note_condition(expr, holds);
        }

        holds
    }

    fn static_condition(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        what: Option<&'static str>,
    ) -> Result<bool> {
        match self.eval_const_as(scope, expr, Some(TypeId::BOOL), what)? {
            Operand::Const {
                value: Value::Bool(b),
                ..
            } => Ok(b),
            Operand::Const {
                value: Value::Int(i),
                ..
            } => Ok(i != 0),
            // Nonzero is true, as for an integer.
            Operand::Const {
                value: Value::Float(x),
                ..
            } => Ok(x.value() != 0.0),
            Operand::Const {
                value: Value::Null,
                ..
            } => Ok(false),
            Operand::Const {
                value: Value::String(text),
                ..
            } => Ok(!text.is_empty()),
            // `#code,null` is the empty code; any other code holds.
            Operand::Const {
                value: Value::Code(code),
                ..
            } => Ok(!matches!(
                &*self.pr.codes[code.0 as usize],
                ast::CodeBody::Null(_)
            )),
            Operand::Const {
                value: Value::Proc(_) | Value::Type(_),
                ..
            }
            | Operand::Type(_)
            | Operand::Procs(_) => Ok(true),
            // A pointer-sized constant computed at compile time (e.g. a procedure address).
            Operand::Const {
                value: Value::Bytes(agg),
                ty,
                ..
            } if self.ty.types.is_pointer(ty)
                || matches!(self.ty.types.kind(ty), TypeKind::Proc(_)) =>
            {
                Ok(!agg.relocs.is_empty() || agg.bytes.iter().any(|&b| b != 0))
            }
            other => err(
                Code::ConditionMustCompile,
                expr.span,
                format!(
                    "#if condition must be a compile-time constant, found {}",
                    self.describe(&other)
                ),
            ),
        }
    }

    /// Evaluate an expression that must fold to a constant (no runtime code).
    pub fn eval_const(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        self.eval_const_as(
            scope,
            expr,
            expected,
            Some("this must be a constant expression"),
        )
    }

    /// `eval_const`, with `what` starting the error for a variable read (`None` allows
    /// variables, whose values are then read at compile time).
    pub(super) fn eval_const_as(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
        what: Option<&'static str>,
    ) -> Result<Operand> {
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx_reusing(ir::FuncOrigin::ConstInit, file);

        f.expression_scope = Some(scope);
        f.constant_only = what;
        // Runtime locals of the enclosing procedure are not visible to constants.
        let scope = self.thunk_scope(scope);
        let op = self.check_expr(&mut f, scope, expr, expected)?;
        let value = match &op {
            Operand::Callable {
                operand, ..
            } => operand.as_ref(),
            other => other,
        };

        match value {
            Operand::Value {
                ..
            }
            | Operand::Place {
                ..
            }
            | Operand::Multi(_) => {
                // Not foldable: run the thunk.
                self.run_thunk(f, op, expr.span)
            }
            _ => {
                self.give_back_thunk(f);
                Ok(op)
            }
        }
    }

    /// Every value of a constant expression (`a, b :: #run f();`).
    pub(super) fn eval_const_all(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
    ) -> Result<Vec<Operand>> {
        self.eval_const_all_expected(scope, expr, None)
    }

    /// Constant results with contextual typing, e.g. `a, b = .MEMBER` in struct defaults.
    pub(super) fn eval_const_all_expected(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Vec<Operand>> {
        if let ast::ExprKind::Run {
            body,
            flags,
        } = &expr.kind
            && let Some(results) = self.run_on_host_twin(scope, body, flags, expr.span)?
        {
            return Ok(results);
        }

        if let ast::ExprKind::Run {
            body,
            flags,
        } = &expr.kind
        {
            let executed = match &**body {
                ast::RunBody::Expr(e) => e.span,
                ast::RunBody::Block(_) => expr.span,
            };

            self.note_plain_run(executed, expr.span, flags);
        }

        if self.meta.twin
            && let ast::ExprKind::Run {
                body, ..
            } = &expr.kind
        {
            return self.run_once_in_twin(scope, body, expr.span, |c| {
                c.eval_const_values(scope, expr, expected)
            });
        }

        self.eval_const_values(scope, expr, expected)
    }

    /// The values of the constant expression `expr`, running it if it is a `#run`.
    fn eval_const_values(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Vec<Operand>> {
        // `#run f()` keeps all of f's results, not only the first.
        let expr = match &expr.kind {
            ast::ExprKind::Run {
                body, ..
            } => match &**body {
                ast::RunBody::Expr(e) => e,
                ast::RunBody::Block(_) => expr,
            },
            _ => expr,
        };
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(ir::FuncOrigin::ConstInit, file);

        f.expression_scope = Some(scope);
        f.constant_only = Some("constant declaration needs a constant value");
        let scope = self.thunk_scope(scope);
        let op = self.check_expr(&mut f, scope, expr, expected)?;
        let value = match &op {
            Operand::Callable {
                operand, ..
            } => operand.as_ref(),
            other => other,
        };

        match value {
            Operand::Value {
                ..
            }
            | Operand::Place {
                ..
            }
            | Operand::Multi(_) => self.run_thunk_all(f, op, expr.span),
            _ => Ok(vec![op]),
        }
    }

    /// Like `eval_const`, but an expression may read variables, whose values are those at compile time.
    pub fn eval_const_or_run(
        &mut self,
        scope: ScopeId,
        expr: &ast::Expr,
        expected: Option<TypeId>,
    ) -> Result<Operand> {
        self.eval_const_as(scope, expr, expected, None)
    }
}
