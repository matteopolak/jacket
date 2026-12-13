//! Checking arguments before a candidate is chosen, and ranking candidates.
use super::{CallArg, Candidate, is_deferred};
use crate::diagnostics::Code;
use crate::sema::lower::{FnCtx, Operand};
use crate::sema::{Compiler, Diagnostic, ProcId, Result, ScopeId, Span, Sym, ast, ir};
use crate::types::{ArrayKind, TypeId, TypeKind};

impl Compiler {
    /// A copy of the current context with fields replaced; an unnamed
    /// override sets the allocator.
    pub(super) fn context_with_overrides(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        overrides: &[ast::Arg],
        span: Span,
    ) -> Result<ir::Val> {
        let Some(current) = f.lifetime_current_context() else {
            return Err(Box::new(
                Diagnostic::new(
                    Code::CallContextArguments,
                    span,
                    "`,,` context arguments need a context, and `#c_call` code has none",
                )
                .with_help("leave out the `,,` arguments, or call from code that has a context"),
            ));
        };
        let ctx_ty = self.context_type(span)?;
        let copy = self.spill(f, ctx_ty, current, span)?;

        for o in overrides {
            let name = o.name.map_or_else(|| Sym::intern("allocator"), |n| n.name);
            let Some((path, fty)) = self.find_member(ctx_ty, name, o.value.span)? else {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::CallContextNoMember,
                        o.value.span,
                        format!("`Context` has no member `{name}`"),
                    )
                    .with_help("add a member with `#add_context`, or check the name"),
                ));
            };

            if let Some(n) = o.name
                && self.ed.is_live()
            {
                self.ide_note_member_use(n.span, ctx_ty, name);
                self.ide_note_member_ref(n.span, name, fty);
            }

            let op = self.check_expr(f, scope, &o.value, Some(fty))?;
            let op = self.convert(f, op, fty, &o.value)?;
            let (_, v) = self.rvalue(f, op, o.value.span)?;
            let addr = self.apply_path(f, copy, &path);

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                use crate::ide::lifetimes::{LifetimeEvent, LifetimeOperand};
                record.push(
                    f.b.current,
                    LifetimeEvent::Field {
                        base: LifetimeOperand::Place(copy),
                        result: LifetimeOperand::Place(addr),
                        name,
                        indirect: false,
                        descriptor: false,
                        base_ty: ctx_ty,
                        result_ty: fty,
                        span: o.value.span,
                    },
                );
            }

            self.store_value(f, fty, addr, v, o.value.span)?;
        }

        Ok(copy)
    }

    pub(in crate::sema) fn precheck_args(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        args: &[ast::Arg],
    ) -> Result<Vec<CallArg>> {
        self.precheck_args_deferring(f, scope, args, &[], &[], &[])
    }

    /// Arguments passed to a `#discard` parameter of one of `procs`: they are typechecked
    /// but generate no code.
    pub(super) fn discarded_args(&self, procs: &[ProcId], args: &[ast::Arg]) -> Vec<bool> {
        args.iter()
            .enumerate()
            .map(|(i, arg)| {
                procs.iter().any(|&p| {
                    let params = &self.proc(p).lit.header.params;
                    let param = match arg.name {
                        Some(n) => params
                            .iter()
                            .find(|p| p.name.map(|pn| pn.name) == Some(n.name)),
                        None => params.get(i),
                    };

                    param.is_some_and(|p| p.discard)
                })
            })
            .collect()
    }

    /// Arguments that a macro among `procs` takes as a `Code` parameter: they are
    /// code, not values, so they are not checked before the call is resolved.
    pub(super) fn macro_code_args(&mut self, procs: &[ProcId], args: &[ast::Arg]) -> Vec<bool> {
        let mut code = Vec::with_capacity(args.len());

        for (i, arg) in args.iter().enumerate() {
            let mut takes_code = false;

            for &p in procs {
                let lit = self.proc(p).lit.clone();
                let params = &lit.header.params;
                let param = match arg.name {
                    Some(n) => params
                        .iter()
                        .find(|p| p.name.map(|pn| pn.name) == Some(n.name)),
                    None => params.get(i),
                };

                if let Some(param) = param
                    && self.param_is_code(p, param)
                {
                    takes_code = true;
                    break;
                }
            }

            code.push(takes_code);
        }

        code
    }

    /// The float type a call to `procs` asks of each argument, so that `n * 14.0` for a `float32`
    /// parameter is a `float32` and not a `float64` that does not fit. Between overloads, an
    /// argument position where candidates take floats asks for `float32` when they differ, as an
    /// untyped float constant prefers it. The types are the ones of the signatures, which the
    /// call resolves next anyway, so no type expression is evaluated twice or ahead of its turn.
    pub(super) fn float_param_hints(
        &mut self,
        procs: &[ProcId],
        args: &[ast::Arg],
    ) -> Vec<Option<TypeId>> {
        let mut hints: Vec<Option<TypeId>> = vec![None; args.len()];
        let mut any = false;

        for &proc in procs {
            if self.proc(proc).is_macro || self.proc(proc).is_poly {
                if procs.len() == 1 {
                    return Vec::new();
                }

                continue;
            }

            let span = self.proc(proc).span;
            let Ok(sig) = self.signature(proc, span) else {
                return Vec::new();
            };

            any = true;

            for (i, arg) in args.iter().enumerate() {
                let param = match arg.name {
                    Some(n) => sig.params.iter().find(|p| p.name == Some(n.name)),
                    None => sig.params.get(i),
                };
                let ty = param
                    .filter(|p| !p.discard)
                    .map(|p| match self.ty.types.kind(p.ty) {
                        TypeKind::Array {
                            elem,
                            kind: ArrayKind::View,
                        } if p.variadic => *elem,
                        _ => p.ty,
                    })
                    .filter(|&t| self.ty.types.is_float(t));

                match (ty, hints[i]) {
                    (None, _) => {}
                    (Some(t), None) => hints[i] = Some(t),
                    (Some(t), Some(have)) if have != t => hints[i] = Some(TypeId::F32),
                    _ => {}
                }
            }
        }

        if !any {
            return Vec::new();
        }

        // Between overloads a constant argument is matched by its own conversion costs.
        if procs.len() > 1 {
            for (hint, arg) in hints.iter_mut().zip(args) {
                if crate::sema::binary::is_number_literal(&arg.value) {
                    *hint = None;
                }
            }
        }


        hints
    }

    /// `precheck_args`, leaving the arguments marked in `defer` unchecked.
    pub(super) fn precheck_args_deferring(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        args: &[ast::Arg],
        defer: &[bool],
        discard: &[bool],
        hints: &[Option<TypeId>],
    ) -> Result<Vec<CallArg>> {
        let mut out = Vec::new();

        for (i, a) in args.iter().enumerate() {
            let op = if is_deferred(&a.value) || defer.get(i).copied().unwrap_or(false) {
                None
            } else if discard.get(i).copied().unwrap_or(false) {
                Some(self.check_expr_no_emit(scope, &a.value)?)
            } else {
                let op = self.check_expr(f, scope, &a.value, hints.get(i).copied().flatten())?;

                // Arguments are evaluated left to right: a variable read here is a place that
                // would be loaded when the call is built, after the calls among the arguments
                // to its right ran. Read it now when one of them can change it.
                if args[i + 1..]
                    .iter()
                    .any(|later| may_have_effects(&later.value))
                {
                    Some(self.read_now(f, op, a.value.span)?)
                } else {
                    Some(op)
                }
            };

            out.push(CallArg {
                name: a.name,
                spread: a.spread,
                expr: Some(a.value.clone()),
                op,
                span: a.value.span,
                scope,
            });
        }

        Ok(out)
    }

    /// The value of `op` as of now, when it is a place (see `precheck_args_deferring`): a scalar
    /// is loaded, a string, struct or other aggregate is copied. Fixed-size arrays stay places,
    /// since they convert to views of the original.
    fn read_now(&mut self, f: &mut FnCtx, op: Operand, span: Span) -> Result<Operand> {
        let Operand::Place {
            ty,
            addr,
        } = op
        else {
            return Ok(op);
        };

        if matches!(
            self.ty.types.kind(ty),
            TypeKind::Array {
                kind: ArrayKind::Fixed(_),
                ..
            }
        ) {
            return Ok(Operand::Place {
                ty,
                addr,
            });
        }

        let val = if let Some(t) = self.ir_ty(ty) {
            f.b.load(t, addr)
        } else {
            let size = self.size_of(ty, span)?;
            let align = self.align_of(ty, span)?;
            let copy = f.b.alloca(size.max(1), align);

            f.lifetime_store(copy, addr, ty, span);
            f.b.copy(copy, addr, size);
            copy
        };

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::Load {
                    place: addr,
                    value: val,
                    ty,
                    span,
                },
            );
        }

        Ok(Operand::Value {
            ty,
            val,
        })
    }

    /// Whether any of `procs` accepts `args`.
    pub(in crate::sema) fn any_candidate_accepts(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        span: Span,
    ) -> bool {
        !self.rank_candidates(procs, args, span).0.is_empty()
    }

    /// Match `args` against each of `procs`: the cheapest candidates, and why the rest failed.
    pub(super) fn rank_candidates(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        span: Span,
    ) -> (Vec<Candidate>, Vec<Diagnostic>) {
        let mut best: Vec<Candidate> = Vec::new();
        let mut errors: Vec<Diagnostic> = Vec::new();

        for &proc in procs {
            match self.match_candidate(proc, args, span) {
                Ok(c) => {
                    // A candidate whose parameter types are written out beats one that infers
                    // them when its conversions are mild (`f(x: s64)` takes an `s32` before
                    // `f(x: $T)`, and a `*G` before `f(g: G)` would take `$T`); an integer made
                    // a float does not. Constants (`$text: string`) infer nothing, so they do not
                    // count against a candidate.
                    let key = |c: &Candidate| {
                        let header = &self.proc(c.proc).lit.header;
                        let mild = super::slots::header_poly_names(header).is_empty()
                            && c.cost < crate::sema::convert::INT_TO_FLOAT;

                        (u32::from(!mild), c.cost, c.fit)
                    };

                    match best.first() {
                        Some(b) if key(&c) > key(b) => {}
                        Some(b) if key(&c) == key(b) => best.push(c),
                        _ => best = vec![c],
                    }
                }
                Err(e) => errors.push(*e),
            }
        }

        (best, errors)
    }
}

/// Whether evaluating `expr` can change a variable another argument reads: it calls something,
/// runs a block or assigns. Reads and operators on reads cannot (an overloaded operator that
/// changes its operands is the one case this does not see).
fn may_have_effects(expr: &ast::Expr) -> bool {
    use ast::ExprKind as E;

    match &expr.kind {
        E::Ident(_)
        | E::Int(..)
        | E::Float(..)
        | E::Str(_)
        | E::Bool(_)
        | E::Null
        | E::Uninit
        | E::Context
        | E::InferredMember(_) => false,
        E::Binary(_, a, b) | E::Index(a, b) => may_have_effects(a) || may_have_effects(b),
        E::Unary(_, a) | E::Member(a, _) => may_have_effects(a),
        E::Cast {
            value, ..
        } => may_have_effects(value),
        _ => true,
    }
}
