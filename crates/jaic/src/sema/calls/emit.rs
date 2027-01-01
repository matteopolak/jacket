//! Emitting a resolved call: argument operands, variadics, defaults and indirect calls.

use super::slots::{SlotParam, assign_slots};
use super::{
    Arc, ArrayKind, CallArg, CallSite, Candidate, Compiler, Diagnostic, E, FnCtx, Operand, OwnType,
    ProcTarget, ProcTypeParams, Result, ScopeId, Signature, Slot, Span, Ty, TypeId, TypeKind,
    Value, ast, c_vararg_promote, err, ir, procs,
};
use crate::diagnostics::Code;
use crate::sema::TypeState;
use crate::sema::convert::{Conversion, Facts};
use crate::sema::lower::Origin;
use crate::sema::typed::{Place, SortedArg, TypedCall, Unit};
use crate::source::{Applicability, Suggestion};

impl Compiler {
    /// Emit a resolved call, recording which of its results are `#must`.
    pub(super) fn emit_call(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        c: Candidate,
        args: Vec<CallArg>,
        site: CallSite,
    ) -> Result<Operand> {
        let CallSite {
            node,
            span,
        } = site;
        let proc = c.proc;
        let header = self.proc(proc).lit.header.clone();
        let must: Vec<bool> = header.returns.iter().map(|r| r.must).collect();
        let name = self.proc(proc).name;
        let is_macro = self.proc(proc).is_macro;
        let variant = if is_macro || header.returns.len() != 1 {
            None
        } else {
            self.isa_variant_passed_as_base(&c, &args, span)?
        };
        let lifetime_call = !f.type_only && f.lifetimes.is_some();

        if lifetime_call && let Some(record) = &mut f.lifetimes {
            use crate::ide::lifetimes::{LifetimeArgument, LifetimeOperand};
            let mut mapped = Vec::with_capacity(args.len());

            for (formal, slot) in c.slots.iter().enumerate() {
                let indices: &[usize] = match slot {
                    Slot::Arg(i) | Slot::Spread(i) => std::slice::from_ref(i),
                    Slot::Variadic(list) => list,
                    Slot::Default => &[],
                };

                for &i in indices {
                    mapped.push(LifetimeArgument {
                        formal,
                        ty: args[i].op.as_ref().map_or(TypeId::VOID, Operand::ty),
                        constant: None,
                        span: args[i].span,
                        operand: args[i]
                            .op
                            .as_ref()
                            .map_or(LifetimeOperand::Other, LifetimeOperand::of),
                        named: args[i].name.is_some(),
                        spread: args[i].spread,
                    });
                }
            }

            record
                .calls
                .push(crate::ide::lifetimes::LifetimeCallRecording {
                    args: mapped,
                    memory: None,
                    parameter_spans: header.params.iter().map(|p| p.span).collect(),
                });
        }

        let grows = lifetime_call && self.proc_has_note(proc, crate::sema::GROWS_ARRAY_NOTE);
        // A call a rule reads (a `@UseResult` procedure) is summed up before its arguments are
        // consumed.
        let watched = self.marks_wants_call(proc, span).then(|| {
            (
                self.summarize_call(&args),
                self.proc_has_note(proc, "Locks"),
            )
        });
        let place = self.typed_place(f, scope);
        // Each expansion of a macro is checked in a frame of its own.
        let expansion = place
            .filter(|_| is_macro)
            .map(|place| self.meta.typed.new_expansion(place.unit, proc));
        let typed = match node.zip(place) {
            Some((node, place)) => Some((
                node,
                place,
                TypedCall {
                    callee: proc,
                    args: self.sorted_args(&c, &args, span)?,
                    expansion,
                },
            )),
            None => None,
        };
        let result = self.emit_call_inner(f, scope, c, args, expansion.or(f.typed), span);

        if result.is_ok()
            && let Some((node, place, call)) = typed
        {
            self.meta.typed.record_call(place, node, call, f.type_only);
        }

        if let (Some(((by_pointer, first), locks)), Ok(op)) = (watched, &result) {
            self.marks_call(
                span,
                crate::ide::marks::Discard {
                    returns: !header.returns.is_empty(),
                    by_pointer,
                    locks,
                    same_type: first == Some(op.ty()),
                },
            );
        }

        if lifetime_call && let Some(record) = &mut f.lifetimes {
            use crate::ide::lifetimes::{LifetimeEvent, LifetimeOperand};
            let call = record.calls.pop().expect("selected call frame");
            let memory = call.memory;
            let args = call.args;

            if result.is_ok() {
                if grows
                    && let Some(arg) = args.iter().find(|a| a.formal == 0)
                    && let LifetimeOperand::Value(region) = arg.operand
                    && record.resizable.contains_key(&region)
                {
                    record.push(
                        f.b.current,
                        LifetimeEvent::Grow {
                            region,
                            ty: record.resizable[&region],
                            span,
                        },
                    );
                }

                record.push(
                    f.b.current,
                    LifetimeEvent::Call {
                        callee: proc,
                        memory,
                        args: args.into(),
                        span,
                        expands: is_macro,
                        results: match &result {
                            Ok(Operand::Multi(ops)) => ops
                                .iter()
                                .enumerate()
                                .filter_map(|(i, op)| {
                                    LifetimeOperand::result(op).map(|(v, t)| (i, v, t))
                                })
                                .collect(),
                            Ok(op) => LifetimeOperand::result(op)
                                .map_or_default(|(v, t)| [(0, v, t)].into()),
                            Err(_) => Box::default(),
                        },
                    },
                );
            }
        }

        let result = match (result, variant) {
            (
                Ok(Operand::Value {
                    ty,
                    val,
                }),
                Some((variant, base)),
            ) if ty == base => Ok(Operand::Value {
                ty: variant,
                val,
            }),
            (result, _) => result,
        };

        self.pr.last_call_must = must.iter().any(|&m| m).then_some((span, name, must));
        result
    }

