//! `while`, `for`, `break`/`continue`/`remove` and for-expansion.
use super::loop_bodies;
use crate::ast::ExprKind as E;
use crate::diagnostics::{BoolRole, Code, Data};
use crate::ir::{CmpOp, Ty};
use crate::sema::calls::{CallArg, among};
use crate::sema::lower::{FnCtx, ForBody, Immutable, LoopFrame, LoopRemove, Operand, Origin};
use crate::sema::scope::{EntityKind, Resolved};
use crate::sema::{
    Arc, Compiler, Diagnostic, PreludeType, ProcId, Result, ScopeId, Span, Sym, TypeId, Value, ast,
    err, ir, procs,
};
use crate::source::{Applicability, Suggestion};
use crate::types::{ArrayKind, TypeKind};

/// What the two forms of a `for` loop share once its names and scope are set up.
#[derive(Clone, Copy)]
struct ForLoop<'a> {
    for_: &'a ast::For,
    span: Span,
    loop_scope: ScopeId,
    depth: u32,
    it_name: Sym,
    index_name: Sym,
}

impl Compiler {
    /// Attribute a `for` loop's stepping code to the loop's own line. The step block follows the
    /// body in the output, so without its own marker it would report the body's last statement
    /// and a breakpoint on that statement would stop on the step instead of before the statement.
    fn mark_loop_step(&mut self, f: &mut FnCtx, scope: ScopeId, span: Span) {
        if (span.file == f.file || self.debugs_virtual(span.file) || self.debugs_macro_body(f))
            && !f.b.is_terminated()
        {
            let (line, col) = self.src.sources.get(span.file).line_col(span.start);
            let debug_scope = self.debug_scope(f, scope, line, col);

            f.b.loc(span.file.0, line, col, debug_scope);
        }
    }

    pub(super) fn check_while(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        while_: &ast::WhileStmt,
    ) -> Result<()> {
        let ast::WhileStmt {
            label,
            bind_label,
            backtick_label,
            cond,
            body,
        } = while_;
        let head = f.b.new_block();
        let body_block = f.b.new_block();
        let exit = f.b.new_block();

        f.b.jump(head);
        f.b.switch_to(head);
        let (scope, c) = match label.filter(|_| *bind_label) {
            Some(name) => {
                // `while s := next()`: the value is a local of the loop, besides being its label.
                let op = self.check_expr(f, scope, cond, Some(TypeId::BOOL))?;
                let op = self.settle_untyped(op, None);
                let (ty, v) = self.rvalue(f, op, cond.span)?;
                let size = self.size_of(ty, cond.span)?;
                let align = self.align_of(ty, cond.span)?;
                let addr = f.b.alloca(size.max(1), align);

                self.store_value(f, ty, addr, v, cond.span)?;
                let inner = self.new_block_scope(scope, cond.span.to(body.span));
                let depth = self.scope(inner).proc_depth;

                self.declare_loop_var(
                    f,
                    inner,
                    *backtick_label,
                    (
                        name.name,
                        EntityKind::Local {
                            ty,
                            addr,
                            depth,
                        },
                    ),
                    (name.span, Some(name.span)),
                );
                (inner, self.truthy(f, ty, v, cond.span)?)
            }
            None => (scope, self.check_condition(f, scope, cond)?),
        };

        // `while true` only ends through `break`, which the missing-return warning relies on.
        if matches!(cond.kind, ast::ExprKind::Bool(true)) {
            f.b.jump(body_block);
        } else {
            f.lifetime_branch(c, cond.span, body_block, exit);
            f.b.branch(c, body_block, exit);
        }

        f.b.switch_to(body_block);
        let defer_depth = f.mark_defers(None);

        f.loops.push(LoopFrame {
            label: label.map(|l| l.name),
            break_block: exit,
            continue_block: head,
            defer_depth,
            remove: LoopRemove::Unsupported(
                "remove needs a for loop over an array, not a while loop".into(),
            ),
        });
        let result = self.check_scoped(f, scope, body);

        f.loops.pop();
        result?;
        f.b.jump(head);
        f.b.switch_to(exit);
        Ok(())
    }

    pub(super) fn check_break(
        &mut self,
        f: &mut FnCtx,
        label: Option<Sym>,
        is_break: bool,
        span: Span,
    ) -> Result<()> {
        let frame = match label {
            Some(l) => f.loops.iter().rev().find(|lp| lp.label == Some(l)).cloned(),
            None => f.loops.last().cloned(),
        };
        let Some(frame) = frame else {
            let what = if is_break {
                "break"
            } else {
                "continue"
            };

            return match label {
                Some(l) => err(
                    Code::NoEnclosingLoop,
                    span,
                    format!("{what}: no enclosing loop named `{l}`"),
                ),
                None => err(Code::OutsideLoop, span, format!("{what} outside of a loop")),
            };
        };

        self.emit_defers(f, frame.defer_depth.position(), span)?;
        f.b.jump(if is_break {
            frame.break_block
        } else {
            frame.continue_block
        });
        Ok(())
    }

