//! Matching arguments against a candidate and baking automatic variants.
use std::sync::Arc;

use super::slots::{assign_slots, header_poly_names, pattern_specificity};
use super::{AutoBake, CallArg, Candidate, Slot, const_marker};
use crate::ast::ExprKind as E;
use crate::diagnostics::{ArgumentFault, Code, Data};
use crate::sema::convert;
use crate::sema::lower::Operand;
use crate::sema::{Compiler, Diagnostic, ProcId, Result, Span, TypeId, Value, ast, err, ir};

impl Compiler {
    /// Why the only candidate of a call does not accept its arguments: the problem at the
    /// argument it concerns, and where the procedure is declared.
    pub(super) fn call_mismatch(
        &self,
        proc: ProcId,
        name: &str,
        error: Option<Diagnostic>,
        span: Span,
    ) -> Diagnostic {
        let Some(error) = error else {
            return Diagnostic::new(Code::CallMismatch, span, format!("in call to `{name}`"));
        };

        // A name that does not exist is the argument's own problem, not the call's.
        if error.code == Code::UnknownIdentifier {
            return error;
        }

        let header = self.proc(proc).lit.header.span;
        let within = |outer: Span| {
            error.span.file == outer.file
                && error.span.start >= outer.start
                && error.span.end <= outer.end
        };
        // A problem in the call itself, or in a default value of the procedure.
        let inside = within(span) || (header != Span::NONE && within(header));

        // An error in the body of a procedure that checking the call needed (one `#modify`
        // runs) stays at its statement.
        if !inside && self.in_a_body(error.span) {
            let mut d = error;

            d.notes.push((span, format!("in call to `{name}`")));

            return d;
        }

        let mut d = Diagnostic {
            span: if inside {
                error.span
            } else {
                span
            },
            message: format!("in call to `{name}`: {}", error.message),
            // Structural binding failures keep their code; anything else is the call's.
            code: if matches!(error.code, Code::InterfaceConstraint | Code::ArgumentCount) {
                error.code
            } else {
                Code::CallMismatch
            },
            ..error
        };
        let overlaps =
            header.file == span.file && header.start < span.end && span.start < header.end;

        if header != Span::NONE && !overlaps {
            let declared = self.declared_name_span(header);

            d.notes
                .push((declared, format!("`{name}` is declared here")));
        }

        if d.code == Code::ArgumentCount {
            d = self.with_signature_note(d, name, header);
        }

        d
    }

    /// The candidate of `procs` whose error alone tells the whole story: the only one whose
    /// parameters `args` fill by count and names, where every other one rejects the same
    /// argument for a parameter of the same type.
    pub(super) fn only_candidate_to_report(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        span: Span,
    ) -> Option<usize> {
        let mut filled = (0..procs.len()).filter(|&i| self.fills_parameters(procs[i], args, span));
        let (only, None) = (filled.next()?, filled.next()) else {
            return None;
        };
        let is_macro = self.proc(procs[only]).is_macro;

        for (a, arg) in args.iter().enumerate() {
            let Some(wanted) = self.parameter_taking(procs[only], args, a, span) else {
                continue;
            };

            if self.arg_cost(arg, wanted, is_macro).is_err()
                && procs
                    .iter()
                    .all(|&p| self.parameter_taking(p, args, a, span) == Some(wanted))
            {
                return Some(only);
            }
        }

        None
    }

    /// The type of the parameter that argument `a` goes to alone, in a procedure that is not
    /// polymorphic.
    fn parameter_taking(
        &mut self,
        proc: ProcId,
        args: &[CallArg],
        a: usize,
        span: Span,
    ) -> Option<TypeId> {
        if self.proc(proc).is_poly {
            return None;
        }

        let header = self.proc(proc).lit.header.clone();
        let slots = assign_slots(&header.params, args, &[], span).ok()?;
        let at = slots
            .iter()
            .position(|slot| matches!(slot, Slot::Arg(given) if *given == a))?;
        let runtime = header.params[..at].iter().filter(|p| !p.baked).count();

        Some(self.signature(proc, span).ok()?.params.get(runtime)?.ty)
    }

