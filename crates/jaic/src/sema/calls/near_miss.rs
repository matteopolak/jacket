//! Why a call that no overload takes missed each candidate, and which few misses are worth
//! noting: one shared ranking for procedure calls, operators and `for_expansion`.
use super::slots::{assign_slots, header_poly_names};
use super::{CallArg, Slot, Wanted};
use crate::diagnostics::{ArgumentFault, Code, Data};
use crate::sema::{Compiler, Diagnostic, ModuleId, ProcId, Span, TypeId};
use crate::types::TypeKind;

/// How many near misses a failed call notes.
pub(in crate::sema) const MAX_NEAR_MISSES: usize = 3;

/// One reason a candidate nearly took the call, with how close that is (lower is closer).
pub(in crate::sema) struct NearMiss {
    rank: u8,
    reason: String,
}

/// The count an overload error carries: ` among 14 overloads`.
pub(in crate::sema) fn among(count: usize) -> String {
    format!(
        " among {count} overload{}",
        if count == 1 {
            ""
        } else {
            "s"
        }
    )
}

impl Compiler {
    /// The notes for the candidates of `procs` that nearly took `args`, the closest first and
    /// at most [`MAX_NEAR_MISSES`]: each is at the candidate's header and says why it missed.
    /// `errors` holds why each of `procs` failed, in order, when that is known: a literal
    /// argument the parameter cannot take says which member did not fit. Among equally near
    /// misses the overloads declared in a module of `homes` come first.
    pub(in crate::sema) fn near_miss_notes(
        &mut self,
        procs: &[ProcId],
        args: &[CallArg],
        errors: &[Diagnostic],
        homes: &[ModuleId],
        span: Span,
    ) -> Vec<(Span, String)> {
        let found = procs
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| {
                let miss = self
                    .proc_near_miss(p, args, span)
                    .or_else(|| own_reason(errors.get(i)?))
                    // Only binding a polymorph tells what its parameters want, so the
                    // mismatch it failed with is the one account of the miss.
                    .or_else(|| poly_mismatch(self.proc(p).is_poly, errors.get(i)?))?;

                Some((p, miss))
            })
            .collect();