    /// What each parameter of the candidate receives, by the arguments as written. `None` for a
    /// C varargs procedure, which gathers none of them, and when checking made one up.
    pub(super) fn sorted_args(
        &mut self,
        c: &Candidate,
        args: &[CallArg],
        span: Span,
    ) -> Result<Option<Box<[SortedArg]>>> {
        let header = self.proc(c.proc).lit.header.clone();
        let params = &header.params;
        // Only a variadic parameter needs the signature, for the type it gathers.
        let sig = if params.iter().any(|p| p.variadic) {
            Some(self.signature(c.proc, span)?)
        } else {
            None
        };

        if sig.as_ref().is_some_and(|sig| sig.c_varargs) {
            return Ok(None);
        }

        let mut sorted = Vec::with_capacity(c.slots.len());
        let mut runtime = 0;

        for (i, (slot, param)) in c.slots.iter().zip(params).enumerate() {
            let written = |a: &usize| args[*a].written;
            let gathered: &[usize] = match slot {
                Slot::Variadic(list) => list,
                Slot::Arg(a) if param.variadic => std::slice::from_ref(a),
                _ => &[],
            };
            let defaulted = matches!(slot, Slot::Default) && param.default.is_some();
            let entry = match slot {
                Slot::Spread(a) => written(a).map(|at| SortedArg::Spread {
                    at,
                    own: args[*a].op.as_ref().map_or(TypeId::VOID, Operand::ty),
                }),
                _ if param.variadic && !defaulted => {
                    let element = match sig.as_ref().and_then(|sig| sig.params.get(runtime)) {
                        Some(pack) if !param.baked => {
                            self.ty.jai_variadic_element(pack.ty, span)?
                        }
                        _ => TypeId::VOID,
                    };

                    Some(SortedArg::Varargs {
                        element,
                        // A made up argument (an interpolation hole) is not in the program.
                        written: gathered.iter().filter_map(written).collect(),
                    })
                }
                Slot::Arg(a) => written(a).map(SortedArg::Written),
                _ if defaulted => Some(SortedArg::Default(i as u32)),
                _ => None,
            };
            let Some(entry) = entry else {
                return Ok(None);
            };

            runtime += usize::from(!param.baked);
            sorted.push(entry);
        }

        Ok(Some(sorted.into()))
    }

