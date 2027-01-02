//! Expanding `#expand` macro calls.

use super::{
    Arc, CallArg, Candidate, Compiler, E, EntityKind, FnCtx, MacroFrame, Operand, PreludeType,
    ProcId, Result, ScopeId, ScopeKind, Signature, Slot, Span, Sym, TypeId, Value, asm, ast, err,
    procs,
};
use crate::diagnostics::{Code, Diagnostic};
use crate::ide::Recorder;
use crate::ir::Val;
use crate::sema::SourceState;
use crate::sema::typed::Place;

/// What the `return` statements of a macro expansion have given so far.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Returned {
    /// No `return` has been checked yet.
    #[default]
    NothingYet,
    /// Values the program has when it runs, or none.
    Values,
    /// A macro, which the call expands to: it is applied during compilation.
    Macro(ProcId),
}

/// What the parameters of one macro expansion share.
#[derive(Clone, Copy)]
struct MacroCall<'a> {
    caller: ScopeId,
    mscope: ScopeId,
    sig: &'a Signature,
    args: &'a [CallArg],
    body: &'a ast::Block,
    header: &'a ast::ProcHeader,
    proc: ProcId,
    span: Span,
}

impl Compiler {
    /// Whether `scope` is inside an expansion a contextual type probe made.
    pub(crate) fn in_probed_expansion(&self, mut scope: ScopeId) -> bool {
        loop {
            if self.pr.probed_scopes.contains(&scope) {
                return true;
            }

            match self.scope(scope).parent {
                Some(parent) => scope = parent,
                None => return false,
            }
        }
    }

    /// Binds one parameter of a macro in the expansion scope.
    fn bind_macro_param(
        &mut self,
        f: &mut FnCtx,
        call: &MacroCall,
        i: usize,
        slot: &Slot,
        param: procs::ParamInfo,
    ) -> Result<()> {
        let mscope = call.mscope;
        let Some(name) = param.name else {
            return Ok(());
        };

        if param.discard {
            let e = self.add_const(mscope, name, param.span, Value::Int(0), TypeId::S64);

            self.pr.discard_params.insert(e);

            return Ok(());
        }

        if self.is_register_operand_type(param.ty, param.span) {
            return self.bind_register_macro_param(call, slot, name, &param);
        }

        if param.ty == TypeId::CODE {
            return self.bind_code_macro_param(f, call, slot, name, &param);
        }

        if param.ty == TypeId::SCOPE {
            return self.bind_scope_macro_param(f, call, slot, name, &param);
        }

        if self.bind_literal_macro_param(call, i, slot, name, &param)? {
            return Ok(());
        }

        self.bind_value_macro_param(f, call, i, slot, name, param)
    }

    /// An `#asm` register operand: the parameter names the caller's register.
    fn bind_register_macro_param(
        &mut self,
        call: &MacroCall,
        slot: &Slot,
        name: Sym,
        param: &procs::ParamInfo,
    ) -> Result<()> {
        let MacroCall {
            mscope,
            args,
            ..
        } = *call;
        let Slot::Arg(a) = slot else {
            return err(
                Code::CallRegisterOperandsNeedExplicit,
                param.span,
                "register operands need an explicit argument",
            );
        };
        let Some(expr) = &args[*a].expr else {
            return err(
                Code::InternalError,
                param.span,
                "register operands need a caller register",
            );
        };
        let Some((kind, addr)) = self.asm_reg_named(args[*a].scope, expr)? else {
            return err(
                Code::InternalError,
                args[*a].span,
                "expected an #asm register operand",
            );
        };
        // A general-purpose or mask register is a 64-bit local, so the parameter is
        // seen as such inside the body; only a vector register carries the marker type.
        let ty = if kind == asm::AsmReg::Vec {
            param.ty
        } else {
            TypeId::U64
        };
        let depth = self.scope(mscope).proc_depth;
        let entity = self.add_entity(
            mscope,
            name,
            param.span,
            EntityKind::Local {
                ty,
                addr,
                depth,
            },
            false,
        );

        self.pr.asm_regs.insert(entity, kind);
        Ok(())
    }