        self.closest_near_misses(found, homes)
    }

    /// The first [`MAX_NEAR_MISSES`] of `procs`, as notes, for a call none of them nearly takes:
    /// where to look for what the name does take.
    pub(in crate::sema) fn candidate_notes(&self, procs: &[ProcId]) -> Vec<(Span, String)> {
        procs
            .iter()
            .take(MAX_NEAR_MISSES)
            .map(|&p| {
                let header = self.proc(p).lit.header.span;

                (
                    self.declared_name_span(header),
                    "a candidate is declared here".to_string(),
                )
            })
            .collect()
    }

    /// The closest of `found`, as notes: the nearest reason first, then the overloads declared
    /// beside an operand's struct, then declaration order.
    pub(in crate::sema) fn closest_near_misses(
        &self,
        mut found: Vec<(ProcId, NearMiss)>,
        homes: &[ModuleId],
    ) -> Vec<(Span, String)> {
        found.sort_by_key(|(p, miss)| {
            (
                miss.rank,
                !homes.contains(&self.scope(self.proc(*p).scope).module),
            )
        });
        found
            .into_iter()
            .take(MAX_NEAR_MISSES)
            .map(|(p, miss)| {
                let header = self.proc(p).lit.header.span;

                (self.declared_name_span(header), miss.reason)
            })
            .collect()
    }

    /// The modules of the structs the operands are, whose overloads a user most likely meant.
    pub(in crate::sema) fn operand_homes(&self, tys: &[TypeId]) -> Vec<ModuleId> {
        tys.iter()
            .filter_map(|&t| self.ty.struct_home_scope(t))
            .map(|home| self.scope(home).module)
            .collect()
    }

    /// Why `proc` nearly takes `args`: one thing is off, whether a pointer level, a number
    /// type, an `#as` base that would match, a missing or extra argument, or a name it lacks.
    /// `None` when it misses by more, or in a way not worth noting.
    pub(in crate::sema) fn proc_near_miss(
        &mut self,
        proc: ProcId,
        args: &[CallArg],
        span: Span,
    ) -> Option<NearMiss> {
        let header = self.proc(proc).lit.header.clone();
        let params = &header.params;

        if let Some(name) = args.iter().filter_map(|a| a.name).find(|n| {
            !params
                .iter()
                .any(|p| p.name.is_some_and(|q| q.name == n.name))
        }) {
            return Some(NearMiss {
                rank: 5,
                reason: format!("this overload has no parameter named `{}`", name.name),
            });
        }

        let poly_vars = if self.proc(proc).is_poly {
            header_poly_names(&header)
        } else {
            Vec::new()
        };
        let required = params
            .iter()
            .filter(|p| p.default.is_none() && !p.variadic)
            .count();
        let slots = match assign_slots(params, args, &poly_vars, span) {
            Ok(slots) => slots,
            Err(_) if args.len() == params.len() + 1 && !params.iter().any(|p| p.variadic) => {
                return Some(count_miss(params.len(), args.len(), "at most"));
            }
            Err(_) => return None,
        };
        let missing: Vec<usize> = (0..params.len())
            .filter(|&i| {
                matches!(slots[i], Slot::Default)
                    && params[i].default.is_none()
                    && !params[i].variadic
            })
            .collect();

        if let [only] = missing[..] {
            return Some(match params[only].name {
                Some(name) if args.iter().any(|a| a.name.is_some()) => NearMiss {
                    rank: 5,
                    reason: format!("this overload needs the argument `{}`", name.name),
                },
                _ => count_miss(required, args.len(), "exactly"),
            });
        }

        if !missing.is_empty() || self.proc(proc).is_poly {
            return None;
        }

        self.argument_near_miss(proc, args, &slots, span)
    }

    /// The miss of the one argument of a non-polymorphic `proc` that its parameter does not take.
    fn argument_near_miss(
        &mut self,
        proc: ProcId,
        args: &[CallArg],
        slots: &[Slot],
        span: Span,
    ) -> Option<NearMiss> {
        let header = self.proc(proc).lit.header.clone();
        // A declaration the language rejects cannot take any call: say what is wrong with it.
        let sig = match self.signature(proc, span) {
            Ok(sig) => sig,
            Err(declaration) => {
                return Some(NearMiss {
                    rank: 0,
                    reason: declaration.message,
                });
            }
        };
        let is_macro = self.proc(proc).is_macro;
        let runtime = (0..header.params.len()).filter(|&i| !header.params[i].baked);
        let mut miss = None;

        for (k, i) in runtime.enumerate() {
            let param = sig.params.get(k)?;
            let taken = match &slots[i] {
                Slot::Arg(a) | Slot::Spread(a) => vec![(*a, param.ty)],
                Slot::Variadic(list) if !sig.c_varargs && !param.variadic => {
                    list.iter().map(|&a| (a, param.ty)).collect()
                }
                _ => Vec::new(),
            };

            for (a, ty) in taken {
                if self.arg_cost(&args[a], ty, is_macro).is_ok() {
                    continue;
                }

                // A second argument that misses is more than a near miss.
                if miss.is_some() {
                    return None;
                }

                let from = args[a].op.as_ref()?.ty();

                miss = Some(self.type_near_miss(from, ty)?);
            }
        }

        miss
    }

    /// Why a value of type `given` is not taken where `wanted` is: only when the two are a
    /// pointer level apart, one reaches the other through an `#as` base (or would, if a `using`
    /// member had `#as`), or both are numbers.
    pub(in crate::sema) fn type_near_miss(
        &mut self,
        given: TypeId,
        wanted: TypeId,
    ) -> Option<NearMiss> {
        let (given_levels, given_base) = self.peel_pointers(given);
        let (wanted_levels, wanted_base) = self.peel_pointers(wanted);
        let (given_name, wanted_name) = (self.ty.types.name(given), self.ty.types.name(wanted));

        if given_base == wanted_base && given_levels != wanted_levels {
            return Some(NearMiss {
                rank: 1,
                reason: format!(
                    "this overload wants `{wanted_name}`, `{given_name}` was given: the pointer levels differ"
                ),
            });
        }

        if given_base != wanted_base && self.has_as_base(given_base, wanted_base) {
            return Some(NearMiss {
                rank: 2,
                reason: format!(
                    "this overload wants `{wanted_name}`, `{given_name}` was given: `{}` has it as an `#as` base",
                    self.ty.types.name(given_base)
                ),
            });
        }

        if let Some(name) = self
            .member_without_as(given_base, Wanted::Type(wanted_base))
            .and_then(|member| member.name)
        {
            return Some(NearMiss {
                rank: 2,
                reason: format!(
                    "this overload wants `{wanted_name}`, `{given_name}` was given: `{name}` has `using` but not the `#as` that converts"
                ),
            });
        }

        let number = |s: &Self, t: TypeId| {
            matches!(
                s.ty.types.kind(t),
                TypeKind::Int { .. } | TypeKind::Float { .. }
            )
        };

        if given_levels == 0
            && wanted_levels == 0
            && given_base != wanted_base
            && number(self, given_base)
            && number(self, wanted_base)
        {
            return Some(NearMiss {
                rank: 3,
                reason: format!(
                    "this overload wants the number type `{wanted_name}`, `{given_name}` was given"
                ),
            });
        }

        None
    }

    /// How many pointers `ty` has, and the type under them.
    fn peel_pointers(&self, ty: TypeId) -> (usize, TypeId) {
        let mut levels = 0;
        let mut under = ty;

        while let Some(inner) = self.ty.types.pointee(under) {
            levels += 1;
            under = inner;
        }

        (levels, under)
    }
}

/// A reason the candidate gave itself: a literal argument the parameter's type cannot take, with
/// the member that did not fit, an array of a kind its pattern does not take, what its `#modify`
/// turned the arguments down for, or what a metaprogram report made while building the
/// arguments' types said.
fn own_reason(error: &Diagnostic) -> Option<NearMiss> {
    if error.code == Code::MetaprogramReport {
        return Some(NearMiss {
            rank: 0,
            reason: error.message.clone(),
        });
    }

    let literal = error.data == Data::Argument(ArgumentFault::CannotInferBecause);
    let array_kind = error.data == Data::Argument(ArgumentFault::ArrayKind);

    (literal || array_kind || error.code == Code::ModifyRejectedArguments).then(|| NearMiss {
        rank: 3,
        reason: error.message.clone(),
    })
}

/// The argument a polymorphic candidate did not take while or after binding its variables.
fn poly_mismatch(is_poly: bool, error: &Diagnostic) -> Option<NearMiss> {
    // After the reasons a candidate states itself, such as what its `#modify` rejected.
    (is_poly && error.code == Code::CallMismatch).then(|| NearMiss {
        rank: 4,
        reason: format!("this overload does not take them: {}", error.message),
    })
}

/// A candidate that takes one argument more or fewer than the call passes.
fn count_miss(takes: usize, given: usize, bound: &str) -> NearMiss {
    let noun = if takes == 1 {
        "argument"
    } else {
        "arguments"
    };
    let reason = if given < takes {
        format!("this overload takes {takes} {noun}, one more than the {given} given")
    } else {
        format!("this overload takes {bound} {takes} {noun}, one fewer than the {given} given")
    };

    NearMiss {
        rank: 4,
        reason,
    }
}