    fn fills_parameters(&self, proc: ProcId, args: &[CallArg], span: Span) -> bool {
        let header = &self.proc(proc).lit.header;
        let poly_vars = if self.proc(proc).is_poly {
            header_poly_names(header)
        } else {
            Vec::new()
        };

        assign_slots(&header.params, args, &poly_vars, span).is_ok_and(|slots| {
            header.params.iter().zip(slots).all(|(param, slot)| {
                !matches!(slot, Slot::Default) || param.default.is_some() || param.variadic
            })
        })
    }

    /// Whether `span` lies in the body of one of the program's procedures.
    fn in_a_body(&self, span: Span) -> bool {
        self.pr.procs.iter().any(|p| {
            p.lit.body_span().is_some_and(|body| {
                body.file == span.file && body.start <= span.start && span.end <= body.end
            })
        })
    }

    /// Check whether `proc` accepts `args`, instantiating polymorphic procedures.
    pub(super) fn match_candidate(
        &mut self,
        proc: ProcId,
        args: &[CallArg],
        span: Span,
    ) -> Result<Candidate> {
        // Deciding this can bake a `Code` parameter, so the header is read after it.
        self.refresh_implicit_poly(proc)?;

        let header = self.proc(proc).lit.header.clone();
        let poly_vars = if self.proc(proc).is_poly {
            header_poly_names(&header)
        } else {
            Vec::new()
        };
        let slots = assign_slots(&header.params, args, &poly_vars, span)?;

        // `$$x` parameters receiving a constant argument: match a variant with them baked.
        if header.params.iter().any(|p| p.auto_bake) {
            let mut mask = vec![AutoBake::Runtime; header.params.len()];

            for (i, p) in header.params.iter().enumerate() {
                if !p.auto_bake {
                    continue;
                }

                // An omitted argument takes the default, baked when that is a constant.
                if matches!(slots[i], Slot::Default) {
                    if let Some(default) = &p.default
                        && self.default_is_constant(proc, default)
                    {
                        mask[i] = AutoBake::Baked;
                    }

                    continue;
                }

                let Slot::Arg(a) = &slots[i] else {
                    continue;
                };
                let arg = &args[*a];

                mask[i] = match &arg.op {
                    Some(op) if op.is_const() || matches!(op, Operand::Procs(_)) => AutoBake::Baked,
                    Some(op) => match &arg.expr {
                        Some(e) if self.is_constant_pointer(arg.scope, e, op) => {
                            AutoBake::ConstRuntime
                        }
                        _ => AutoBake::Runtime,
                    },
                    None => AutoBake::Runtime,
                };
            }

            if mask.iter().any(|&b| b != AutoBake::Runtime) {
                let variant = self.auto_bake_variant(proc, mask);
                return self.match_candidate(variant, args, span);
            }
        }

        let mut proc_id = proc;
        let mut extra = 0;
        let mut specificity = 0;

        if self.proc(proc).is_poly {
            specificity = header
                .params
                .iter()
                .filter_map(|p| p.ty.as_ref())
                .map(|ty| pattern_specificity(ty, &poly_vars))
                .sum();
            let (bindings, constant_cost) =
                self.infer_bindings(proc, &header, &slots, args, span)?;

            proc_id = self.instantiate(proc, bindings, span)?;
            // Only inferring a type costs; fixing a constant (`$text: string`) infers nothing.
            let inferred = u32::from(!poly_vars.is_empty());

            extra = inferred
                + constant_cost
                + self.as_base_matches(proc, &header, &slots, args)? * convert::SUBTYPE;
        }

        let sig = self.signature(proc_id, span)?;
        let runtime_params = (0..header.params.len()).filter(|&i| !header.params[i].baked);

        if runtime_params.clone().count() != sig.params.len() {
            return err(
                Code::InternalError,
                span,
                "internal: signature/parameter mismatch",
            );
        }

        let mut cost = extra;
        let mut fit = 0;
        let is_macro = self.proc(proc).is_macro;

        for (k, i) in runtime_params.enumerate() {
            let param = &sig.params[k];

            if sig.c_varargs
                && param.variadic
                && match &slots[i] {
                    Slot::Spread(_) => true,
                    Slot::Variadic(list) => list.iter().any(|&a| args[a].spread),
                    _ => false,
                }
            {
                return err(
                    Code::CallMismatch,
                    span,
                    "a runtime spread cannot determine a C variadic ABI",
                );
            }

            match &slots[i] {
                Slot::Default => {
                    if param.default.is_none() && !param.variadic {
                        let name = param.name.map_or_default(|n| n.to_string());

                        return Err(Box::new(
                            Diagnostic::new(Code::ArgumentCount,
                                span,
                                format!("missing argument for parameter `{name}`"),
                            )
                            .with_help(format!(
                                "pass a value for `{name}`, or give the parameter a default value (`{name} := ...`)"
                            )),
                        ));
                    }
                }
                Slot::Arg(a) => {
                    cost +=
                        self.arg_cost_for((&header, &slots, args), i, *a, param.ty, is_macro)?;
                    fit += self.arg_fit(&args[*a], param.ty)?;
                }
                Slot::Spread(a) => {
                    cost +=
                        self.arg_cost_for((&header, &slots, args), i, *a, param.ty, is_macro)?;
                }
                Slot::Variadic(list) => {
                    let elem = if sig.c_varargs {
                        param.ty
                    } else {
                        self.ty.jai_variadic_element(param.ty, span)?
                    };

                    for &a in list {
                        if sig.c_varargs {
                            continue;
                        }

                        let target = if args[a].spread {
                            param.ty
                        } else {
                            elem
                        };

                        cost +=
                            self.arg_cost_for((&header, &slots, args), i, a, target, is_macro)?;
                    }
                }
            }
        }

        let mixed_spread = slots.iter().any(|slot| {
            matches!(slot, Slot::Variadic(list)
                if list.len() > 1 && list.iter().any(|&a| args[a].spread))
        });

        Ok(Candidate {
            proc: proc_id,
            slots,
            cost,
            specificity,
            fit,
            mixed_spread,
        })
    }