    /// A `Code` parameter: bound to the caller's code, or to a `Code` variable's value.
    fn bind_code_macro_param(
        &mut self,
        f: &mut FnCtx,
        call: &MacroCall,
        slot: &Slot,
        name: Sym,
        param: &procs::ParamInfo,
    ) -> Result<()> {
        let MacroCall {
            caller,
            mscope,
            sig,
            args,
            span,
            ..
        } = *call;
        // Code arguments are passed unevaluated, bound to the caller's scope.
        let code = match slot {
            Slot::Arg(a)
                if let Some(Operand::Const {
                    value: Value::Code(code),
                    ..
                }) = &args[*a].op =>
            {
                *code
            }
            Slot::Arg(a) => {
                let Some(expr) = args[*a].expr.clone() else {
                    return err(
                        Code::InternalError,
                        args[*a].span,
                        "Code parameter needs a code argument",
                    );
                };
                // A name of a `#code` constant passes that code; a name of a
                // `Code` variable passes its value.
                let mut runtime_code = false;
                let named = match &expr.kind {
                    E::Ident(..) | E::Member(..) => {
                        match self.check_expr_no_emit(args[*a].scope, &expr) {
                            Ok(Operand::Const {
                                value: Value::Code(code),
                                ..
                            }) => Some(code),
                            Ok(op) if op.ty() == TypeId::CODE => {
                                runtime_code = true;
                                None
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };

                match named {
                    Some(code) => code,
                    None if runtime_code => {
                        let v = self.param_value(f, sig, param, slot, args, span)?;
                        let addr = self.spill(f, param.ty, v, span)?;
                        let depth = self.scope(mscope).proc_depth;

                        self.add_entity(
                            mscope,
                            name,
                            param.span,
                            EntityKind::Local {
                                ty: param.ty,
                                addr,
                                depth,
                            },
                            false,
                        );

                        return Ok(());
                    }
                    None => {
                        let body = match &expr.kind {
                            E::Code(c, typed) => {
                                if *typed {
                                    self.check_typed_code(caller, c, expr.span)?;
                                }

                                c.clone()
                            }
                            _ => Arc::new(super::baking::code_body_of_arg(&expr)),
                        };
                        self.add_code(body, caller)
                    }
                }
            }
            Slot::Default
                if param
                    .default
                    .as_ref()
                    .is_some_and(|d| matches!(d.kind, E::CallerCode | E::Code(..))) =>
            {
                let d = param.default.as_ref().unwrap();

                match self.check_expr(f, sig.scope, d, Some(TypeId::CODE))? {
                    Operand::Const {
                        value: Value::Code(code),
                        ..
                    } => code,
                    _ => {
                        return err(
                            Code::InternalError,
                            d.span,
                            "the default of a Code parameter did not produce Code",
                        );
                    }
                }
            }
            // Any other default is an expression, which is the parameter's code as it is for an
            // argument, bound to the macro's own scope.
            Slot::Default if let Some(d) = &param.default => {
                self.add_code(Arc::new(ast::CodeBody::Expr(d.clone())), sig.scope)
            }
            _ => {
                return err(
                    Code::InternalError,
                    span,
                    "Code parameter needs an argument",
                );
            }
        };

        self.add_const(mscope, name, param.span, Value::Code(code), TypeId::CODE);
        Ok(())
    }

    /// A `Scope` parameter: the caller's scope for a `#scope_caller` default, or the scope a
    /// `Scope` argument names. It is a constant of the expansion; a `Scope` has no runtime form.
    fn bind_scope_macro_param(
        &mut self,
        f: &mut FnCtx,
        call: &MacroCall,
        slot: &Slot,
        name: Sym,
        param: &procs::ParamInfo,
    ) -> Result<()> {
        let MacroCall {
            caller,
            mscope,
            sig,
            args,
            span,
            ..
        } = *call;
        let (op, at) = match slot {
            Slot::Default => {
                let Some(default) = &param.default else {
                    return err(
                        Code::InternalError,
                        span,
                        format!("`{name}` needs a `Scope` argument"),
                    );
                };

                if matches!(default.kind, E::ScopeValue(ast::ScopeValue::Caller)) {
                    self.add_const(
                        mscope,
                        name,
                        param.span,
                        Value::Scope(caller),
                        TypeId::SCOPE,
                    );
                    return Ok(());
                }

                let op = self.check_expr(f, sig.scope, default, Some(TypeId::SCOPE))?;

                (op, default.span)
            }
            Slot::Arg(a) => {
                let arg = &args[*a];
                let op = match (&arg.op, &arg.expr) {
                    (Some(op), _) => op.clone(),
                    (None, Some(expr)) => {
                        self.check_expr(f, arg.scope, expr, Some(TypeId::SCOPE))?
                    }
                    (None, None) => {
                        return err(
                            Code::InternalError,
                            arg.span,
                            format!("`{name}` needs a `Scope` argument"),
                        );
                    }
                };

                (op, arg.span)
            }
            Slot::Variadic(_) | Slot::Spread(_) => {
                return crate::sema::lower::scope_at_runtime(param.span);
            }
        };
        let Operand::Const {
            value: Value::Scope(scope),
            ..
        } = op
        else {
            return err(
                Code::TypeMismatch,
                at,
                format!(
                    "`{name}` takes a `Scope`, but this is {}",
                    self.ty.types.name(op.ty())
                ),
            );
        };

        self.add_const(mscope, name, param.span, Value::Scope(scope), TypeId::SCOPE);
        Ok(())
    }

    /// A parameter that stays a constant inside the macro: `for_expansion`'s `flags`, or an
    /// untyped literal given for `$T`. Returns whether it bound the parameter.
    fn bind_literal_macro_param(
        &mut self,
        call: &MacroCall,
        i: usize,
        slot: &Slot,
        name: Sym,
        param: &procs::ParamInfo,
    ) -> Result<bool> {
        let MacroCall {
            mscope,
            args,
            header,
            span,
            ..
        } = *call;

        // A for_expansion's `flags` is a compile-time constant (`#assert(flags == 0)`).
        if let Slot::Arg(a) = slot
            && let Some(Operand::Const {
                value: value @ Value::Int(_),
                ..
            }) = &args[*a].op
            && self.preload_type(PreludeType::ForFlags, span).ok() == Some(param.ty)
        {
            self.add_const(mscope, name, param.span, value.clone(), param.ty);
            return Ok(true);
        }

        // `v: $T` given an untyped literal stays a literal inside the macro, so
        // `` `return ERR, v `` adapts `0` to the caller's (e.g. distinct) result type.
        if let Slot::Arg(a) = slot
            && let Some(Operand::Const {
                value,
                untyped: true,
                origin,
                ..
            }) = &args[*a].op
            && matches!(
                header.params[i].ty.as_ref().map(|t| &t.kind),
                Some(E::PolyVar { .. })
            )
        {
            let e = self.add_const(mscope, name, param.span, value.clone(), param.ty);

            let written = match origin {
                crate::sema::lower::Origin::Unsigned(w) => Some(*w),
                _ => None,
            };
            let entity = self.entity_mut(e);

            entity.untyped_const = true;
            entity.own_type = matches!(
                origin,
                crate::sema::lower::Origin::Run | crate::sema::lower::Origin::NamedRun
            );
            entity.complement = origin.is_complement();
            entity.written = written;

            return Ok(true);
        }

        Ok(false)
    }

    /// An ordinary parameter: a local holding the argument, plus the constant it is known to
    /// be when the argument is one the body never writes.
    fn bind_value_macro_param(
        &mut self,
        f: &mut FnCtx,
        call: &MacroCall,
        i: usize,
        slot: &Slot,
        name: Sym,
        param: procs::ParamInfo,
    ) -> Result<()> {
        let MacroCall {
            mscope,
            sig,
            args,
            body,
            header,
            proc,
            span,
            ..
        } = *call;
        let v = self.param_value(f, sig, &param, slot, args, span)?;
        let addr = if self.is_memory_type(param.ty) {
            v
        } else {
            self.spill(f, param.ty, v, span)?
        };
        let depth = self.scope(mscope).proc_depth;
        let e = self.add_entity(
            mscope,
            name,
            param.span,
            EntityKind::Local {
                ty: param.ty,
                addr,
                depth,
            },
            false,
        );

        // A named variable keeps its value on every path, and `assert` is `#no_debug`: its
        // arguments are built only where it fails.
        if !header.flags.no_debug() {
            self.debug_var(f, mscope, name, param.span, (param.ty, addr), 0);
        }

        if let Some(info) = &param.callable {
            self.pr.callable_entities.insert(e, info.clone());
        }

        // The argument's value when it is a constant: a literal or constant given, a
        // procedure, or a literal default (`var_name := "var"`).
        let constant = match slot {
            Slot::Arg(a) => match &args[*a].op {
                Some(Operand::Const {
                    value,
                    ty,
                    untyped,
                    ..
                }) => Some((value.clone(), *ty, *untyped)),
                Some(Operand::Procs(p)) if p.len() == 1 => {
                    Some((Value::Proc(p[0]), param.ty, false))
                }
                // A type argument (`gen(R = type_of(r))`): `#if R.FLAG` in the body reads it.
                Some(Operand::Type(t)) if param.ty == TypeId::TYPE => {
                    Some((Value::Type(*t), TypeId::TYPE, false))
                }
                _ => None,
            },
            Slot::Default => match &header.params[i].default {
                Some(d) if matches!(d.kind, E::Str(_) | E::Int(..) | E::Float(..) | E::Bool(_)) => {
                    let pscope = self.proc(proc).scope;

                    match self.eval_const(pscope, d, Some(param.ty)) {
                        Ok(Operand::Const {
                            value,
                            ty,
                            untyped,
                            ..
                        }) => Some((value, ty, untyped)),
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        };

        if let Some((value, ty, untyped)) = constant
            && (ty == param.ty
                || (untyped
                    && matches!(value, Value::Int(_))
                    && self.ty.types.is_integer(param.ty)))
        {
            self.pr.local_consts.insert(e, (value.clone(), param.ty));

            // A constant argument the body never writes stays a constant.
            if matches!(
                value,
                Value::String(_)
                    | Value::Int(_)
                    | Value::Bool(_)
                    | Value::Float(_)
                    | Value::Proc(_)
                    | Value::Type(_)
            ) && !self.src.text_may_write(body, name)
            {
                self.pr.const_macro_params.insert(e, (value, param.ty));
            }
        }

        if param.using {
            let filter = param.using_filter.as_ref();

            self.use_parameter(f, mscope, (param.ty, addr), e, filter, param.span)?;
        }

        Ok(())
    }

    /// An error found inside a macro body is reported at the call, with a note at the place in
    /// the body (once per level, so a macro that expands another ends at the outermost call).
    /// Errors in the arguments, which are written at the call, stay where they are.
    fn at_macro_call(&self, error: &mut Diagnostic, proc: ProcId, body: Span, call: Span) {
        let inside = error.span.file == body.file
            && error.span.start >= body.start
            && error.span.end <= body.end
            && call != Span::NONE;

        // A declaration that may not be there stays the error's place: its notes name the call.
        // So does a statement a struct body cannot have run: its own line is what to change.
        if !inside
            || matches!(
                error.code,
                Code::DeclaredAfterOuterUse | Code::StructUnexpectedExpressionBody
            )
        {
            return;
        }

        let name = self.proc(proc).name;
        let note = match error.label.take() {
            Some(label) => format!("in the expansion of `{name}`: {label}"),
            None => format!("in the expansion of `{name}`"),
        };

        // Macros that expand themselves, or each other, report each place once, not once per
        // level.
        let note = (error.span, note);

        error.notes.retain(|seen| *seen != note);
        error.notes.insert(0, note);

        error.span = call;
    }

    /// Declares the named results of the macro being expanded in `mscope`, each a local starting
    /// at its default, as a procedure's are.
    fn bind_macro_results(
        &mut self,
        f: &mut FnCtx,
        mscope: ScopeId,
        sig: &Signature,
        header: &ast::ProcHeader,
        span: Span,
    ) -> Result<Vec<Option<(Sym, Val)>>> {
        let mut named = Vec::new();

        for (i, &rt) in sig.returns.iter().enumerate() {
            let Some(name) = sig.return_names[i] else {
                named.push(None);
                continue;
            };
            let size = self.size_of(rt, span)?;
            let align = self.align_of(rt, span)?;
            let addr = f.b.alloca(size.max(1), align);
            let default = header
                .returns
                .iter()
                .filter(|r| r.name.is_some_and(|n| n.name == name))
                .find_map(|r| r.default.clone());

            match default {
                Some(d) => {
                    let op = self.check_expr(f, mscope, &d, Some(rt))?;
                    let op = self.convert(f, op, rt, &d)?;
                    let (_, v) = self.rvalue(f, op, d.span)?;

                    self.store_value(f, rt, addr, v, d.span)?;
                }
                None => self.init_default(f, rt, addr, span)?,
            }

            // A result named like a parameter is only reachable through `return`.
            if self.scope_names(mscope, name).is_none() {
                self.debug_var(f, mscope, name, span, (rt, addr), 0);
                let depth = self.scope(mscope).proc_depth;

                self.add_entity(
                    mscope,
                    name,
                    span,
                    EntityKind::Local {
                        ty: rt,
                        addr,
                        depth,
                    },
                    false,
                );
            }

            named.push(Some((name, addr)));
        }

        Ok(named)
    }

    pub(super) fn expand_macro(
        &mut self,
        f: &mut FnCtx,
        caller: ScopeId,
        c: &Candidate,
        args: Vec<CallArg>,
        expansion: Option<Place>,
        span: Span,
    ) -> Result<Operand> {
        let (proc, slots) = (c.proc, &c.slots[..]);

        self.check_not_stopped(span)?;
        let sig = self.signature(proc, span)?;
        let header = self.proc(proc).lit.header.clone();
        let lit = self.proc(proc).lit.clone();
        let module = self.scope(sig.scope).module;
        let Some(body) = self.proc_body(module, &lit)?.cloned() else {
            return err(Code::InternalError, span, "macro has no body");
        };

        self.ed.macro_expanded(proc);

        let values = args.iter().filter_map(|a| Some((a.op.as_ref()?, a.span)));

        Self::note_struct_macro(f, values, (!sig.returns.is_empty()).then_some(span))?;

        if f.macros.len() > 64 || (f.macro_overflow && !f.macros.is_empty()) {
            f.macro_overflow = true;
            return Err(Box::new(
                Diagnostic::new(
                    Code::CallMacroExpansionToo,
                    span,
                    "macro expansion is too deeply nested",
                )
                .with_help(
                    "a macro that expands itself needs a condition that stops it, such as an `#if` on a constant",
                ),
            ));
        }

        f.macro_overflow = false;
        let module = self.scope(sig.scope).module;
        let mscope = self.new_scope(ScopeKind::Macro, Some(sig.scope), module, None);

        if self.ed.type_probe {
            self.pr.probed_scopes.insert(mscope);
        }

        if f.b.func.debug.is_some() {
            f.debug_macro_callers.insert(mscope, caller);
        }

        if let Some(record) = &mut f.lifetimes {
            record.macro_owners.push((mscope, caller));
        }

        // Locals of the macro belong to the caller's procedure.
        self.ns.scopes[mscope.0 as usize].proc_depth = self.scope(caller).proc_depth;
        self.ns.scopes[mscope.0 as usize].proc = Some(proc);
        let call = MacroCall {
            caller,
            mscope,
            sig: &sig,
            args: &args,
            body: &body,
            header: &header,
            proc,
            span,
        };
        let mut k = 0;

        for (i, slot) in slots.iter().enumerate() {
            if header.params[i].baked {
                continue;
            }

            let param = sig.params[k].clone();

            k += 1;
            self.bind_macro_param(f, &call, i, slot, param)?;
        }

        if self.ed.is_live() {
            self.ide_note_macro(proc, slots, &args, &body, span);
        }

        let exit = f.b.new_block();
        let mut result_slots = Vec::new();

        for &rt in &sig.returns {
            let size = self.size_of(rt, span)?;
            let align = self.align_of(rt, span)?;

            result_slots.push((rt, f.b.alloca(size.max(1), align)));
        }

        let named_results = self.bind_macro_results(f, mscope, &sig, &header, span)?;
        // Parameters and named results share a scope the body may shadow, as in a procedure.
        let body_scope = if named_results.iter().any(Option::is_some) {
            self.new_block_scope(mscope, body.span)
        } else {
            mscope
        };
        let caller_cleanup_serial = f.current_cleanup_serial();
        let defer_depth = f.mark_defers(Some(mscope));

        f.macros.push(MacroFrame {
            caller_scope: caller,
            caller_cleanup_serial,
            exit_block: exit,
            result_slots: result_slots.clone(),
            named_results,
            defer_depth,
            loop_depth: f.loops.len(),
            returned: Returned::NothingYet,
            caller_macro_depth: f.macros.len(),
            for_body: f.pending_for_body.take(),
            proc,
            body: body.span,
            body_scope,
            call: span,
        });
        // Backticks inside this expansion refer to its caller, not to a running `` `defer ``.
        let saved_backtick = f.backtick_scope.take();
        let previous_lifetime_site = f.lifetime_enter_site(Some(span));
        let result = self.checking_at(f, expansion, |compiler, f| {
            compiler.note_parameters(f, mscope, &header);
            compiler.check_block_stmts(f, body_scope, &body.stmts)
        });

        f.lifetime_restore_site(previous_lifetime_site);
        f.backtick_scope = saved_backtick;
        let frame = f.macros.pop().unwrap();

        if let Err(mut error) = result {
            self.at_macro_call(&mut error, proc, body.span, span);
            return Err(error);
        }

        self.ide_require_parsed_body(body.span)?;

        if !f.b.is_terminated() {
            self.emit_defers(f, frame.defer_depth.position(), span)?;

            if frame.named_results.iter().all(Option::is_some) {
                // No results, or all of them named: the named ones are returned.
                self.store_named_results(f, &frame, 0, span)?;
                f.b.jump(exit);
            } else {
                // The expansion owes values it never stored: it ends as a procedure does.
                if !self.stmts_return(f, &body.stmts) {
                    self.warn_missing_return(&header, &body);
                }

                self.emit_trap(f, crate::ir::CheckReason::MissingReturn, span)?;
            }
        }

        f.truncate_defers(frame.defer_depth.position());
        f.b.switch_to(exit);
        f.lifetime_scope_end(mscope, span);

        // A returned macro is not a value: what the call expands to is applied where it stands.
        if let Returned::Macro(returned) = frame.returned {
            return Ok(Operand::Procs(vec![returned]));
        }

        let mut values = Vec::new();

        for (i, (rt, addr)) in result_slots.into_iter().enumerate() {
            let v = match self.ir_ty(rt) {
                Some(t) => {
                    let v = f.b.load(t, addr);

                    if !f.type_only
                        && let Some(record) = &mut f.lifetimes
                    {
                        record.push(
                            f.b.current,
                            crate::ide::lifetimes::LifetimeEvent::Load {
                                place: addr,
                                value: v,
                                ty: rt,
                                span,
                            },
                        );
                    }

                    v
                }
                None => addr,
            };

            values.push(
                Operand::Value {
                    ty: rt,
                    val: v,
                }
                .with_callable(sig.return_callables.get(i).cloned().flatten()),
            );
        }

        Ok(match values.len() {
            0 => Operand::Void,
            1 => values.remove(0),
            _ => Operand::Multi(values),
        })
    }
}

impl SourceState {
    /// Whether a block's source text may assign to (or take the address of) `name`:
    /// `name =`, `name op=`, `name.field =` or `*name`. Conservative: comments and strings
    /// count too.
    pub(super) fn text_may_write(&self, body: &ast::Block, name: Sym) -> bool {
        let text = &self.sources.get(body.span.file).text;
        let text = &text.as_bytes()[body.span.start as usize..body.span.end as usize];

        // `#asm` operands may write any name they mention.
        if text.windows(4).any(|w| w == b"#asm") {
            return true;
        }

        let name = name.as_str();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let skip_ws = |mut i: usize| {
            while i < text.len() && text[i].is_ascii_whitespace() {
                i += 1;
            }

            i
        };
        let assigns = |i: usize, targets: bool| {
            let mut i = skip_ws(i);

            // `name, other = ...`: the list of targets goes on to the operator.
            while targets && i < text.len() && text[i] == b',' {
                i = skip_ws(i + 1);

                while i < text.len() && (word(text[i]) || text[i] == b'.') {
                    i += 1;
                }

                i = skip_ws(i);
            }

            let rest = &text[i.min(text.len())..];

            match rest {
                [b'=', b'=', ..] => false,
                [b'=', ..] => true,
                [op, b'=', ..] => b"+-*/%|&^".contains(op),
                [b'<' | b'>', b'<' | b'>', b'=', ..] => true,
                _ => false,
            }
        };
        // Whether `start` is an argument, so `name, other = ...` there names an argument. Read back
        // on its line up to the open parenthesis; a string or comment may hold any, so it is not
        // read past.
        let argument = |start: usize| {
            let mut closed = 0;

            for &c in text[..start].iter().rev() {
                match c {
                    b')' => closed += 1,
                    b'(' if closed == 0 => return true,
                    b'(' => closed -= 1,
                    b'\n' | b';' | b'{' | b'}' | b'"' | b'/' => return false,
                    _ => {}
                }
            }

            false
        };
        let mut from = 0;

        while let Some(pos) = text[from..]
            .windows(name.len())
            .position(|w| w == name.as_bytes())
        {
            let start = from + pos;
            let end = start + name.len();

            from = end;

            if (start > 0 && word(text[start - 1])) || (end < text.len() && word(text[end])) {
                continue;
            }

            let mut before = start;

            while before > 0 && text[before - 1].is_ascii_whitespace() {
                before -= 1;
            }

            if before > 0 && text[before - 1] == b'*' {
                return true;
            }

            let targets = !argument(start);

            if assigns(end, targets) {
                return true;
            }

            // `name.field = ...`
            let mut i = skip_ws(end);

            if i < text.len() && text[i] == b'.' {
                i = skip_ws(i + 1);

                while i < text.len() && word(text[i]) {
                    i += 1;
                }

                if assigns(i, targets) {
                    return true;
                }
            }
        }

        false
    }
}