    /// `pa + pb` on `#type,isa` variants of a base type calls the base's operator, and a result
    /// of exactly the base type is cast back up: the variant and base of such a call, one of whose
    /// parameters of the base type takes a variant. A procedure written for the variant says
    /// what it returns itself.
    fn isa_variant_passed_as_base(
        &mut self,
        c: &Candidate,
        args: &[CallArg],
        span: Span,
    ) -> Result<Option<(TypeId, TypeId)>> {
        let passed: Vec<Option<(TypeId, TypeId)>> = args
            .iter()
            .map(|a| {
                let ty = a.op.as_ref()?.ty();

                match self.ty.types.kind(ty) {
                    TypeKind::Distinct(d) if self.ty.types.distincts[d.0 as usize].isa => {
                        Some((ty, self.ty.types.distincts[d.0 as usize].base))
                    }
                    _ => None,
                }
            })
            .collect();

        if passed.iter().all(Option::is_none) {
            return Ok(None);
        }

        let sig = self.signature(c.proc, span)?;

        Ok(self.runtime_slots(c, &sig).find_map(|(param, slot)| {
            let indices: &[usize] = match slot {
                Slot::Arg(i) | Slot::Spread(i) => std::slice::from_ref(i),
                Slot::Variadic(list) => list,
                Slot::Default => &[],
            };

            indices
                .iter()
                .find_map(|&i| passed[i].filter(|&(_, base)| base == param.ty))
        }))
    }

    /// Whether an argument may be changed through a pointer, and the type of the first.
    fn summarize_call(&self, args: &[CallArg]) -> (bool, Option<TypeId>) {
        let by_pointer = args.iter().any(|a| {
            a.spread
                || a.op
                    .as_ref()
                    .is_none_or(|o| self.ty.types.is_pointer(o.ty()))
        });

        (
            by_pointer,
            args.first().and_then(|a| a.op.as_ref()).map(Operand::ty),
        )
    }

    pub(super) fn emit_call_inner(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        c: Candidate,
        args: Vec<CallArg>,
        expansion: Option<Place>,
        span: Span,
    ) -> Result<Operand> {
        let proc = c.proc;
        // Taken first: nothing this call lowers may take it, and a macro has no call to mark.
        let hint = std::mem::take(&mut f.call_hint);

        if self.proc(proc).is_macro {
            return self.expand_macro(f, scope, &c, args, expansion, span);
        }

        let header = self.proc(proc).lit.header.clone();
        let sig = self.signature(proc, span)?;

        // Intrinsics expand inline.
        if header.flags.intrinsic()
            && !self.proc(proc).lit.has_body()
            && super::procs::llvm_intrinsic(&header).is_none()
        {
            return self.emit_intrinsic(f, proc, (&sig, &header), &c.slots, args, span);
        }

        // The context, the arguments and an address for each result that needs one.
        let mut values = Vec::with_capacity(1 + sig.params.len() + sig.returns.len());

        if sig.has_context {
            let Some(ctx) = f.current_context() else {
                return err(
                    Code::CallCannotWithoutContext,
                    span,
                    format!(
                        "cannot call `{}` without a context (use push_context in #c_call code)",
                        self.proc(proc).name
                    ),
                );
            };

            values.push(ctx);
        }

        // Foreign code reads what it is given as it likes. (A procedure of the compiler's own is
        // declared without a body too; those say what they read when they are bound.)
        let foreign = header.foreign.is_some();
        let mut k = 0;
        let mut c_vararg_values = Vec::new();
        // The aggregate layout of each variadic argument that travels as one (a struct, or a wide
        // `float128` or `long double`).
        let mut c_vararg_layouts: Vec<Option<ir::AggLayout>> = Vec::new();

        for (i, slot) in c.slots.iter().enumerate() {
            if header.params[i].baked {
                continue;
            }

            let param = sig.params[k].clone();

            k += 1;

            if sig.c_varargs && param.variadic {
                if let Slot::Variadic(list) = slot {
                    for &a in list {
                        let op = self.arg_operand(f, &args[a], None)?;
                        let op = self.settle_untyped(op, None);
                        let op = c_vararg_promote(self, f, op, span)?;

                        self.note_opened(op.ty());

                        // A 16-byte scalar or a struct travels by value, as its layout.
                        let by_value = self.ty.types.is_wide(op.ty())
                            || (matches!(self.ty.types.kind(op.ty()), TypeKind::Struct(_))
                                && self.size_of(op.ty(), span)? > 0);
                        let layout = if by_value {
                            Some(self.agg_layout(op.ty(), span)?)
                        } else {
                            None
                        };
                        let (_, v) = self.rvalue(f, op, span)?;

                        c_vararg_values.push(v);
                        c_vararg_layouts.push(layout);
                    }
                }

                continue;
            }

            if foreign {
                self.note_opened(param.ty);
            }

            let v = self.param_value(f, &sig, &param, slot, &args, span)?;

            values.push(v);
        }

        // Out-pointers for memory-class results, before any variadic argument.
        let mut outs = Vec::with_capacity(sig.returns.len());

        let mut free = self.result_registers();

        for &rt in &sig.returns {
            if self.result_in_memory(&mut free, rt) {
                let size = self.size_of(rt, span)?;
                let align = self.align_of(rt, span)?;
                let out = f.b.alloca(size, align);

                values.push(out);
                outs.push(Some(out));
            } else {
                outs.push(None);
            }
        }

        values.extend(c_vararg_values.iter().copied());
        let target = self.proc_func(proc, span)?;
        let callee = match target {
            ProcTarget::Func(id) => ir::Callee::Func(id),
            ProcTarget::Foreign(id) if !sig.c_varargs => ir::Callee::Foreign(id),
            // A variadic call site has its own signature: the actual argument classes follow
            // the declared ones.
            ProcTarget::Foreign(id) => {
                let mut ir_sig = self.ir_sig(sig.ty, span)?;

                if c_vararg_layouts.iter().any(Option::is_some) {
                    // The variadic arguments follow the fixed ones in `c_abi.params`, as in the
                    // signature.
                    let fixed = ir_sig.params.len();
                    let abi = ir_sig.c_abi.get_or_insert_with(Default::default);

                    abi.params.resize(fixed, None);
                    abi.params.extend(c_vararg_layouts.iter().cloned());
                }

                record_vararg_types(f, &mut ir_sig, &c_vararg_values);
                let fp = f.b.foreign_addr(id);

                ir::Callee::Indirect(fp, Box::new(ir_sig))
            }
        };
        let returns = self.ir_returns(&sig.returns);
        let results = f.b.call_hinted(callee, values, &returns, hint);

        Ok(self.call_results(f, &sig.returns, results, outs, &sig.return_callables))
    }