    /// [`Self::arg_cost`] for the argument of `param`: an argument with no type of its own that
    /// the parameter cannot take gets notes at the parameter and the argument.
    fn arg_cost_for(
        &mut self,
        (header, slots, args): (&ast::ProcHeader, &[Slot], &[CallArg]),
        at: usize,
        arg_at: usize,
        ty: TypeId,
        macro_call: bool,
    ) -> Result<u32> {
        let param = &header.params[at];
        let arg = &args[arg_at];

        self.arg_cost(arg, ty, macro_call).map_err(|d| {
            if matches!(
                d.data,
                Data::Argument(ArgumentFault::CannotInfer | ArgumentFault::CannotInferBecause)
            ) {
                Box::new(self.with_literal_param_notes(*d, param, arg, ty))
            } else if d.data == Data::Argument(ArgumentFault::TypeMismatch) {
                Box::new(self.with_length_notes(*d, header, slots, args, param, arg))
            } else {
                d
            }
        })
    }

    /// The type the chosen candidate gives argument `arg`, when it is a runtime parameter of an
    /// ordinary procedure.
    pub(super) fn argument_param_type(
        &mut self,
        c: &Candidate,
        arg: usize,
        span: Span,
    ) -> Result<Option<TypeId>> {
        if self.proc(c.proc).is_macro {
            return Ok(None);
        }

        let header = self.proc(c.proc).lit.header.clone();
        let sig = self.signature(c.proc, span)?;
        let runtime = (0..header.params.len()).filter(|&i| !header.params[i].baked);

        for (k, i) in runtime.enumerate() {
            let param = &sig.params[k];

            match &c.slots[i] {
                Slot::Arg(a) | Slot::Spread(a) if *a == arg => return Ok(Some(param.ty)),
                Slot::Variadic(list) if list.contains(&arg) && !sig.c_varargs => {
                    return Ok(Some(self.ty.jai_variadic_element(param.ty, span)?));
                }
                _ => {}
            }
        }

        Ok(None)
    }

