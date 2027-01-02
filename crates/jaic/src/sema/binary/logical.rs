//! Logical operators and string comparison.
use crate::ast::BinOp;
use crate::diagnostics::Code;
use crate::ir::{CmpOp, Ty};
use crate::sema::binary::Binary;
use crate::sema::calls::{Overloaded, binop_text};
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ir};

impl Compiler {
    pub(in crate::sema) fn check_logical(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        node: Binary<'_>,
        span: Span,
    ) -> Result<Operand> {
        let Binary {
            op,
            a,
            b,
        } = node;
        let lhs = self.check_expr(f, scope, a, Some(TypeId::BOOL))?;
        let left = f.nodes.last();
        // The condition of an `#if` is made of these, and may decide which operators exist.
        let settled = matches!(
            lhs,
            Operand::Const {
                value: Value::Bool(_),
                ..
            }
        );

        if !settled && self.overloads_logical(scope, node, lhs.ty(), span)? {
            let rhs = self.check_expr(f, scope, b, None)?;

            if let Overloaded::Called(result) =
                self.try_binary_operator_overload(f, scope, node, &lhs, &rhs, span)?
            {
                return Ok(result);
            }
        }

        if let Operand::Const {
            value, ..
        } = &lhs
        {
            let truth = match value {
                Value::Bool(v) => Some(*v),
                Value::Int(v) => Some(*v != 0),
                Value::Null => Some(false),
                _ => None,
            };

            if let Some(t) = truth {
                // Short-circuit at compile time.
                if (op == BinOp::And && !t) || (op == BinOp::Or && t) {
                    return Ok(Operand::bool(t));
                }

                let rhs = self.check_expr(f, scope, b, Some(TypeId::BOOL))?;
                let right = f.nodes.last();

                if let Operand::Const {
                    value, ..
                } = &rhs
                {
                    // A type or a procedure holds.
                    let r = value.truth().unwrap_or(true);

                    return Ok(Operand::bool(r));
                }

                let rhs = self.settle_untyped(rhs, None);
                let (ty, v) = self.rvalue(f, rhs, span)?;
                let v = self.test_operand(f, right, ty, v, span)?;

                return Ok(Operand::Value {
                    ty: TypeId::BOOL,
                    val: v,
                });
            }
        }

        let lhs = self.settle_untyped(lhs, None);
        let (lty, lv) = self.rvalue(f, lhs, span)?;
        let lc = self.test_operand(f, left, lty, lv, span)?;
        let result = f.b.alloca(1, 1);

        f.b.store(Ty::I8, result, lc);
        let rhs_block = f.b.new_block();
        let done = f.b.new_block();

        if op == BinOp::And {
            f.b.branch(lc, rhs_block, done);
        } else {
            f.b.branch(lc, done, rhs_block);
        }

        f.b.switch_to(rhs_block);
        let rhs = self.check_expr(f, scope, b, Some(TypeId::BOOL))?;
        let right = f.nodes.last();
        let rhs = self.settle_untyped(rhs, None);
        let (rty, rv) = self.rvalue(f, rhs, span)?;
        let rc = self.test_operand(f, right, rty, rv, span)?;

        f.b.store(Ty::I8, result, rc);
        f.b.jump(done);
        f.b.switch_to(done);
        Ok(Operand::Value {
            ty: TypeId::BOOL,
            val: f.b.load(Ty::I8, result),
        })
    }

    /// Whether an `operator &&` or `operator ||` takes the operands of `node`, whose left one has
    /// type `left`. Such an operator is called with both operands evaluated. Decided without
    /// emitting code, since the built-in operator may skip the right operand.
    fn overloads_logical(
        &mut self,
        scope: ScopeId,
        node: Binary<'_>,
        left: TypeId,
        span: Span,
    ) -> Result<bool> {
        if self
            .operand_operator_candidates(scope, binop_text(node.op), &[left])?
            .is_empty()
        {
            return Ok(false);
        }

        let mut scratch = self.scratch_ctx(scope);
        let (Ok(lhs), Ok(rhs)) = (
            self.check_expr(&mut scratch, scope, node.a, None),
            self.check_expr(&mut scratch, scope, node.b, None),
        ) else {
            return Ok(false);
        };
        let tried =
            self.try_binary_operator_overload(&mut scratch, scope, node, &lhs, &rhs, span)?;

        Ok(matches!(tried, Overloaded::Called(_)))
    }

    pub(in crate::sema) fn string_compare(
        &mut self,
        f: &mut FnCtx,
        op: BinOp,
        x: ir::Val,
        y: ir::Val,
        span: Span,
    ) -> Result<Operand> {
        if !matches!(op, BinOp::Eq | BinOp::Ne) {
            return Err(Box::new(
                Diagnostic::new(
                    Code::BinaryStringsOnlyCompared,
                    span,
                    "strings can only be compared with `==` and `!=`",
                )
                .with_help("to order two strings, compare their bytes in a loop"),
            ));
        }

        let result = f.b.alloca(1, 1);
        let lc = f.b.load(Ty::I64, x);
        let rc = f.b.load(Ty::I64, y);
        let same_len = f.b.cmp(CmpOp::Eq, Ty::I64, lc, rc);

        f.b.store(Ty::I8, result, same_len);
        let cmp_block = f.b.new_block();
        let done = f.b.new_block();

        f.b.branch(same_len, cmp_block, done);
        f.b.switch_to(cmp_block);
        let xp = self.view_data_at(f, x);
        let xd = f.b.load(Ty::Ptr, xp);
        let yp = self.view_data_at(f, y);
        let yd = f.b.load(Ty::Ptr, yp);
        let r =
            f.b.intrinsic(ir::Intrinsic::Memcmp, vec![xd, yd, lc], &[Ty::I16]);
        let zero = f.b.iconst(Ty::I16, 0);
        let eq = f.b.cmp(CmpOp::Eq, Ty::I16, r.get(0), zero);

        f.b.store(Ty::I8, result, eq);
        f.b.jump(done);
        f.b.switch_to(done);
        let mut v = f.b.load(Ty::I8, result);

        if op == BinOp::Ne {
            let one = f.b.iconst(Ty::I8, 1);

            v = f.b.bin(ir::BinOp::Xor, Ty::I8, v, one);
        }

        Ok(Operand::Value {
            ty: TypeId::BOOL,
            val: v,
        })
    }
}