    pub(super) fn call_results(
        &mut self,
        f: &mut FnCtx,
        returns: &[TypeId],
        results: ir::Vals,
        outs: Vec<Option<ir::Val>>,
        callables: &[Option<Arc<ProcTypeParams>>],
    ) -> Operand {
        let mut regs = results;
        let mut values = returns.iter().enumerate().map(|(i, &rt)| {
            let v = match outs[i] {
                // An aggregate's value is its address; a scalar past the result registers is
                // read back from where the callee wrote it.
                Some(out) => match self.ir_ty(rt) {
                    Some(t) => f.b.load(t, out),
                    None => out,
                },
                // A `void` result has no register; its value is an empty slot.
                None if rt == TypeId::VOID => f.b.alloca(1, 1),
                None => regs.next().unwrap(),
            };

            Operand::Value {
                ty: rt,
                val: v,
            }
            .with_callable(callables.get(i).cloned().flatten())
        });

        match values.len() {
            0 => Operand::Void,
            1 => values.next().expect("one result"),
            _ => Operand::Multi(values.collect()),
        }
    }

    /// Check (if deferred) and convert an argument for a parameter of type `ty`.
    pub(super) fn arg_operand(
        &mut self,
        f: &mut FnCtx,
        arg: &CallArg,
        ty: Option<TypeId>,
    ) -> Result<Operand> {
        if let Some(op) = &arg.op {
            Ok(match ty {
                Some(ty) => self.ty.seen_by(op.clone(), ty),
                None => op.clone(),
            })
        } else {
            let expr = arg.expr.as_ref().unwrap();
            self.check_expr(f, arg.scope, expr, ty)
        }
    }

    pub(super) fn param_value(
        &mut self,
        f: &mut FnCtx,
        sig: &Signature,
        param: &procs::ParamInfo,
        slot: &Slot,
        args: &[CallArg],
        span: Span,
    ) -> Result<ir::Val> {
        let value = self.param_value_inner(f, sig, param, slot, args, span)?;

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
            && let Some(call) = record.calls.last_mut()
            && let Some(formal) = call.parameter_spans.iter().position(|s| *s == param.span)
        {
            if !call.args.iter().any(|a| a.formal == formal) {
                call.args.push(crate::ide::lifetimes::LifetimeArgument {
                    formal,
                    ty: param.ty,
                    constant: None,
                    span: param.span,
                    operand: crate::ide::lifetimes::LifetimeOperand::Value(value),
                    named: false,
                    spread: false,
                });
            }

            for arg in call.args.iter_mut().filter(|a| a.formal == formal) {
                arg.operand = crate::ide::lifetimes::LifetimeOperand::Value(value);
                arg.ty = param.ty;
            }
        }

        Ok(value)
    }

