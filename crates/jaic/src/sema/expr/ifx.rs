//! `ifx` expressions: branch agreement and constant folding.
use super::{implicit_then_expr, takes_sibling_type};
use crate::diagnostics::Code;
use crate::sema::convert::{Site, int_fits};
use crate::sema::lower::Origin;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, Value, ast};
use crate::types::TypeKind;

impl Compiler {
    /// The type an `ifx` branch contributes, or `None` when it adapts to the other branch
    /// (an untyped constant) or is not a plain value.
    fn ifx_branch_type(op: &Operand) -> Option<TypeId> {
        match op {
            Operand::Const {
                untyped: true, ..
            }
            | Operand::Procs(_)
            | Operand::Void => None,
            other => Some(other.ty()),
        }
    }

    /// Whether `op` is a string constant and `ty` a `*u8`, which a string constant converts to.
    fn is_text_for_c_string(&self, op: &Operand, ty: TypeId) -> bool {
        matches!(
            op,
            Operand::Const {
                value: Value::String(_),
                ..
            }
        ) && self.ty.types.pointee(ty) == Some(TypeId::U8)
    }

    /// Whether the else-value of an `ifx` is a `ty` already: a value of that type, or an untyped
    /// integer constant that fits it.
    fn ifx_arm_has_type(&self, op: &Operand, ty: TypeId) -> bool {
        match op {
            Operand::Const {
                value: Value::Int(v),
                untyped: true,
                ..
            } => self
                .ty
                .types
                .int_info(self.ty.types.repr(ty))
                .is_some_and(|(bits, signed)| int_fits(*v, bits, signed)),
            Operand::Const {
                untyped: true, ..
            }
            | Operand::Procs(_)
            | Operand::Void => false,
            other => other.ty() == ty,
        }
    }

    /// With no target type, an untyped integer constant that does not fit the other arm's
    /// integer type makes the result `s64` when that holds both (`ifx c then 300 else a_u8`).
    fn ifx_overflow_widening(&mut self, (a, b): (&Operand, &Operand)) -> Option<TypeId> {
        let overflows = |c: &Self, constant: &Operand, other: &Operand| {
            let Operand::Const {
                value: Value::Int(v),
                untyped: true,
                ..
            } = constant
            else {
                return false;
            };

            if matches!(
                other,
                Operand::Const {
                    untyped: true,
                    ..
                }
            ) {
                return false;
            }

            let repr = c.ty.types.repr(other.ty());

            c.ty.types
                .int_info(repr)
                .is_some_and(|(bits, signed)| !int_fits(*v, bits, signed))
        };
        let other = if overflows(self, a, b) {
            b
        } else if overflows(self, b, a) {
            a
        } else {
            return None;
        };

        self.implicit_cost(other.ty(), false, TypeId::S64)
            .map(|_| TypeId::S64)
    }