    pub(super) fn check_remove(
        &mut self,
        f: &mut FnCtx,
        label: Option<Sym>,
        span: Span,
    ) -> Result<()> {
        let frame = match label {
            Some(l) => f.loops.iter().rev().find(|lp| lp.label == Some(l)).cloned(),
            None => f.loops.last().cloned(),
        };
        let Some(frame) = frame else {
            return match label {
                Some(l) => err(
                    Code::RemoveNoEnclosing,
                    span,
                    format!("remove: no enclosing loop named `{l}`"),
                ),
                None => err(
                    Code::RemoveOutsideLoop,
                    span,
                    "remove outside of a for loop",
                ),
            };
        };
        let (addr, index_slot, elem, reverse, kind) = match frame.remove {
            LoopRemove::Array(addr, index_slot, elem, reverse, kind) => {
                (addr, index_slot, elem, reverse, kind)
            }
            LoopRemove::Unsupported(message) => return err(Code::RemoveUnsupported, span, message),
        };
        // array[it_index] = array[count-1]; count -= 1; it_index -= 1 (going forward: the
        // moved element is visited next; a reverse loop has already seen it).
        let count = f.b.load(Ty::I64, addr);
        let dp = self.array_data_at(f, addr, kind);
        let data = f.b.load(Ty::Ptr, dp);
        let size = self.size_of(elem, span)?;
        let s = f.b.iconst(Ty::I64, size);
        let one = f.b.iconst(Ty::I64, 1);
        let last = f.b.bin(ir::BinOp::Sub, Ty::I64, count, one);
        let idx = f.b.load(Ty::I64, index_slot);
        let off_i = f.b.bin(ir::BinOp::Mul, Ty::I64, idx, s);
        let off_l = f.b.bin(ir::BinOp::Mul, Ty::I64, last, s);
        let dst = f.b.ptr_add(data, off_i);
        let src = f.b.ptr_add(data, off_l);

        f.b.copy(dst, src, size);
        f.b.store(Ty::I64, addr, last);

        if !reverse {
            let idx2 = f.b.bin(ir::BinOp::Sub, Ty::I64, idx, one);

            f.b.store(Ty::I64, index_slot, idx2);
        }

        Ok(())
    }

    /// Declare a loop's iterator and index. Inside a macro, each name written with a backtick
    /// (``for value, `it_index``) is also declared in the scope that called the macro, where the
    /// inserted loop body can see it.
    fn declare_loop_vars(
        &mut self,
        f: &mut FnCtx,
        loop_scope: ScopeId,
        backticks: [bool; 2],
        vars: [(Sym, EntityKind); 2],
        for_: &ast::For,
        span: Span,
    ) {
        let written = [for_.it.map(|i| i.span), for_.index.map(|i| i.span)];
        let first = vars[0].0;

        for (i, var) in vars.into_iter().enumerate() {
            // `for it_index: 0..n`: the named value hides the default index.
            if i == 1 && var.0 == first {
                continue;
            }

            self.declare_loop_var(f, loop_scope, backticks[i], var, (span, written[i]));
        }
    }

    /// Publish the same local storage to an expansion caller for a backtick loop name.
    fn declare_loop_var(
        &mut self,
        f: &mut FnCtx,
        loop_scope: ScopeId,
        backtick: bool,
        (name, kind): (Sym, EntityKind),
        (span, written): (Span, Option<Span>),
    ) {
        // The entity's span is the whole loop; the editor's declaration is the name, where the
        // loop writes it, and none for the `it` and `it_index` it declares unwritten.
        if backtick
            && let Some((caller, call)) = f.macros.last().map(|m| (m.caller_scope, m.call))
            && caller != loop_scope
        {
            let id = self.new_entity(caller, name, span, kind.clone(), false);

            self.ns.macro_declared.insert(id, call);
            self.ide_note_entity_at(id, written);
        }

        self.debug_local_kind(f, loop_scope, name, span, &kind);
        let id = self.new_entity(loop_scope, name, span, kind, false);

        self.ide_note_entity_at(id, written);
    }