    fn param_value_inner(
        &mut self,
        f: &mut FnCtx,
        sig: &Signature,
        param: &procs::ParamInfo,
        slot: &Slot,
        args: &[CallArg],
        span: Span,
    ) -> Result<ir::Val> {
        if param.discard {
            // `#discard`: the argument (or default) is typechecked, never evaluated.
            return self.zero_param(f, param.ty, span);
        }

        let op = match slot {
            Slot::Arg(a) if param.ty == TypeId::CODE && args[*a].op.is_none() => {
                self.code_arg_operand(f, &args[*a])?
            }
            Slot::Arg(a) | Slot::Spread(a) => {
                let op = self.arg_operand(f, &args[*a], Some(param.ty))?;

                if self.classify(op.ty(), Facts::argument(false), param.ty)
                    == Some(Conversion::ArgumentDeref)
                {
                    let (_, p) = self.rvalue(f, op, args[*a].span)?;

                    Operand::Place {
                        ty: param.ty,
                        addr: p,
                    }
                } else {
                    self.convert(f, op, param.ty, args[*a].site())?
                }
            }
            Slot::Default => {
                if param.variadic && param.default.is_none() {
                    // Empty variadic: a zero view.
                    return Ok(self.empty_view(f));
                }

                let d = param.default.clone().unwrap();
                let op = if let E::CallerLocation = &d.kind {
                    if let Some(first) = args.first()
                        && (span.file.0 as usize) < self.src.sources.len()
                    {
                        let (line, col) = self.src.sources.get(span.file).line_col(span.start);
                        let key = (span.file.0, line, col);
                        let first = first.expr.as_ref().map_or(first.span, ast::Expr::extent);

                        self.pr.first_arguments.insert(key, first);
                    }

                    self.location_operand(f, span)?
                } else {
                    // Recorded in the callee's signature scope, whichever call checks it.

                    let place = self
                        .typed_wanted(f.expression_code)
                        .then(|| Place::root(Unit::Scope(sig.scope)));

                    self.checking_at(f, place, |compiler, f| {
                        compiler.check_expr(f, sig.scope, &d, Some(param.ty))
                    })?
                };

                self.convert(f, op, param.ty, &d)?
            }
            Slot::Variadic(list) => return self.variadic_pack(f, param.ty, args, list, span),
        };

        if self.is_memory_type(param.ty) {
            let (_, addr) = self.address_of(f, op, span)?;
            Ok(addr)
        } else {
            let (_, v) = self.rvalue(f, op, span)?;
            Ok(v)
        }
    }

    /// An unchecked argument for a `Code` parameter: its expression as code, unless that is
    /// a `Code` value already.
    fn code_arg_operand(&mut self, f: &mut FnCtx, arg: &CallArg) -> Result<Operand> {
        let Some(expr) = &arg.expr else {
            return self.arg_operand(f, arg, Some(TypeId::CODE));
        };

        match self.check_expr_no_emit(arg.scope, expr) {
            Ok(op) if op.ty() == TypeId::CODE => self.arg_operand(f, arg, Some(TypeId::CODE)),
            _ => {
                let body = Arc::new(super::baking::code_body_of_arg(expr));

                Ok(Operand::Const {
                    ty: TypeId::CODE,
                    value: Value::Code(self.add_code(body, arg.scope)),
                    untyped: false,
                    origin: Origin::Computed,
                })
            }
        }
    }

    /// The view a Jai variadic parameter of type `param_ty` (`[] T`) receives for the
    /// arguments `list`, stored in the caller's frame.
    fn variadic_pack(
        &mut self,
        f: &mut FnCtx,
        param_ty: TypeId,
        args: &[CallArg],
        list: &[usize],
        span: Span,
    ) -> Result<ir::Val> {
        if let Some(&a) = list.iter().find(|&&a| args[a].spread) {
            return Err(Box::new(self.spread_with_other_arguments(args[a].span)));
        }

        let elem = self.ty.jai_variadic_element(param_ty, span)?;
        let size = self.size_of(elem, span)?;
        let align = self.align_of(elem, span)?;
        let n = list.len() as u64;
        let base = f.b.alloca((size * n).max(1), align);

        for (i, &a) in list.iter().enumerate() {
            let op = if elem == TypeId::CODE && args[a].op.is_none() {
                self.code_arg_operand(f, &args[a])?
            } else {
                self.arg_operand(f, &args[a], Some(elem))?
            };
            let op = self.convert(f, op, elem, args[a].site())?;
            let (_, v) = self.rvalue(f, op, span)?;
            let at = f.b.ptr_offset(base, size * i as u64);

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                record.stack_subplaces.push(at);
            }

            self.store_value(f, elem, at, v, span)?;
        }

