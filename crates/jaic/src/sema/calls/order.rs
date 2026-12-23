//! Arguments are evaluated in the order they are written. One whose type comes from the
//! parameter (`.{...}`) can only be checked once the procedure is chosen, so the arguments after
//! it are typed for the choice and evaluated after it.
use super::{CallArg, Candidate, ProcTypeParams, Slot, is_deferred, precheck::may_have_effects};
use crate::sema::lower::FnCtx;
use crate::sema::procs::{ParamInfo, Signature};
use crate::sema::{Compiler, ProcId, Result, ScopeId, Span, TypeId, ast};
use crate::types::TypeKind;

impl Compiler {
    /// The arguments that have to wait for an earlier one of `args` which is checked later and
    /// can change what they read. None for a macro, which evaluates its own arguments.
    pub(super) fn postponed_args(&self, procs: &[ProcId], args: &[ast::Arg]) -> Vec<usize> {
        let acts = |a: &ast::Arg| {
            !matches!(a.value.kind, ast::ExprKind::Lambda { .. }) && may_have_effects(&a.value)
        };
        let Some(first) = (0..args.len()).find(|&i| {
            is_deferred(&args[i].value) && acts(&args[i]) && args[i + 1..].iter().any(acts)
        }) else {
            return Vec::new();
        };

        if procs.iter().any(|&p| self.proc(p).is_macro) {
            return Vec::new();
        }

        (first + 1..args.len())
            .filter(|&i| !is_deferred(&args[i].value))
            .collect()
    }

    /// Evaluate the arguments `postponed` leaves open, those checked later among them, in the
    /// order they are written; `types` is the parameter type of each, where it takes one.
    pub(super) fn evaluate_in_order(
        &mut self,
        f: &mut FnCtx,
        args: &mut [CallArg],
        postponed: &[usize],
        types: &[Option<TypeId>],
    ) -> Result<()> {
        let mut order: Vec<usize> = (0..args.len())
            .filter(|&i| args[i].op.is_none() || postponed.contains(&i))
            .collect();

        order.sort_by_key(|&i| args[i].span.start);

        for (at, &i) in order.iter().enumerate() {
            let (Some(ty), Some(expr)) = (types[i], args[i].expr.clone()) else {
                continue;
            };
            // What `precheck_args_deferring` expected of an argument it checked itself.
            let expected =
                Some(ty).filter(|&t| !postponed.contains(&i) || self.ty.types.is_float(t));
            let mut op = self.check_expr(f, args[i].scope, &expr, expected)?;
            let changed_later = order[at + 1..]
                .iter()
                .any(|&j| args[j].expr.as_ref().is_some_and(may_have_effects));

            if changed_later {
                op = self.read_now(f, op, args[i].span)?;
            }

            args[i].op = Some(op);
        }

        Ok(())
    }

    /// Each runtime parameter of the candidate with what fills it. A `$T` or constant
    /// parameter has a slot but no place in the signature.
    pub(super) fn runtime_slots<'a>(
        &self,
        c: &'a Candidate,
        sig: &'a Signature,
    ) -> impl Iterator<Item = (&'a ParamInfo, &'a Slot)> + use<'a> {
        let header = self.proc(c.proc).lit.header.clone();

        (0..header.params.len())
            .filter(move |&i| !header.params[i].baked)
            .zip(&sig.params)
            .map(|(i, param)| (param, &c.slots[i]))
    }

    /// The type each argument of the chosen candidate is converted to.
    pub(super) fn argument_types(
        &mut self,
        c: &Candidate,
        args: usize,
        span: Span,
    ) -> Result<Vec<Option<TypeId>>> {
        let sig = self.signature(c.proc, span)?;
        let mut types = vec![None; args];

        for (param, slot) in self.runtime_slots(c, &sig) {
            if param.discard || param.ty == TypeId::CODE {
                continue;
            }

            match slot {
                Slot::Arg(a) | Slot::Spread(a) => types[*a] = Some(param.ty),
                // C varargs take each argument as the type it has.
                Slot::Variadic(_) if sig.c_varargs => {}
                Slot::Variadic(list) => {
                    let elem = self.ty.jai_variadic_element(param.ty, span)?;

                    for &a in list {
                        types[a] = Some(elem).filter(|&t| t != TypeId::CODE);
                    }
                }
                Slot::Default => {}
            }
        }

        Ok(types)
    }
}

impl Compiler {
    /// The arguments of a call through a procedure value of type `ty`, evaluated in order.
    pub(super) fn indirect_args(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        ty: TypeId,
        info: Option<&ProcTypeParams>,
        args: &[ast::Arg],
        span: Span,
    ) -> Result<Vec<CallArg>> {
        let postponed = self.postponed_args(&[], args);

        if postponed.is_empty() {
            return self.precheck_args(f, scope, args);
        }

        let discard: Vec<bool> = (0..args.len()).map(|i| postponed.contains(&i)).collect();
        let mut out = self.precheck_args_deferring(f, scope, args, &[], &discard, &[])?;
        let TypeKind::Proc(pt) = self.ty.types.kind(ty).clone() else {
            return Ok(out);
        };
        let slots = Self::indirect_slots(&pt, info, &out, span)?;
        let mut types = vec![None; out.len()];

        for (i, &param) in pt.params.iter().enumerate() {
            match &slots[i] {
                Slot::Arg(a) | Slot::Spread(a) => types[*a] = Some(param),
                Slot::Variadic(list) => {
                    let elem = self.ty.jai_variadic_element(param, span)?;

                    for &a in list {
                        types[a] = Some(elem);
                    }
                }
                Slot::Default => {}
            }
        }

        self.evaluate_in_order(f, &mut out, &postponed, &types)?;
        Ok(out)
    }
}