    /// How many `#as` steps the arguments took to match a bare polymorphic struct
    /// parameter (`r: *Reflector`), so an overload for a nearer base beats one for a farther one.
    /// The parameter takes the argument's own type, but the
    /// match costs like the `#as` conversion it stands for, so an overload taking the
    /// argument's type directly (`r: *$R`) still wins (n00bmind/reflector's overload test).
    fn as_base_matches(
        &mut self,
        proc: ProcId,
        header: &ast::ProcHeader,
        slots: &[Slot],
        args: &[CallArg],
    ) -> Result<u32> {
        let scope = self.proc(proc).scope;
        let mut count = 0;

        for (i, param) in header.params.iter().enumerate() {
            let (Some(pattern), Slot::Arg(a)) = (&param.ty, &slots[i]) else {
                continue;
            };
            let Some(op) = &args[*a].op else {
                continue;
            };
            let mut pattern = pattern;
            let mut ty = op.ty();

            while let E::Unary(ast::UnOp::Star, inner) = &pattern.kind {
                let Some(p) = self.ty.types.pointee(ty) else {
                    break;
                };

                pattern = inner;
                ty = p;
            }

            let E::Ident(name, _) = &pattern.kind else {
                continue;
            };

            if let Some(ps) = self.ident_poly_struct(scope, *name)?
                && let Some((_, steps)) = self.instance_or_as_base_at(ps, ty)
            {
                count += steps;
            }
        }

        Ok(count)
    }

    /// Whether a `$$` parameter's default folds to a constant without running code
    /// (`$$must := false`), checked in the procedure's own scope.
    fn default_is_constant(&mut self, proc: ProcId, default: &ast::Expr) -> bool {
        let scope = {
            let p = self.proc(proc);
            p.bindings.unwrap_or(p.scope)
        };
        let file = self.scope_file(scope);
        let mut f = self.thunk_ctx(ir::FuncOrigin::ConstInit, file);
        let scope = self.thunk_scope(scope);

        matches!(self.check_expr(&mut f, scope, default, None), Ok(op) if op.is_const())
    }

    /// The copy of `proc` with the `$$` parameters flagged in `mask` turned into `$` ones.
    fn auto_bake_variant(&mut self, proc: ProcId, mask: Vec<AutoBake>) -> ProcId {
        if let Some(&v) = self.pr.auto_bake_variants.get(&(proc, mask.clone())) {
            return v;
        }

        let p = self.proc(proc);
        let (name, lit, scope, span) =
            (p.name, p.lit.clone(), p.bindings.unwrap_or(p.scope), p.span);
        let mut header = (*lit.header).clone();
        let mut consts = Vec::new();

        for (param, &bake) in header.params.iter_mut().zip(&mask) {
            match bake {
                AutoBake::Baked => {
                    param.baked = true;
                    param.auto_bake = false;
                }
                AutoBake::ConstRuntime => {
                    param.auto_bake = false;

                    if let Some(n) = param.name {
                        consts.push((const_marker(n.name), Value::Bool(true), TypeId::BOOL));
                    }
                }
                AutoBake::Runtime => {}
            }
        }

        header.flags.program_export = None;
        let lit = Arc::new(lit.with_header(Arc::new(header)));
        let scope = if consts.is_empty() {
            scope
        } else {
            self.const_scope(scope, consts, span)
        };
        let v = self.new_proc(name, lit, scope, span);

        self.pr.auto_bake_variants.insert((proc, mask), v);
        v
    }
}