        let view = self.view_slot(f);
        let count = f.b.iconst(Ty::I64, n);

        f.b.store(Ty::I64, view, count);
        let dp = self.view_data_at(f, view);

        f.b.store(Ty::Ptr, dp, base);
        Ok(view)
    }

    /// An all-zero value of a parameter type, passed where an argument is discarded.
    pub(super) fn zero_param(&mut self, f: &mut FnCtx, ty: TypeId, span: Span) -> Result<ir::Val> {
        if self.is_memory_type(ty) {
            let size = self.size_of(ty, span)?;
            let align = self.align_of(ty, span)?;
            let slot = f.b.alloca(size.max(1), align);

            f.b.zero(slot, size);

            return Ok(slot);
        }

        // Memory types returned above; only `void` is left without a scalar type, and a discarded
        // `void` parameter is a word of zero.
        let t = self.ir_ty(ty).unwrap_or(Ty::I64);

        Ok(if t.is_float() {
            f.b.fconst(t, 0.0)
        } else {
            f.b.iconst(t, 0)
        })
    }

    /// Assign the arguments of a call through a procedure value of type `pt` to its parameters.
    /// Names and defaults come from the header the value was written with (`info`); without one
    /// only positional arguments are possible. The arguments for a C ellipsis come back as one
    /// more slot after the parameters.
    ///
    /// ```text
    /// g := (a: int, rest: ..int) {};   g(1, 2, 3)  ->  [Arg(0), Variadic([1, 2])]
    /// ```
    pub(super) fn indirect_slots(
        pt: &crate::types::ProcType,
        info: Option<&ProcTypeParams>,
        args: &[CallArg],
        span: Span,
    ) -> Result<Vec<Slot>> {
        let mut params: Vec<SlotParam> = (0..pt.params.len())
            .map(|i| SlotParam {
                name: info.and_then(|info| info.names.get(i).copied().flatten().map(|n| n.name)),
                variadic: pt.variadic == Some(i),
            })
            .collect();

        if pt.c_varargs {
            params.push(SlotParam {
                name: None,
                variadic: true,
            });
        }

        assign_slots(&params, args, &[], span)
    }

    /// One argument of a call through a procedure value, converted to its parameter type.
    fn indirect_value(
        &mut self,
        f: &mut FnCtx,
        arg: &CallArg,
        param_ty: TypeId,
        span: Span,
    ) -> Result<ir::Val> {
        let op = self.arg_operand(f, arg, Some(param_ty))?;
        let op = self.convert(f, op, param_ty, arg.site())?;

        Ok(if self.is_memory_type(param_ty) {
            self.address_of(f, op, span)?.1
        } else {
            self.rvalue(f, op, span)?.1
        })
    }

    pub(super) fn call_indirect(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        callee: ir::Val,
        parameters: Option<Arc<ProcTypeParams>>,
        args: Vec<CallArg>,
        span: Span,
    ) -> Result<Operand> {
        let TypeKind::Proc(pt) = self.ty.types.kind(ty).clone() else {
            return err(
                Code::CallCannotValueType,
                span,
                format!("cannot call a value of type {}", self.ty.types.name(ty)),
            );
        };
        let declaration = parameters.as_ref().and_then(|p| p.declaration.clone());
        let result_parameters = parameters
            .as_ref()
            .map_or_default(|info| info.returns.clone());

        if parameters.is_none() && args.iter().any(|arg| arg.name.is_some()) {
            return Err(Box::new(
                Diagnostic::new(
                    Code::CallNamedArguments,
                    span,
                    "this procedure value does not name its parameters, so arguments cannot be named",
                )
                .with_help("pass the arguments by position"),
            ));
        }

        if pt.c_call {
            for &ty in &pt.params {
                self.note_opened(ty);
            }
        }

        let slots = Self::indirect_slots(&pt, parameters.as_deref(), &args, span)
            .map_err(|d| self.with_type_note(*d, ty))?;

        if let Some(info) = &parameters {
            self.ide_note_value_named_args(&info.names, &pt.params, &slots, &args);
        }

        let mut mapped = Vec::new();
        let allocator = f.lifetimes.is_some()
            && !f.type_only
            && self
                .preload_type(crate::sema::PreludeType::Allocator, span)
                .ok()
                .and_then(|t| self.ty.types.as_struct(t))
                .is_some_and(|st| {
                    self.ty.types.struct_info(st).fields.iter().any(|field| {
                        field.name.is_some_and(|n| n.as_str() == "proc") && field.ty == ty
                    })
                });
        let mut values = Vec::new();

        if !pt.no_context {
            // Without a context (e.g. inside #c_call code) the callee receives null.
            let ctx = match f.current_context() {
                Some(c) => c,
                None => f.b.iconst(Ty::Ptr, 0),
            };

            values.push(ctx);
        }

        for (i, &param_ty) in pt.params.iter().enumerate() {
            let pack = pt.variadic == Some(i);
            let (value, anchor) = match &slots[i] {
                Slot::Variadic(list) => (
                    self.variadic_pack(f, param_ty, &args, list, span)?,
                    Some(&args[list[0]]),
                ),
                Slot::Arg(a) | Slot::Spread(a) => (
                    self.indirect_value(f, &args[*a], param_ty, span)?,
                    Some(&args[*a]),
                ),
                Slot::Default => {
                    match parameters
                        .as_ref()
                        .and_then(|info| info.defaults[i].as_ref().map(|d| (d.clone(), info.scope)))
                    {
                        Some((default, _)) if matches!(default.kind, E::CallerLocation) => {
                            let op = self.location_operand(f, span)?;
                            let op = self.convert(f, op, param_ty, &default)?;

                            (
                                if self.is_memory_type(param_ty) {
                                    self.address_of(f, op, span)?.1
                                } else {
                                    self.rvalue(f, op, span)?.1
                                },
                                None,
                            )
                        }
                        Some((default, scope)) => {
                            let arg = CallArg {
                                name: None,
                                spread: false,
                                span: default.span,
                                expr: Some(default),
                                op: None,
                                scope,
                                written: None,
                                own: OwnType::Unknown,
                            };
                            (self.indirect_value(f, &arg, param_ty, span)?, None)
                        }
                        None if pack => {
                            // Empty variadic: a zero view.
                            (self.empty_view(f), None)
                        }
                        None => {
                            let mut d = Diagnostic::new(
                                Code::ArgumentCount,
                                span,
                                format!("missing argument {}", i + 1),
                            );

                            if let Some(name) = parameters
                                .as_ref()
                                .and_then(|info| info.names[i].map(|n| n.name))
                            {
                                d = d.with_label(format!("no value for parameter `{name}`"));
                            }

                            return Err(self.with_type_note(d, ty));
                        }
                    }
                }
            };

            values.push(value);

            if f.lifetimes.is_some() && !f.type_only {
                mapped.push(crate::ide::lifetimes::LifetimeArgument {
                    formal: i,
                    ty: param_ty,
                    constant: None,
                    span: anchor.map_or(span, |arg| arg.span),
                    operand: crate::ide::lifetimes::LifetimeOperand::Value(value),
                    named: anchor.is_some_and(|arg| arg.name.is_some()),
                    spread: anchor.is_some_and(|arg| arg.spread),
                });
            }
        }

        let mut sig = self.ir_sig(ty, span)?;
        let ellipsis = match slots.get(pt.params.len()) {
            Some(Slot::Variadic(list)) => list.clone(),
            Some(Slot::Arg(a) | Slot::Spread(a)) => vec![*a],
            _ => Vec::new(),
        };

        if let Some(&a) = ellipsis.iter().find(|&&a| args[a].spread) {
            return err(
                Code::CallMismatch,
                args[a].span,
                "a runtime spread cannot determine a C variadic ABI",
            );
        }

        for arg in ellipsis.iter().map(|&a| &args[a]) {
            let op = self.arg_operand(f, arg, None)?;
            let op = self.settle_untyped(op, None);
            let op = c_vararg_promote(self, f, op, span)?;
            let (_, v) = self.rvalue(f, op, span)?;

            sig.params.push(f.b.val_ty(v));
            values.push(v);
        }

        let mut outs = Vec::new();

        let mut free = self.result_registers();

        for &rt in &pt.returns {
            if self.result_in_memory(&mut free, rt) {
                let size = self.size_of(rt, span)?;
                let align = self.align_of(rt, span)?;
                let out = f.b.alloca(size, align);

                values.push(out);
                outs.push(Some(out));
            } else {
                outs.push(None);
            }
        }

        let returns = sig.returns.clone();
        let results = f.b.call(
            ir::Callee::Indirect(callee, Box::new(sig)),
            values,
            &returns,
        );
        let result = self.call_results(f, &pt.returns, results, outs, &result_parameters);

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            let results = match &result {
                Operand::Multi(ops) => ops
                    .iter()
                    .enumerate()
                    .filter_map(|(i, op)| {
                        crate::ide::lifetimes::LifetimeOperand::result(op).map(|(v, t)| (i, v, t))
                    })
                    .collect(),
                op => crate::ide::lifetimes::LifetimeOperand::result(op)
                    .map_or_default(|(v, t)| vec![(0, v, t)]),
            };

            if let Some(declaration) = declaration
                && !declaration.notes.is_empty()
            {
                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::CallContract {
                        callee,
                        declaration,
                    },
                );
            }

            record.push(
                f.b.current,
                crate::ide::lifetimes::LifetimeEvent::IndirectCall {
                    callee,
                    ty,
                    args: mapped.into(),
                    results: results.into(),
                    allocator,
                    span,
                },
            );
        }

        Ok(result)
    }
}