    pub(super) fn check_for(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        for_: &ast::For,
        span: Span,
    ) -> Result<()> {
        // `for *=cond` / `for <=cond`: by pointer / in reverse when the constant holds.
        if for_.pointer_if.is_some() || for_.reverse_if.is_some() {
            let mut resolved = for_.clone();

            if let Some(cond) = resolved.pointer_if.take() {
                resolved.by_pointer |= self.eval_static_condition(scope, &cond)?;
            }

            if let Some(cond) = resolved.reverse_if.take() {
                resolved.reverse |= self.eval_static_condition(scope, &cond)?;
            }

            return self.check_for(f, scope, &resolved, span);
        }

        let flagged = crate::parser::check_bits(&for_.flags);

        if flagged.adds_to(f.checks_off) {
            let saved = f.checks_off;

            f.checks_off = saved.with(flagged);
            let result = self.check_for(f, scope, for_, span);

            f.checks_off = saved;

            return result;
        }

        let it_name = for_.it.map_or_else(|| Sym::intern("it"), |i| i.name);
        let index_name = for_
            .index
            .map_or_else(|| Sym::intern("it_index"), |i| i.name);

        if let Some(index) = for_.index
            && index.name == it_name
        {
            return err(
                Code::LoopsValueIndex,
                index.span,
                format!("the loop's value and index are both named `{it_name}`"),
            );
        }

        let (lo, hi, collection) = match &for_.over {
            ast::ForOver::Range(a, b) => (Some(a), Some(b), None),
            ast::ForOver::Collection(c) => (None, None, Some(c)),
        };
        let loop_scope = self.new_block_scope(scope, span);
        let depth = self.scope(loop_scope).proc_depth;
        let lp = ForLoop {
            for_,
            span,
            loop_scope,
            depth,
            it_name,
            index_name,
        };

        match (lo, hi, collection) {
            (Some(a), Some(b), _) => self.check_for_range(f, scope, &lp, a, b),
            (_, _, Some(c)) => self.check_for_collection(f, scope, &lp, c),
            _ => unreachable!("a `for` iterates a range or a collection"),
        }
    }

    /// `for a..b`: an inclusive integer range.
    fn check_for_range(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lp: &ForLoop,
        a: &ast::Expr,
        b: &ast::Expr,
    ) -> Result<()> {
        let ForLoop {
            for_,
            span,
            loop_scope,
            depth,
            it_name,
            index_name,
        } = *lp;
        // Integer range, inclusive.
        let av = self.check_expr(f, scope, a, None)?;
        let bv = self.check_expr(f, scope, b, None)?;
        let untyped = |o: &Operand| {
            matches!(
                o,
                Operand::Const {
                    untyped: true,
                    ..
                }
            )
        };
        let ty = match (&av, &bv) {
            // An end without a type takes the other's.
            (lo, hi) if untyped(lo) && untyped(hi) => TypeId::S64,
            (lo, hi) if untyped(lo) => hi.ty(),
            (lo, hi) if untyped(hi) && !hi.has_own_type() => lo.ty(),
            // `for a..b` with `a: u32` and `b: s64` counts in the type both fit into.
            (lo, hi)
                if lo.ty() != hi.ty()
                    && self.ty.types.is_integer(lo.ty())
                    && self.ty.types.is_integer(hi.ty())
                    && self.implicit_cost(lo.ty(), false, hi.ty()).is_some() =>
            {
                hi.ty()
            }
            (other, _) => other.ty(),
        };
        let ty = if self.ty.types.is_integer(ty) {
            ty
        } else {
            TypeId::S64
        };
        let av = self.convert(f, av, ty, a)?;
        let bv = self.convert(f, bv, ty, b)?;
        let (_, start) = self.rvalue(f, av, a.span)?;
        let (_, end) = self.rvalue(f, bv, b.span)?;
        let t = self.ir_ty(ty).unwrap();
        let signed = self.ty.types.int_info(ty).is_some_and(|i| i.1);
        let it = f.b.alloca(
            t.size(&self.options.layout()),
            t.size(&self.options.layout()),
        );
        let idx = f.b.alloca(8, 8);

        f.b.store(
            t,
            it,
            if for_.reverse {
                end
            } else {
                start
            },
        );
        let zero = f.b.iconst(Ty::I64, 0);

        f.b.store(Ty::I64, idx, zero);
        let head = f.b.new_block();
        let body_block = f.b.new_block();
        let step = f.b.new_block();
        let exit = f.b.new_block();

        f.b.jump(head);
        f.b.switch_to(head);
        let cur = f.b.load(t, it);
        let op = match (for_.reverse, signed) {
            (false, true) => CmpOp::SLe,
            (false, false) => CmpOp::ULe,
            (true, true) => CmpOp::SGe,
            (true, false) => CmpOp::UGe,
        };
        let c = f.b.cmp(
            op,
            t,
            cur,
            if for_.reverse {
                start
            } else {
                end
            },
        );

        f.lifetime_branch(c, a.span.to(b.span), body_block, exit);
        f.b.branch(c, body_block, exit);
        f.b.switch_to(body_block);
        let names = [it_name, index_name];

        self.declare_loop_vars(
            f,
            loop_scope,
            for_.backticks,
            [
                (
                    names[0],
                    EntityKind::Local {
                        ty,
                        addr: it,
                        depth,
                    },
                ),
                (
                    names[1],
                    EntityKind::Local {
                        ty: TypeId::S64,
                        addr: idx,
                        depth,
                    },
                ),
            ],
            for_,
            span,
        );
        self.ide_note_loop_hints(for_.name_spans(), a.span, [Some(ty), Some(TypeId::S64)]);
        let defer_depth = f.mark_defers(Some(loop_scope));

        f.loops.push(LoopFrame {
            label: Some(it_name),
            break_block: exit,
            continue_block: step,
            defer_depth,
            remove: LoopRemove::Unsupported(
                "remove needs a for loop over an array, not a range of numbers".into(),
            ),
        });
        let result = self.check_scoped(f, loop_scope, &for_.body);

        f.loops.pop();
        result?;
        f.b.jump(step);
        f.b.switch_to(step);
        self.mark_loop_step(f, scope, lp.span);
        // Stop at (or past, if the body moved `it`) the bound, before stepping could wrap.
        // Otherwise the next value is still in range, so the step goes straight back to the
        // body and only the first iteration runs the test in `head`.
        let cur = f.b.load(t, it);
        let past = match (for_.reverse, signed) {
            (false, true) => CmpOp::SGe,
            (false, false) => CmpOp::UGe,
            (true, true) => CmpOp::SLe,
            (true, false) => CmpOp::ULe,
        };
        let at_end = f.b.cmp(
            past,
            t,
            cur,
            if for_.reverse {
                start
            } else {
                end
            },
        );
        let advance = f.b.new_block();

        f.lifetime_branch(at_end, a.span.to(b.span), exit, advance);
        f.b.branch(at_end, exit, advance);
        f.b.switch_to(advance);
        let one = f.b.iconst(t, 1);
        let next = f.b.bin(
            if for_.reverse {
                ir::BinOp::Sub
            } else {
                ir::BinOp::Add
            },
            t,
            cur,
            one,
        );

        f.b.store(t, it, next);
        let i = f.b.load(Ty::I64, idx);
        let one64 = f.b.iconst(Ty::I64, 1);
        let i2 = f.b.bin(ir::BinOp::Add, Ty::I64, i, one64);

        f.b.store(Ty::I64, idx, i2);
        f.b.jump(body_block);
        f.b.switch_to(exit);
        Ok(())
    }