    /// An `ifx` whose arms are both untyped integer constants is an `s64`: it does not become a
    /// narrower signed integer by fitting, so `x: s32 = ifx c then -1 else 1` needs a cast.
    /// An operand of a binary operator is compared as it is, and unsigned and float targets
    /// keep taking the constants (see `docs/spec/types/casts.md`).
    fn reject_narrowed_constant_ifx(
        &mut self,
        (then_op, else_op): (&Operand, &Operand),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<()> {
        let untyped_int = |op: &Operand| {
            matches!(
                op,
                Operand::Const {
                    value: Value::Int(_),
                    untyped: true,
                    ..
                }
            )
        };
        let Some(target) = expected else {
            return Ok(());
        };
        let plain = !matches!(self.ty.types.kind(target), TypeKind::Enum(_))
            && !matches!(
                self.ty.types.kind(self.ty.types.repr(target)),
                TypeKind::Enum(_)
            );
        let narrow = plain
            && self
                .ty
                .types
                .int_info(target)
                .is_some_and(|(bits, signed)| signed && bits < 64);

        if !narrow
            || !untyped_int(then_op)
            || !untyped_int(else_op)
            || self.pr.ifx_operands.contains(&span)
        {
            return Ok(());
        }

        let name = self.ty.types.name(target);

        Err(Box::new(
            Diagnostic::new(Code::ImplicitNarrowing,
                span,
                format!("an `ifx` of integer constants is an `s64`, which does not fit `{name}` without a cast"),
            )
            .with_label(format!("`s64` given, `{name}` wanted"))
            .with_help(format!(
                "cast the whole expression, `cast({name}) ifx ..`, or an arm: `ifx c then cast({name}) 1 else 2`"
            )),
        ))
    }

    /// Both arms of an `ifx` must meet in one type: `ifx c then 1 else "a"` has none.
    fn ifx_branch_agreement(
        &mut self,
        (then_op, else_op): (&Operand, &Operand),
        (then_e, else_e): (&ast::Expr, &ast::Expr),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<()> {
        if matches!(
            then_op,
            Operand::Procs(_) | Operand::Void | Operand::Type(_)
        ) || matches!(
            else_op,
            Operand::Procs(_) | Operand::Void | Operand::Type(_)
        ) {
            return Ok(());
        }

        let (tt, et) = (
            Self::ifx_branch_type(then_op),
            Self::ifx_branch_type(else_op),
        );
        let number = |c: &Self, o: &Operand| {
            matches!(
                o,
                Operand::Const {
                    value: Value::Int(_) | Value::Float(_),
                    untyped: true,
                    ..
                }
            ) && !c.ty.types.is_pointer(o.ty())
        };
        let agree = match (tt, et) {
            (Some(a), Some(b)) if a != b => {
                let to = |c: &mut Self, from: TypeId, into: TypeId| {
                    c.implicit_cost(from, false, into).is_some()
                };

                to(self, a, b)
                    || to(self, b, a)
                    || self.is_text_for_c_string(then_op, b)
                    || self.is_text_for_c_string(else_op, a)
                    || expected.is_some_and(|e| to(self, a, e) && to(self, b, e))
            }
            (None, Some(b)) => !(number(self, then_op) && self.ty.types.repr(b) == TypeId::STRING),
            (Some(a), None) => !(number(self, else_op) && self.ty.types.repr(a) == TypeId::STRING),
            _ => true,
        };

        if agree {
            return Ok(());
        }

        let describe = |c: &mut Self, o: &Operand| {
            if let Some(t) = Self::ifx_branch_type(o) {
                c.ty.types.name(t).clone()
            } else {
                let d = c.settle_untyped(o.clone(), None).ty();
                format!("{} (untyped constant)", c.ty.types.name(d))
            }
        };
        let (a, b) = (describe(self, then_op), describe(self, else_op));

        Err(Box::new(
            Diagnostic::new(
                Code::BranchesIfxDifferent,
                span,
                "the branches of `ifx` have different types",
            )
            .with_note(then_e.span, format!("the `then` value is `{a}`"))
            .with_note(else_e.span, format!("the `else` value is `{b}`"))
            .with_help("give both branches one type, converting one of them with `cast(T)`"),
        ))
    }

    /// `ifx` with a constant condition: the taken branch is the value, so it stays constant,
    /// but the other branch is still checked, and the arms must still agree on a type.
    fn fold_constant_ifx(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        cond_holds: bool,
        (then_e, else_e): (&ast::Expr, &ast::Expr),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        let (taken_e, other_e) = if cond_holds {
            (then_e, else_e)
        } else {
            (else_e, then_e)
        };
        // An arm that only an expected type can type takes the other arm's type.
        let mut scratch = self.scratch_ctx(scope);
        let (taken, other);

        if expected.is_none() && takes_sibling_type(taken_e, other_e) {
            other = self.check_expr(&mut scratch, scope, other_e, None)?;
            let hint = Self::ifx_branch_type(&other);

            taken = self.check_expr(f, scope, taken_e, hint)?;
        } else {
            taken = self.check_expr(f, scope, taken_e, expected)?;
            // The other arm is checked for its type and diagnostics but emits no code. It
            // still sees the expected type, so `.ARM64` there names the target's enum.
            let hint = match Self::ifx_branch_type(&taken) {
                Some(t) if expected.is_none() && takes_sibling_type(other_e, taken_e) => Some(t),
                _ => expected,
            };

            other = self.check_expr(&mut scratch, scope, other_e, hint)?;
        }

        let (then_op, else_op) = if cond_holds {
            (&taken, &other)
        } else {
            (&other, &taken)
        };

        let counts = (ifx_value_count(then_op), ifx_value_count(else_op));

        self.note_ifx_counts(span, else_e.span, counts);

        if counts.0 == counts.1
            && let (Operand::Multi(thens), Operand::Multi(elses)) = (then_op, else_op)
        {
            for pair in thens.iter().zip(elses) {
                self.ifx_branch_agreement(pair, (then_e, else_e), expected, span)?;
            }
        } else {
            self.ifx_branch_agreement((then_op, else_op), (then_e, else_e), expected, span)?;
            self.reject_narrowed_constant_ifx((then_op, else_op), expected, span)?;
        }

        // The arm not taken must still fit an integer target: `x: u8 = ifx true then 1 else 256`.
        if let (
            Some(e),
            Operand::Const {
                ty,
                value: value @ Value::Int(_),
                untyped: true,
                origin,
            },
        ) = (expected, &other)
            && self.ty.types.is_integer(self.ty.types.repr(e))
        {
            self.convert_const((*ty, value, true, *origin), e, other_e.span)?;
        }

        // A one-character string only becomes a byte where a string is converted directly,
        // not through `ifx`.
        if let (
            Operand::Const {
                value: Value::String(_),
                ..
            },
            Some(e),
        ) = (&taken, expected)
            && self.ty.types.is_integer(self.ty.types.repr(e))
        {
            let (ty, val) = self.rvalue(f, taken.clone(), span)?;

            self.convert(
                f,
                Operand::Value {
                    ty,
                    val,
                },
                e,
                Site::opaque(span),
            )?;
        }

        // With no type to take, the result is the type the two arms join to.
        if expected.is_none()
            && let Some(joined) = self.ty.join_untyped(then_op, else_op)
            && let Operand::Const {
                value, ..
            } = &taken
        {
            return Ok(Operand::Const {
                ty: joined,
                value: value.clone(),
                untyped: true,
                origin: Origin::Run,
            });
        }

        // A string constant beside a `*u8` is one too, whether or not that arm is taken.
        if expected.is_none() && self.is_text_for_c_string(&taken, other.ty()) {
            return self.convert(f, taken, other.ty(), Site::from(taken_e));
        }

        Ok(taken)
    }

    pub(super) fn check_ifx(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        (cond, is_static): (&ast::Expr, bool),
        (then_value, else_value): (Option<&ast::Expr>, Option<&ast::Expr>),
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<Operand> {
        // Without a `then`, a part of the condition is the value as well: it runs once.
        let outer = f.reused.take();

        if then_value.is_none() {
            f.reused = implicit_then_expr(cond).map(|e| (std::ptr::from_ref(e) as usize, None));
        }

        let cond_op = self.check_expr(
            f,
            scope,
            cond,
            then_value.map_or(expected, |_| Some(TypeId::BOOL)),
        )?;
        let condition = f.nodes.last();
        let reused = std::mem::replace(&mut f.reused, outer);

        self.ide_note_ifx(cond, then_value, else_value);

        // Compile-time condition: only check the taken branch.
        if let Operand::Const {
            value, ..
        } = &cond_op
            && then_value.is_some()
        {
            let taken = match value {
                Value::Bool(b) => Some(*b),
                Value::Int(i) => Some(*i != 0),
                Value::Null => Some(false),
                _ => None,
            };

            if let Some(t) = taken {
                // `#ifx` leaves the other arm out entirely: it is neither checked nor required
                // to share a type with the taken one.
                if is_static
                    && let Some(arm) = if t {
                        then_value
                    } else {
                        else_value
                    }
                {
                    return self.check_expr(f, scope, arm, expected);
                }

                if let (Some(then_e), Some(else_e)) = (then_value, else_value) {
                    return self.fold_constant_ifx(f, scope, t, (then_e, else_e), expected, span);
                }

                if t {
                    return self.check_expr(f, scope, then_value.unwrap(), expected);
                } else if let Some(else_value) = else_value {
                    return self.check_expr(f, scope, else_value, expected);
                }
                // A false condition without else still needs the then type.
                // Lower it into the untaken block below, so discovering that
                // type does not execute the arm's effects.
            }
        }

        let cond_op = self.settle_untyped(cond_op, None);
        let (cty, cv) = self.rvalue(f, cond_op, span)?;
        let c = self.test_operand(f, condition, cty, cv, span)?;
        let then_block = f.b.new_block();
        let else_block = f.b.new_block();
        let done = f.b.new_block();

        f.lifetime_branch(c, span, then_block, else_block);
        f.b.branch(c, then_block, else_block);
        f.b.switch_to(then_block);
        let implicit_then = match then_value {
            None => implicit_then_expr(cond),
            Some(_) => None,
        };
        // A then-value that only an expected type can type (`.B`, `.{}`, `.[1, 2]`) takes the
        // else-value's type, so the else-value is checked first.
        let mut early_else = None;
        let mut then_hint = expected;

        if expected.is_none()
            && let (Some(then_e), Some(else_e)) = (then_value, else_value)
            && takes_sibling_type(then_e, else_e)
        {
            f.b.switch_to(else_block);
            let op = self.check_expr(f, scope, else_e, None)?;

            then_hint = Self::ifx_branch_type(&op);
            early_else = Some(op);
            f.b.switch_to(then_block);
        }

        let outer = std::mem::replace(&mut f.reused, reused);
        let then_op = match (then_value, implicit_then) {
            (Some(e), _) | (None, Some(e)) => self.check_expr(f, scope, e, then_hint)?,
            (None, None) => Operand::Value {
                ty: cty,
                val: cv,
            },
        };

        f.reused = outer;
        // The type the else-value is checked against comes from the then-value.
        let hint = match &then_op {
            Operand::Multi(_) => expected,
            op => {
                let facts = self.ifx_then_facts(op, expected, span)?;

                facts.result.or(facts.expected)
            }
        };
        let then_end = f.b.current;

        f.b.switch_to(else_block);
        let else_op = match (early_else, else_value) {
            (Some(op), _) => Some(op),
            (None, Some(e)) => Some(self.check_expr(f, scope, e, hint)?),
            (None, None) => None,
        };

        // Branches that are calls with several results give one value per result. Branches
        // that give different numbers of values are one value: the first of each.
        let mut thens = ifx_values(then_op);
        let mut elses = else_op.map(ifx_values);

        if let Some(else_value) = else_value
            && let Some(elses) = &mut elses
        {
            let counts = (thens.len(), elses.len());

            self.note_ifx_counts(span, else_value.span, counts);

            if counts.0 != counts.1 {
                thens.truncate(1);
                elses.truncate(1);
            }
        }

        let else_end = f.b.current;
        let mut joins = Vec::with_capacity(thens.len());
        let mut elses = elses.map(Vec::into_iter);

        for then_op in thens {
            let else_op = elses.as_mut().and_then(Iterator::next);

            if let (Some(then_e), Some(else_e), Some(else_op)) = (then_value, else_value, &else_op)
            {
                self.ifx_branch_agreement((&then_op, else_op), (then_e, else_e), expected, span)?;
                self.reject_narrowed_constant_ifx((&then_op, else_op), expected, span)?;
            }

            let ty = self.ifx_join_type(&then_op, else_op.as_ref(), expected, span)?;

            joins.push((then_op, else_op, ty));
        }

        if let [(_, _, TypeId::VOID)] = joins[..] {
            // A discarded conditional can join void arms. Their effects are
            // already emitted in their own blocks; there is no result storage
            // to load. Conversion still rejects an incompatible value arm.
            let (then_op, else_op, ty) = joins.remove(0);

            if let Some(else_op) = else_op {
                self.convert(f, else_op, ty, Site::opaque(span))?;
            }

            f.b.jump(done);
            f.b.switch_to(then_end);
            self.convert(f, then_op, ty, Site::opaque(span))?;
            f.b.jump(done);
            f.b.switch_to(done);

            return Ok(Operand::Void);
        }

        // Result slots must be allocated before both branches use them; slots are function-wide.
        let mut results = Vec::with_capacity(joins.len());

        f.b.switch_to(else_end);

        for (then_op, else_op, ty) in joins {
            let size = self.size_of(ty, span)?;
            let align = self.align_of(ty, span)?;
            let slot = f.b.slot(size.max(1), align);
            let addr = f.b.slot_addr(slot);
            let mut callable_parameters = None;

            match (else_op, else_value) {
                (Some(else_op), Some(else_value)) => {
                    let else_converted = self.convert(f, else_op, ty, else_value)?;

                    // Runtime selection changes the callee, not its lexical call
                    // header: inference retains the else arm's names/defaults.
                    callable_parameters = self.callable_operand_parameters(&else_converted)?;
                    let (_, ev) = self.rvalue(f, else_converted, span)?;

                    self.store_value(f, ty, addr, ev, span)?;
                }
                _ => self.init_default(f, ty, addr, span)?,
            }

            results.push((then_op, ty, slot, callable_parameters));
        }

        f.b.jump(done);
        f.b.switch_to(then_end);
        // A then-value written out is the site, so a constant in it records the type it took.
        let then_site = then_value.map_or_else(|| Site::opaque(span), Site::from);
        let mut slots = Vec::with_capacity(results.len());

        for (then_op, ty, slot, callable_parameters) in results {
            let then_converted = self.convert(f, then_op, ty, then_site)?;
            let (_, tv) = self.rvalue(f, then_converted, span)?;
            let addr = f.b.slot_addr(slot);

            self.store_value(f, ty, addr, tv, span)?;
            slots.push((ty, slot, callable_parameters));
        }

        f.b.jump(done);
        f.b.switch_to(done);
        let mut values: Vec<Operand> = slots
            .into_iter()
            .map(|(ty, slot, callable_parameters)| {
                let addr = f.b.slot_addr(slot);
                let val = match self.ir_ty(ty) {
                    Some(t) => f.b.load(t, addr),
                    None => addr,
                };

                Operand::Value {
                    ty,
                    val,
                }
                .with_callable(callable_parameters)
            })
            .collect();

        Ok(if values.len() == 1 {
            values.remove(0)
        } else {
            Operand::Multi(values)
        })
    }

    /// Remember, or forget, that the branches of the `ifx` at `span` give different numbers of
    /// values.
    fn note_ifx_counts(&mut self, span: Span, branch: Span, (then, or_else): (usize, usize)) {
        if then == or_else {
            self.pr.ifx_mismatches.remove(&span);
        } else {
            self.pr.ifx_mismatches.insert(span, (branch, then, or_else));
        }
    }

    /// Several values are wanted from `value`: it must not be an `ifx` whose branches give
    /// different numbers of them.
    pub(in crate::sema) fn check_ifx_value_counts(&mut self, value: Span) -> Result<()> {
        let Some(&(branch, then, or_else)) = self.pr.ifx_mismatches.get(&value) else {
            return Ok(());
        };
        let values = |n: usize| {
            format!(
                "{n} value{}",
                if n == 1 {
                    ""
                } else {
                    "s"
                }
            )
        };

        Err(Box::new(
            Diagnostic::new(
                Code::BranchesIfxDifferent,
                branch,
                format!(
                    "the `then` branch of this `ifx` gives {} and the `else` branch gives {}",
                    values(then),
                    values(or_else)
                ),
            )
            .with_help("give both branches the same number of values"),
        ))
    }

    /// What the then-value of an `ifx` says about the result's type.
    fn ifx_then_facts(
        &mut self,
        then_op: &Operand,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<ThenFacts> {
        let ty = match then_op {
            Operand::Const {
                untyped: true, ..
            } => None,
            // An overload set takes the expected procedure type (picked by `convert`), or the
            // else-value's.
            Operand::Procs(p) if p.len() > 1 || expected.is_some() => None,
            Operand::Procs(p) => Some(self.proc_type(p[0], span)?),
            other => Some(other.ty()),
        };
        // A numeric then-value widens to an expected numeric type, so the else-value may be
        // wider (`ifx c then small_u8 else big_s32` into an `s32`).
        let widen = match (ty, expected) {
            (Some(t), Some(e)) if t != e && self.is_number_type(t) && self.is_number_type(e) => {
                self.implicit_cost(t, false, e).map(|_| e)
            }
            _ => None,
        };
        // An untyped constant that cannot become the expected type leaves the result to the other
        // arm: `v * (ifx c then 0.9 else 1.0)` is a number, not the vector `v` is.
        let expected = match (then_op, expected) {
            (
                Operand::Const {
                    untyped: true, ..
                },
                Some(e),
            ) if self.implicit_cost(then_op.ty(), true, e).is_none() => None,
            _ => expected,
        };

        Ok(ThenFacts {
            ty,
            widen,
            expected,
            result: widen.or(ty).or(expected),
        })
    }

    fn is_number_type(&self, t: TypeId) -> bool {
        let r = self.ty.types.repr(t);

        self.ty.types.is_integer(r) || self.ty.types.is_float(r)
    }

    /// The type one value of an `ifx` has, from what each branch gives it.
    fn ifx_join_type(
        &mut self,
        then_op: &Operand,
        else_op: Option<&Operand>,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<TypeId> {
        let ThenFacts {
            ty: then_ty,
            widen,
            expected: expected_for_arms,
            result: result_ty,
        } = self.ifx_then_facts(then_op, expected, span)?;

        // A wider target widens the result only when the else-value needs it: arms of one type
        // keep it, so `(ifx c then a else b) * a` with `s8` arms multiplies in `s8`.
        let result_ty = match (widen, then_ty, else_op) {
            (Some(_), Some(t), Some(op)) if self.ifx_arm_has_type(op, t) => Some(t),
            _ => result_ty,
        };

        // Without a target type, a narrower numeric then-value widens to the else-value's
        // type (`ifx hit then entry.score_s16 else evaluate()` is an `s64`).
        let else_wider = match (then_ty, expected, else_op) {
            (Some(t), None, Some(op))
                if self.is_number_type(t)
                    && !matches!(
                        op,
                        Operand::Const {
                            untyped: true,
                            ..
                        }
                    )
                    && self.is_number_type(op.ty())
                    && op.ty() != t
                    && self.implicit_cost(op.ty(), false, t).is_none()
                    && self.implicit_cost(t, false, op.ty()).is_some() =>
            {
                Some(op.ty())
            }
            _ => None,
        };
        // A string constant takes the `*u8` of the other branch.
        let c_string = else_op
            .filter(|op| self.is_text_for_c_string(then_op, op.ty()))
            .map(Operand::ty);
        let overflow = match else_op {
            Some(op) if expected.is_none() => self.ifx_overflow_widening((then_op, op)),
            _ => None,
        };
        // Two constants of which one `#run` computed join as they do in a binary operator.
        let joined = match else_op {
            Some(op) if expected.is_none() => self.ty.join_untyped(then_op, op),
            _ => None,
        };

        Ok(
            match (
                joined
                    .or(overflow)
                    .or(else_wider)
                    .or(c_string)
                    .or(result_ty),
                else_op,
            ) {
                (Some(t), _) => t,
                (None, Some(Operand::Procs(p))) if p.len() == 1 => self.proc_type(p[0], span)?,
                // Untyped float constants in both arms with no type to take (none expected, or one they cannot become) are `float32`, as a
                // variable declared from the result is, when `float32` holds them.
                (None, Some(op))
                    if expected_for_arms.is_none()
                        && [then_op, op].into_iter().all(|o| {
                            matches!(
                                o,
                                Operand::Const {
                                    value: Value::Float(x),
                                    untyped: true,
                                    ..
                                } if x.precision() != crate::lexer::FloatLiteralPrecision::Float64
                                    && crate::sema::convert::float32_holds(x.value())
                            )
                        }) =>
                {
                    TypeId::F32
                }
                (None, Some(op)) => self.settle_untyped(op.clone(), None).ty(),
                // `ifx c then 5`: an untyped then-value takes its default type.
                (None, None) => self.settle_untyped(then_op.clone(), None).ty(),
            },
        )
    }
}

/// How many values a branch of an `ifx` gives.
fn ifx_value_count(op: &Operand) -> usize {
    match op {
        Operand::Multi(values) => values.len(),
        _ => 1,
    }
}

fn ifx_values(op: Operand) -> Vec<Operand> {
    match op {
        Operand::Multi(values) => values,
        other => vec![other],
    }
}

/// See [`Compiler::ifx_then_facts`].
struct ThenFacts {
    /// The then-value's own type, if it has one.
    ty: Option<TypeId>,
    /// The expected type, when the then-value widens to it.
    widen: Option<TypeId>,
    /// The expected type, unless the then-value is a constant that cannot become it.
    expected: Option<TypeId>,
    /// The result type as far as the then-value decides it.
    result: Option<TypeId>,
}