impl TypeState {
    /// The checked representation of a Jai runtime pack, distinct from C ellipses.
    pub(in crate::sema) fn jai_variadic_element(&self, ty: TypeId, span: Span) -> Result<TypeId> {
        match *self.types.kind(ty) {
            TypeKind::Array {
                elem,
                kind: ArrayKind::View,
            } => Ok(elem),
            _ => err(
                Code::InternalError,
                span,
                "a Jai variadic pack requires an array-view parameter",
            ),
        }
    }
}

impl Compiler {
    /// Error when a call at `call_span` leaves one of its `#must` results unused; only the
    /// first `used` results are taken (0 for a call statement). Checked when the call's code
    /// is generated, so a violation inside never-expanded macro code is harmless.
    pub(in crate::sema) fn check_must_used(&mut self, call_span: Span, used: usize) -> Result<()> {
        let Some((span, name, must)) = self.pr.last_call_must.take() else {
            return Ok(());
        };

        if span != call_span {
            return Ok(());
        }

        if !must.iter().skip(used).any(|&m| m) {
            return Ok(());
        }

        let mut d = Diagnostic::new(
            Code::CallResultMarked,
            call_span,
            format!("the result of `{name}` is marked #must and cannot be discarded"),
        );

        if used > 0 {
            return Err(Box::new(d.with_help(format!(
                "`{name}` returns {} results: take all of them, using `_` for the ones you do not need",
                must.len()
            ))));
        }

        d = d.with_help(format!("or use the result: `result := {name}(...);`"));
        // `_ := f();` (`_, _ :=` for several results) is the way to drop a result on purpose,
        // written in front of a call that starts its statement.
        let text = &self.src.sources.get(call_span.file).text;
        let line_start = text
            .get(..call_span.start as usize)
            .and_then(|head| head.rfind('\n'))
            .map_or(0, |n| n + 1);
        let before = text
            .get(line_start..call_span.start as usize)
            .unwrap_or("x");

        if before.trim().is_empty() && !self.src.sources.snippet(call_span).is_empty() {
            let discard = vec!["_"; must.len()].join(", ");

            d = d.with_suggestion(
                Suggestion::insert(
                    format!("discard the result on purpose with `{discard} := ...`"),
                    call_span,
                    format!("{discard} := "),
                    Applicability::MaybeIncorrect,
                )
                .with_action("Discard the result with `_`"),
            );
        }

        Err(Box::new(d))
    }
}

/// Appends the IR types of a C variadic call's extra arguments to its signature. A type-only
/// probe skips it: its arguments may name values of the enclosing function, not of the probe.
fn record_vararg_types(f: &FnCtx, sig: &mut ir::Sig, values: &[ir::Val]) {
    if !f.type_only {
        sig.params.extend(values.iter().map(|&v| f.b.val_ty(v)));
    }
}