    /// Whether a `for_expansion :: (x: *T, ...)` iterates a struct value through its address:
    /// true unless an overload takes this very type by value (overloads for other types in
    /// the same set do not count). A collection with an address, such as a variable or a member, takes
    /// the pointer overload even then; a value without one takes the by-value overload.
    fn for_expansion_wants_pointer(
        &mut self,
        procs: &[ProcId],
        cty: TypeId,
        addressable: bool,
    ) -> bool {
        let mut by_value = false;
        let mut by_pointer = false;

        for &p in procs {
            match self.first_param_takes(p, cty) {
                Some((true, _)) => by_pointer = true,
                Some((false, takes_it)) => by_value |= takes_it,
                None => {}
            }
        }

        by_pointer && (!by_value || addressable)
    }

    /// Whether some overload in `procs` takes `cty` as its first parameter, by value or
    /// through a pointer.
    fn for_expansion_takes(&mut self, procs: &[ProcId], cty: TypeId) -> bool {
        procs.iter().any(|&p| {
            self.first_param_takes(p, cty)
                .is_none_or(|(_, takes)| takes)
        })
    }

    /// `p`'s first parameter as (is a pointer, accepts `cty`): a pointer parameter `*T` accepts
    /// `cty` when `T` does. None when the parameter has no written type, which may take anything.
    fn first_param_takes(&mut self, p: ProcId, cty: TypeId) -> Option<(bool, bool)> {
        let t = self
            .proc(p)
            .lit
            .header
            .params
            .first()
            .and_then(|q| q.ty.clone())?;
        let (pointer, t) = match &t.kind {
            E::Unary(ast::UnOp::Star, inner) => (true, (**inner).clone()),
            _ => (false, t),
        };
        let home = self.proc(p).scope;
        let poly = procs::has_poly(&t) || self.mentions_poly_struct(home, &t).unwrap_or(false);
        let takes_one = |this: &mut Self, ty: TypeId| {
            if poly {
                // A polymorphic pattern counts only when it matches this very type.
                this.match_pattern(&t, ty, &mut Vec::new(), home).is_ok()
            } else {
                this.eval_type(home, &t).ok() == Some(ty)
            }
        };
        // A collection held through a pointer is iterated as its pointee.
        let takes = takes_one(self, cty)
            || self
                .ty
                .types
                .pointee(cty)
                .is_some_and(|inner| takes_one(self, inner));

        Some((pointer, takes))
    }

    /// Select the iterator's address or its per-iteration scalar copy.
    fn collection_iteration_value(
        &mut self,
        f: &mut FnCtx,
        elem: TypeId,
        elem_addr: ir::Val,
        (by_pointer, in_place): (bool, bool),
        region: (ir::Val, TypeId),
        span: Span,
    ) -> Result<(TypeId, ir::Val)> {
        let (caddr, cty) = region;

        Ok(if by_pointer {
            if let Some(record) = &mut f.lifetimes {
                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::Borrow {
                        value: elem_addr,
                        region: caddr,
                        region_ty: cty,
                        span,
                    },
                );
            }

            let pt = self.ty.types.pointer(elem);
            (pt, self.spill(f, pt, elem_addr, span)?)
        } else if self.is_memory_type(elem) && in_place {
            // Nothing in the body can write the array, so `it` can name the element itself: no
            // copy, and `*it` is the element's address. Nothing can be written through `it`.
            f.immutable.push((elem_addr, Immutable::Iterator));
            (elem, elem_addr)
        } else if self.is_memory_type(elem) {
            // The body might grow or overwrite the array, so `it` is its own copy of the element.
            let size = self.size_of(elem, span)?;
            let align = self.align_of(elem, span)?;
            let copy = f.b.alloca(size.max(1), align);

            f.b.copy(copy, elem_addr, size);
            f.immutable.push((copy, Immutable::Iterator));
            (elem, copy)
        } else {
            // A scalar element is copied into `it`, which then outlives a `remove`.
            let (_, value) = self.rvalue(
                f,
                Operand::Place {
                    ty: elem,
                    addr: elem_addr,
                },
                span,
            )?;
            (elem, self.spill(f, elem, value, span)?)
        })
    }

    /// `for x: collection`: an array, a view, or a struct with a `for_expansion`.
    fn check_for_collection(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lp: &ForLoop,
        c: &ast::Expr,
    ) -> Result<()> {
        let ForLoop {
            for_,
            span,
            it_name,
            index_name,
            ..
        } = *lp;

        // `for iterate(x)`: a call to a for_expansion-shaped macro (body: Code second).
        if for_.iterator.is_none()
            && let ast::ExprKind::Call {
                callee,
                args,
                ..
            } = &c.kind
            && let Ok(Operand::Procs(procs)) = self.check_expr_no_emit(scope, callee)
            && !procs.is_empty()
            && procs.iter().all(|&p| self.proc_takes_for_body(p))
        {
            let leading = self.precheck_args(f, scope, args)?;

            return self.check_for_expansion(
                f,
                scope,
                for_,
                (procs, leading),
                (it_name, index_name),
                (span, c.span),
            );
        }

        let iterated = c.span;
        let op = self.check_expr(f, scope, c, None)?;
        let cty = op.ty();
        let target = self.ty.types.pointee(cty).unwrap_or(cty);
        // A sketch's stand-in iterates like an array of stand-ins.
        let stand_in_elem = (for_.iterator.is_none() && self.is_stand_in(cty))
            .then(|| self.ide_stand_in_member(target, Sym::intern("[]"), c.span));
        let is_struct = stand_in_elem.is_none()
            && matches!(
                self.ty.types.kind(self.ty.types.repr_struct(target)),
                TypeKind::Struct(_)
            );

        if for_.iterator.is_some() || is_struct {
            let procs = self.for_expansion_procs(scope, for_, &op, span)?;
            let wants_pointer =
                self.for_expansion_wants_pointer(&procs, cty, matches!(op, Operand::Place { .. }));
            let op = if wants_pointer && !self.ty.types.is_pointer(cty) {
                let (_, addr) = self.storage_address(f, op, span)?;

                Operand::Value {
                    ty: self.ty.types.pointer(cty),
                    val: addr,
                }
            } else {
                op
            };
            let leading = vec![CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(op),
                span,
                scope,
            }];

            return self.expand_struct_for(
                f,
                (scope, for_),
                (procs, leading),
                (it_name, index_name),
                (cty, (span, iterated)),
            );
        }

        self.check_for_array(f, scope, lp, c, (op, cty, stand_in_elem))
    }

    /// `for x: array`, view or string: loop over its elements by index. `stand_in_elem` is the
    /// element of a sketch's stand-in, which iterates like a view.
    fn check_for_array(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lp: &ForLoop,
        c: &ast::Expr,
        (op, cty, stand_in_elem): (Operand, TypeId, Option<TypeId>),
    ) -> Result<()> {
        let condition_span = c.span;
        let it_name = lp.for_.it.map_or_else(|| Sym::intern("it"), |i| i.name);
        let in_place = loop_bodies::names_element_in_place(&lp.for_.body, c, it_name);
        let ForLoop {
            for_,
            span,
            loop_scope,
            depth,
            it_name,
            index_name,
        } = *lp;
        let iterated = c.span;

        let (elem, fixed, array_kind) = match self.ty.types.kind(self.ty.types.repr(cty)).clone() {
            _ if let Some(elem) = stand_in_elem => (elem, None, ArrayKind::View),
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } => (elem, Some(n), ArrayKind::Fixed(n)),
            TypeKind::Array {
                elem,
                kind,
            } => (elem, None, kind),
            TypeKind::String => (TypeId::U8, None, ArrayKind::View),
            _ => return Err(Box::new(self.cannot_iterate(cty, c))),
        };
        let container = match op {
            p @ Operand::Place {
                ..
            } => p,
            other => {
                let (ty, addr) = self.storage_address(f, other, c.span)?;

                Operand::Place {
                    ty,
                    addr,
                }
            }
        };
        let Operand::Place {
            addr: caddr, ..
        } = container
        else {
            unreachable!()
        };
        let esize = self.size_of(elem, span)?;
        let idx = f.b.alloca(8, 8);
        let load_count = |f: &mut FnCtx| match fixed {
            Some(n) => f.b.iconst(Ty::I64, n),
            None => f.b.load(Ty::I64, caddr),
        };
        let start = if for_.reverse {
            let n = load_count(f);
            let one = f.b.iconst(Ty::I64, 1);

            f.b.bin(ir::BinOp::Sub, Ty::I64, n, one)
        } else {
            f.b.iconst(Ty::I64, 0)
        };

        f.b.store(Ty::I64, idx, start);
        let head = f.b.new_block();
        let body_block = f.b.new_block();
        let step = f.b.new_block();
        let exit = f.b.new_block();

        f.b.jump(head);
        f.b.switch_to(head);
        // The bound test, here and again after each step (so a step goes straight to the body
        // or out, without a jump back up). The count is read each time: the body may grow or
        // shrink the array.
        let in_range = |f: &mut FnCtx| {
            let i = f.b.load(Ty::I64, idx);

            if for_.reverse {
                let zero = f.b.iconst(Ty::I64, 0);
                f.b.cmp(CmpOp::SGe, Ty::I64, i, zero)
            } else {
                let n = load_count(f);
                f.b.cmp(CmpOp::SLt, Ty::I64, i, n)
            }
        };
        let c = in_range(f);

        f.lifetime_branch(c, condition_span, body_block, exit);
        f.b.branch(c, body_block, exit);
        f.b.switch_to(body_block);
        let data = if fixed.is_some() {
            caddr
        } else {
            let p = self.array_data_at(f, caddr, array_kind);
            f.b.load(Ty::Ptr, p)
        };
        let i = f.b.load(Ty::I64, idx);
        let s = f.b.iconst(Ty::I64, esize);
        let off = f.b.bin(ir::BinOp::Mul, Ty::I64, i, s);
        let elem_addr = f.b.ptr_add(data, off);

        f.lifetime_iteration(
            (caddr, cty),
            (idx, it_name, index_name),
            for_.reverse,
            iterated,
            Some((elem_addr, elem, i)),
        );
        let (it_ty, it_addr) = self.collection_iteration_value(
            f,
            elem,
            elem_addr,
            (for_.by_pointer, in_place),
            (caddr, cty),
            iterated,
        )?;

        if !for_.by_pointer
            && !self.is_memory_type(elem)
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Local {
                    place: it_addr,
                    ty: it_ty,
                    scope: loop_scope,
                    name: it_name,
                    span: iterated,
                },
            );
        }

        self.declare_loop_vars(
            f,
            loop_scope,
            for_.backticks,
            [
                (
                    it_name,
                    EntityKind::Local {
                        ty: it_ty,
                        addr: it_addr,
                        depth,
                    },
                ),
                (
                    index_name,
                    EntityKind::Local {
                        ty: TypeId::S64,
                        addr: idx,
                        depth,
                    },
                ),
            ],
            for_,
            span,
        );
        self.ide_note_loop_hints(
            for_.name_spans(),
            iterated,
            [Some(it_ty), Some(TypeId::S64)],
        );
        let remove = if fixed.is_none() {
            LoopRemove::Array(caddr, idx, elem, for_.reverse, array_kind)
        } else {
            let elem_name = self.ty.types.name(elem);

            LoopRemove::Unsupported(format!(
                "remove cannot shrink the fixed-size array `{}`; loop over a resizable array \
                 (`[..] {elem_name}`) or an array view (`[] {elem_name}`) to remove elements",
                self.ty.types.name(cty)
            ))
        };
        let defer_depth = f.mark_defers(Some(loop_scope));

        f.loops.push(LoopFrame {
            label: Some(it_name),
            break_block: exit,
            continue_block: step,
            defer_depth,
            remove,
        });
        let result = self.check_scoped(f, loop_scope, &for_.body);

        f.loops.pop();
        result?;
        f.b.jump(step);
        f.b.switch_to(step);
        f.lifetime_iteration(
            (caddr, cty),
            (idx, it_name, index_name),
            for_.reverse,
            iterated,
            None,
        );
        f.lifetime_scope_end(loop_scope, span);
        self.mark_loop_step(f, scope, lp.span);
        let i = f.b.load(Ty::I64, idx);
        let one = f.b.iconst(Ty::I64, 1);
        let next = f.b.bin(
            if for_.reverse {
                ir::BinOp::Sub
            } else {
                ir::BinOp::Add
            },
            Ty::I64,
            i,
            one,
        );

        f.b.store(Ty::I64, idx, next);
        let c = in_range(f);

        f.lifetime_branch(c, condition_span, body_block, exit);
        f.b.branch(c, body_block, exit);
        f.b.switch_to(exit);
        f.lifetime_scope_end(loop_scope, span);
        Ok(())
    }

    /// `for x: collection` over a struct: expand its `for_expansion` macro.
    /// `for_expansion` (or the `for :name` iterator) visible at the loop.
    fn for_expansion_procs(
        &mut self,
        scope: ScopeId,
        for_: &ast::For,
        collection: &Operand,
        span: Span,
    ) -> Result<Vec<ProcId>> {
        let mut procs: Vec<ProcId>;
        let macro_name = match &for_.iterator {
            // A dotted path resolves like a callee: `value.Constant`, `Module.name`, `Type.name`.
            Some(path) if !matches!(path.kind, ast::ExprKind::Ident(_)) => {
                match self.check_expr_no_emit(scope, path)? {
                    Operand::Procs(found) => procs = found,
                    _ => {
                        return err(
                            Code::NeedsNameExpansion,
                            path.span,
                            "`for :` needs the name of a `for_expansion` procedure",
                        );
                    }
                }

                if let ast::ExprKind::Member(_, last) = &path.kind {
                    self.ide_note_for_iterator(last, &procs);
                }

                path.path_string()
                    .map_or_else(|| Sym::intern("for_expansion"), |s| Sym::intern(&s))
            }
            _ => {
                let macro_name = match &for_.iterator {
                    Some(ast::Expr {
                        kind: ast::ExprKind::Ident(name),
                        ..
                    }) => *name,
                    _ => Sym::intern("for_expansion"),
                };

                procs = self.procs_named(scope, macro_name)?;

                // A visible `for_expansion` for other types only (Testing's for `*Bench`) does
                // not hide the one declared with the collection's type.
                if for_.iterator.is_none()
                    && let Some(home) = self.ty.struct_home_scope(collection.ty())
                    && !self.for_expansion_takes(&procs, collection.ty())
                {
                    let found = self.procs_named(home, macro_name)?;

                    if !found.is_empty() {
                        self.reject_lenient_for_expansion(scope, span, collection.ty(), home);
                        procs = found;
                    }
                }

                if let Some(ast::Expr {
                    kind: ast::ExprKind::Ident(name),
                    span,
                    ..
                }) = &for_.iterator
                {
                    let ident = ast::Ident {
                        name: *name,
                        span: *span,
                    };

                    self.ide_note_for_iterator(&ident, &procs);
                }

                macro_name
            }
        };

        if procs.is_empty() {
            let ty = self.ty.types.name(collection.ty());
            return Err(Box::new(no_visible_iterating(macro_name, &ty, span)));
        }

        Ok(procs)
    }

    /// `for x` over a struct through `procs`. When the call fails because every visible
    /// `for_expansion` takes another type, the error says none is visible for this one.
    fn expand_struct_for(
        &mut self,
        f: &mut FnCtx,
        (scope, for_): (ScopeId, &ast::For),
        (procs, leading): (Vec<ProcId>, Vec<CallArg>),
        names: (Sym, Sym),
        (cty, (span, iterated)): (TypeId, (Span, Span)),
    ) -> Result<()> {
        let candidates = procs.clone();

        match self.check_for_expansion(f, scope, for_, (procs, leading), names, (span, iterated)) {
            Err(e)
                if e.code == Code::CallMismatch
                    && for_.iterator.is_none()
                    && !self.for_expansion_takes(&candidates, cty) =>
            {
                Err(Box::new(self.no_expansion_for(cty, &candidates, span)))
            }
            result => result,
        }
    }

    /// The error for `for x` when the visible `for_expansion`s all take other types: none is
    /// visible for this one. A single `for_expansion` says what it iterates over; of several, the
    /// count and the nearest few, each with why it missed.
    fn no_expansion_for(&mut self, cty: TypeId, procs: &[ProcId], span: Span) -> Diagnostic {
        let ty = self.ty.types.name(cty);
        let mut d = no_visible_iterating(Sym::intern("for_expansion"), &ty, span);

        if let [only] = procs {
            let header = self.proc(*only).lit.header.clone();

            if let Some(param) = header.params.first().and_then(|q| q.ty.as_ref()) {
                let takes = self.src.sources.snippet(param.extent()).trim().to_string();

                d = d.with_note(
                    header.span,
                    format!("this `for_expansion` iterates over `{takes}`, not `{ty}`"),
                );
            }

            return d;
        }

        d.message.push_str(&among(procs.len()));
        let mut found = Vec::new();

        for &p in procs {
            if self.proc(p).is_poly {
                continue;
            }

            let Ok(sig) = self.signature(p, span) else {
                continue;
            };
            let Some(first) = sig.params.first().map(|param| param.ty) else {
                continue;
            };

            if let Some(miss) = self.type_near_miss(cty, first) {
                found.push((p, miss));
            }
        }

        for (header, reason) in self.closest_near_misses(found, &[]) {
            d = d.with_note(header, reason);
        }

        d
    }

    /// The procedures `name` resolves to from `scope`.
    fn procs_named(&mut self, scope: ScopeId, name: Sym) -> Result<Vec<ProcId>> {
        let mut procs = Vec::new();

        for id in self.lookup(scope, name)? {
            if let Resolved::Proc(p) = self.resolve_entity(id)? {
                procs.push(p);
            }
        }

        Ok(procs)
    }

    /// `for x` over a value that is not a collection. A number counts: the help writes the range.
    fn cannot_iterate(&self, ty: TypeId, expr: &ast::Expr) -> Diagnostic {
        let container = expr.span;
        let mut d = Diagnostic::new(
            Code::CannotIterateOver,
            container,
            format!(
                "cannot iterate over a value of type {}",
                self.ty.types.name(ty)
            ),
        );

        if ty == TypeId::BOOL {
            d = d.with_data(Data::Bool(BoolRole::Given));
        }

        // The edit covers the whole written expression, parentheses included.
        let written = expr.extent();
        let text = self.src.sources.snippet(written).trim();

        if !self.ty.types.is_integer(self.ty.types.repr(ty))
            || matches!(self.ty.types.kind(ty), TypeKind::Enum(_))
            || text.is_empty()
        {
            return d;
        }

        let range = if expr.is_atomic_written() {
            format!("0..{text} - 1")
        } else {
            format!("0..({text}) - 1")
        };

        d.with_suggestion(
            Suggestion::replace(
                format!("to repeat {text} times, loop over a range: `for {range}`"),
                written,
                range,
                Applicability::MaybeIncorrect,
            )
            .with_action("Loop over a range"),
        )
    }

    /// A macro whose second parameter is the loop body (`(x, body: Code, flags)`).
    fn proc_takes_for_body(&mut self, p: ProcId) -> bool {
        let info = self.proc(p);

        if !info.is_macro {
            return false;
        }

        let lit = info.lit.clone();

        lit.header
            .params
            .get(1)
            .is_some_and(|param| self.param_is_code(p, param))
    }

    /// Expand a for loop through `procs`, called with `leading` arguments
    /// followed by the body as Code and the `For_Flags`.
    fn check_for_expansion(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        for_: &ast::For,
        (procs, leading): (Vec<ProcId>, Vec<CallArg>),
        (it_name, index_name): (Sym, Sym),
        (span, iterated): (Span, Span),
    ) -> Result<()> {
        self.check_expansion_is_macro(&procs, span)?;

        // The body becomes a Code value; names declared with backticks land in the loop scope.
        let loop_scope = self.new_hidden_scope(scope);
        let body_stmt = Arc::new((*for_.body).clone());
        let code = self.add_code(
            Arc::new(ast::CodeBody::Block(ast::Block {
                stmts: vec![(*for_.body).clone()],
                span: for_.body.span,
                checks_off: crate::ast::CheckBits::NONE,
            })),
            loop_scope,
        );

        self.ct
            .interp
            .loop_variables
            .insert(code.0 as usize, it_name);

        let flags_value = (for_.by_pointer as i128) | ((for_.reverse as i128) << 1);
        // A program without the bootstrap prelude has no `For_Flags`; its loop macros that
        // take the flags take a plain byte.
        let flags_ty = self
            .preload_type(PreludeType::ForFlags, span)
            .unwrap_or(TypeId::U8);
        let mut args = leading;

        args.extend([
            CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(Operand::Const {
                    ty: TypeId::CODE,
                    value: Value::Code(code),
                    untyped: false,
                    origin: Origin::Computed,
                }),
                span,
                scope,
            },
            CallArg {
                name: None,
                spread: false,
                expr: None,
                op: Some(Operand::Const {
                    ty: flags_ty,
                    value: Value::Int(flags_value),
                    untyped: false,
                    origin: Origin::Computed,
                }),
                span,
                scope,
            },
        ]);
        // A for_expansion declared with `iterators: Scope, body_scope: Scope` binds the loop's
        // names into the first and inserts the body into the second: both are the loop's scope.
        let scope_arg = CallArg {
            name: None,
            spread: false,
            expr: None,
            op: Some(Operand::Const {
                ty: TypeId::SCOPE,
                value: Value::Scope(loop_scope),
                untyped: false,
                origin: Origin::Computed,
            }),
            span,
            scope,
        };
        let mut with_scopes = args.clone();

        with_scopes.extend([scope_arg.clone(), scope_arg]);

        if self.any_candidate_accepts(&procs, &with_scopes, span) {
            args = with_scopes;
        }

        f.pending_for_body = Some(ForBody {
            call_span: span,
            code,
            body: body_stmt,
            scope: loop_scope,
            it_name,
            index_name,
            name_spans: for_.name_spans(),
            iterated,
            caller_names: f
                .macros
                .last()
                .map(|m| m.caller_scope)
                .filter(|_| for_.declares_in_caller())
                .map(|caller| (caller, for_.backticks)),
            label: Some(it_name),
        });
        let result = self.call_procs(f, loop_scope, &procs, args, None, span);

        f.pending_for_body = None;
        result.map(|_| ())
    }
}

/// "no `name` is visible for iterating over ty", with where to define one.
fn no_visible_iterating(macro_name: Sym, ty: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        Code::NoVisibleIterating,
        span,
        format!("no `{macro_name}` is visible for iterating over {ty}"),
    )
    .with_help(format!(
        "define `{macro_name}` for `{ty}` in a visible scope, or iterate over one of its array members"
    ))
}
