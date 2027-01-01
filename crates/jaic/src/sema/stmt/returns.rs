//! `return` statements and emitting deferred code.
use crate::diagnostics::Code;
use crate::ir::Ty;
use crate::sema::calls::Returned;
use crate::sema::convert::Site;
use crate::sema::lower::{DeferAction, FnCtx, MacroFrame, Operand};
use crate::sema::{Compiler, Diagnostic, Result, ScopeId, Span, TypeId, ast, err};
use crate::source::{Applicability, Suggestion};

impl Compiler {
    pub(super) fn check_return(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        values: &[ast::Arg],
        backtick: bool,
        span: Span,
    ) -> Result<()> {
        // A `return` written in the deferred statement is refused where the `defer` is; one a
        // macro, `Code` or `#insert` brought there is found here. A macro expanded by the
        // deferred statement may still return from itself.
        if let Some(level) = f.deferred_level
            && (backtick || f.macros.len() <= level)
        {
            return err(
                Code::ReturnInDefer,
                span,
                "`return` is not allowed in a deferred statement",
            );
        }

        if values.iter().all(|v| v.name.is_none()) {
            self.note_return(f, scope, values, (0..values.len()).map(Some));
        }

        if let Some(frame) = f.macros.last().cloned()
            && !backtick
        {
            // Return from a macro: store results and leave the expansion.
            if values.iter().any(|v| v.name.is_some())
                && frame.named_results.iter().any(Option::is_some)
            {
                return self.check_named_macro_return(f, scope, &frame, values, span);
            }

            let mut ops = Vec::new();

            for (i, v) in values.iter().enumerate() {
                let expected = frame.result_slots.get(i).map(|s| s.0);

                let op = self.check_expr(f, scope, &v.value, expected)?;

                if values.len() == 1 && frame.result_slots.len() > 1 {
                    self.check_ifx_value_counts(v.value.span)?;
                }

                match op {
                    // `return two();`: each result of the call fills one of the macro's.
                    Operand::Multi(vals) if values.len() == 1 => {
                        ops.extend(vals.into_iter().take(frame.result_slots.len()));
                    }
                    // `return f();` or `return v;` of a `void` value: nothing to return.
                    op if values.len() == 1 && op.ty() == TypeId::VOID => {}
                    other => ops.push(other),
                }
            }

            if ops.len() > frame.result_slots.len() {
                let types: Vec<TypeId> = frame.result_slots.iter().map(|s| s.0).collect();

                return Err(Box::new(self.macro_too_many_returns(&types, values, span)));
            }

            let given_macro = match ops.as_slice() {
                [Operand::Procs(procs)] if frame.result_slots.len() == 1 => {
                    procs.first().copied().filter(|&p| self.proc(p).is_macro)
                }
                _ => None,
            };
            let returned = given_macro.map_or(Returned::Values, Returned::Macro);

            if frame.returned != Returned::NothingYet && frame.returned != returned {
                return err(
                    Code::ProcMacro,
                    span,
                    "a macro that returns a macro returns that same macro everywhere: which one \
                     is applied is decided during compilation",
                );
            }

            if let Some(open) = f.macros.last_mut() {
                open.returned = returned;
            }

            if let Returned::Macro(returned) = returned {
                let signature = self.signature(returned, span)?;

                if signature.ty != frame.result_slots[0].0 {
                    let (found, expected) = (signature.ty, frame.result_slots[0].0);

                    return err(
                        Code::TypeMismatch,
                        span,
                        format!(
                            "type mismatch: expected `{}`, found `{}`",
                            self.ty.types.name(expected),
                            self.ty.types.name(found)
                        ),
                    );
                }

                self.emit_defers(f, frame.defer_depth.position(), span)?;
                f.b.jump(frame.exit_block);

                return Ok(());
            }

            let given = ops.len();

            // A result no value is written for must be a named one, as in a procedure.
            if let Some(i) =
                (given..frame.result_slots.len()).find(|&i| frame.named_results[i].is_none())
            {
                let types: Vec<TypeId> = frame.result_slots.iter().map(|s| s.0).collect();
                let diagnostic = if given == 0 {
                    Diagnostic::new(Code::MissingReturnValue2, span, "missing return value")
                } else {
                    Diagnostic::new(
                        Code::MissingReturnValue,
                        span,
                        format!("missing return value {} of {}", i + 1, types.len()),
                    )
                };

                return Err(Box::new(
                    diagnostic.with_help(self.returns_help("macro", &types)),
                ));
            }

            for (op, (ty, slot)) in ops.into_iter().zip(&frame.result_slots) {
                let op = self.convert(f, op, *ty, Site::opaque(span))?;
                let (_, v) = self.rvalue(f, op, span)?;

                self.store_value(f, *ty, *slot, v, span)?;
            }

            // The results not written here are the named ones. With none written they are
            // read after the deferred statements, as a procedure's `return;` reads them.
            if given == 0 {
                self.emit_defers(f, frame.defer_depth.position(), span)?;
                self.store_named_results(f, &frame, 0, span)?;
            } else {
                self.store_named_results(f, &frame, given, span)?;
                self.emit_defers(f, frame.defer_depth.position(), span)?;
            }

            f.b.jump(frame.exit_block);

            return Ok(());
        }

        // `` `return `x, y; ``: returns from the caller; `` `x `` in the values still means
        // the caller's x.
        let caller = f.macros.last().map(|m| m.caller_scope);
        let saved_macros = if backtick {
            std::mem::take(&mut f.macros)
        } else {
            Vec::new()
        };
        let saved_backtick = f.backtick_scope;

        if backtick && caller.is_some() {
            f.backtick_scope = caller;
        }

        let mut result = self.check_proc_return(f, scope, values, span);

        f.backtick_scope = saved_backtick;

        if backtick {
            f.macros = saved_macros;
        }

        // Written in the macro's own body, so the call site shows no `return`.
        if let Err(error) = &mut result
            && backtick
            && matches!(
                error.code,
                Code::MissingReturnValue | Code::MissingReturnValue2
            )
            && let Some(frame) = f.macros.last()
            && frame.body.file == span.file
            && frame.body.start <= span.start
            && span.end <= frame.body.end
        {
            let name = self.proc(frame.proc).name;

            error.help.push(format!(
                "`{name}` expands to a `return` from the procedure that calls it, and that procedure must return a value"
            ));
        }

        result
    }

    /// Copies the named results of `frame`, from the `first` result on, into what the expansion
    /// yields.
    pub(in crate::sema) fn store_named_results(
        &mut self,
        f: &mut FnCtx,
        frame: &MacroFrame,
        first: usize,
        span: Span,
    ) -> Result<()> {
        for (named, &(ty, slot)) in frame
            .named_results
            .iter()
            .zip(&frame.result_slots)
            .skip(first)
        {
            let Some((_, addr)) = *named else {
                continue;
            };
            let value = match self.ir_ty(ty) {
                Some(t) => f.b.load(t, addr),
                None => addr,
            };

            self.store_value(f, ty, slot, value, span)?;
        }

        Ok(())
    }

    /// `return second = 2, first = 1;` in a macro: as in a procedure, each value is stored into
    /// its named result, and the expansion ends.
    fn check_named_macro_return(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        frame: &MacroFrame,
        values: &[ast::Arg],
        span: Span,
    ) -> Result<()> {
        let mut positional = 0;
        let mut written = vec![None; frame.result_slots.len()];

        for (at, v) in values.iter().enumerate() {
            let index = if let Some(n) = v.name {
                let found = frame
                    .named_results
                    .iter()
                    .position(|r| r.is_some_and(|(name, _)| name == n.name));
                let Some(index) = found else {
                    return crate::sema::err_help(
                        Code::NoReturnValue,
                        n.span,
                        format!("no return value named `{}`", n.name),
                        "name the result as the macro header does",
                    );
                };

                index
            } else {
                positional += 1;
                positional - 1
            };

            let Some(&(ty, slot)) = frame.result_slots.get(index) else {
                let types: Vec<TypeId> = frame.result_slots.iter().map(|s| s.0).collect();

                return Err(Box::new(self.macro_too_many_returns(&types, values, span)));
            };

            if let Some(n) = v.name {
                self.ide_note_result_use(frame.proc, n, ty);
            }

            if written[index].is_some() {
                return Err(Box::new(self.written_twice(index, v.value.span)));
            }

            // A result without a name is written straight into what the expansion yields.
            let addr = frame.named_results[index].map_or(slot, |(_, addr)| addr);
            let op = self.check_expr(f, scope, &v.value, Some(ty))?;
            let op = self.convert(f, op, ty, &v.value)?;
            let (_, value) = self.rvalue(f, op, v.value.span)?;

            self.store_value(f, ty, addr, value, v.value.span)?;
            written[index] = Some(at);
        }

        let types: Vec<TypeId> = frame.result_slots.iter().map(|s| s.0).collect();

        self.require_unnamed_results(
            ("macro", &types),
            &written,
            |i| frame.named_results[i].is_some(),
            span,
        )?;
        self.note_return(f, scope, values, written);
        self.emit_defers(f, frame.defer_depth.position(), span)?;
        self.store_named_results(f, frame, 0, span)?;
        f.b.jump(frame.exit_block);

        Ok(())
    }

    /// The name in `return name = value` is a use of the result `proc`'s header declares.
    fn ide_note_result_use(&mut self, proc: crate::sema::ProcId, name: ast::Ident, ty: TypeId) {
        let declared = self
            .proc(proc)
            .lit
            .header
            .returns
            .iter()
            .filter_map(|r| r.name)
            .find(|d| d.name == name.name);

        if let Some(declared) = declared {
            self.ide_note_named_field(name.span, name.name, declared.span, ty);
        }
    }

    /// `return second = 2, first = 1;`: values are evaluated in source order
    /// and stored into their named results.
    fn check_named_return(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        values: &[ast::Arg],
        span: Span,
    ) -> Result<()> {
        let Some(proc) = f.proc else {
            return crate::sema::err_help(
                Code::NamedReturnValues,
                span,
                "named return values need a procedure",
                "return the values by position here, or name them in a procedure that declares named results",
            );
        };
        let names = self.signature(proc, span)?.return_names.clone();
        let types = f.return_types.clone();
        let mut positional = 0;
        let mut written = vec![None; types.len()];

        for (at, v) in values.iter().enumerate() {
            let index = if let Some(n) = v.name {
                names
                    .iter()
                    .position(|r| *r == Some(n.name))
                    .ok_or_else(|| {
                        let named: Vec<String> = names
                            .iter()
                            .flatten()
                            .map(|name| format!("`{name}`"))
                            .collect();
                        let diagnostic = Diagnostic::new(
                            Code::NoReturnValue,
                            n.span,
                            format!("no return value named `{}`", n.name),
                        );

                        Box::new(if named.is_empty() {
                            diagnostic.with_help("the procedure's results have no names")
                        } else {
                            diagnostic
                                .with_help(format!("the named results are {}", named.join(", ")))
                        })
                    })?
            } else {
                positional += 1;
                positional - 1
            };

            let Some(&ty) = types.get(index) else {
                return Err(Box::new(self.too_many_returns(&types, values, span)));
            };

            if let Some(n) = v.name {
                self.ide_note_result_use(proc, n, ty);
            }

            if written[index].is_some() {
                return Err(Box::new(self.written_twice(index, v.value.span)));
            }

            // A result without a name is held where it is returned from, as a named one is.
            let addr = if let Some(addr) = f.named_results[index] {
                addr
            } else {
                let addr = match f.return_outs[index] {
                    Some(out) if self.is_memory_type(ty) => out,
                    _ => {
                        let size = self.size_of(ty, v.value.span)?;
                        let align = self.align_of(ty, v.value.span)?;

                        f.b.alloca(size.max(1), align)
                    }
                };

                f.named_results[index] = Some(addr);
                addr
            };
            let op = self.check_expr(f, scope, &v.value, Some(ty))?;
            let op = self.convert(f, op, ty, &v.value)?;
            let (_, val) = self.rvalue(f, op, v.value.span)?;

            self.store_value(f, ty, addr, val, v.value.span)?;
            written[index] = Some(at);
        }

        self.require_unnamed_results(
            ("procedure", &types),
            &written,
            |i| f.named_results[i].is_some(),
            span,
        )?;
        self.note_return(f, scope, values, written);
        self.emit_fallthrough_return(f, span)
    }

    fn written_twice(&self, index: usize, span: Span) -> Diagnostic {
        Diagnostic::new(
            Code::ReturnValue,
            span,
            format!("return value {} is given more than once", index + 1),
        )
        .with_help("a `return` writes each result once, by its position or by its name")
    }

    /// A result without a name has no value but the one a `return` writes for it.
    fn require_unnamed_results(
        &self,
        (owner, types): (&str, &[TypeId]),
        written: &[Option<usize>],
        named: impl Fn(usize) -> bool,
        span: Span,
    ) -> Result<()> {
        let Some(i) = (0..types.len()).find(|&i| written[i].is_none() && !named(i)) else {
            return Ok(());
        };

        Err(Box::new(
            Diagnostic::new(
                Code::MissingReturnValue,
                span,
                format!("missing return value {} of {}", i + 1, types.len()),
            )
            .with_help(self.returns_help(owner, types)),
        ))
    }

    /// What the procedure or macro returns, for the help of a `return` with the wrong values.
    fn returns_help(&self, owner: &str, types: &[TypeId]) -> String {
        if types.is_empty() {
            return format!("the {owner} returns nothing");
        }

        let names: Vec<String> = types
            .iter()
            .map(|&t| format!("`{}`", self.ty.types.name(t)))
            .collect();
        format!("the {owner} returns {}", names.join(", "))
    }

    /// `return a, b, c;` in a procedure with fewer results: what it returns, and the
    /// statement without the values past the last result.
    fn too_many_returns(&self, types: &[TypeId], values: &[ast::Arg], span: Span) -> Diagnostic {
        self.too_many_returns_of("procedure", types, values, span)
    }

    fn macro_too_many_returns(
        &self,
        types: &[TypeId],
        values: &[ast::Arg],
        span: Span,
    ) -> Diagnostic {
        self.too_many_returns_of("macro", types, values, span)
    }

    fn too_many_returns_of(
        &self,
        owner: &str,
        types: &[TypeId],
        values: &[ast::Arg],
        span: Span,
    ) -> Diagnostic {
        let mut d = Diagnostic::new(
            Code::TooManyReturnValues,
            span,
            format!("too many return values ({owner} returns {})", types.len()),
        );

        d = d.with_help(self.returns_help(owner, types));
        let keep = types.len();
        let Some(last) = values.last().filter(|_| values.len() > keep) else {
            return d;
        };
        let from = match keep.checked_sub(1) {
            Some(i) => values[i].value.span.end,
            None if self.src.sources.snippet(span).starts_with("return") => span.start + 6,
            None => return d,
        };
        let drop = Span {
            start: from,
            end: last.value.span.end,
            ..span
        };
        let title = if keep == 0 {
            "return without a value".to_string()
        } else {
            format!(
                "return only the first {keep} value{}",
                if keep == 1 {
                    ""
                } else {
                    "s"
                }
            )
        };

        d.with_suggestion(
            Suggestion::replace(title, drop, "", Applicability::MaybeIncorrect)
                .with_action("Remove the extra return values"),
        )
    }

    fn check_proc_return(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        values: &[ast::Arg],
        span: Span,
    ) -> Result<()> {
        let types = f.return_types.clone();

        if let Some(found) = f.inferred_return {
            for (i, v) in values.iter().enumerate() {
                let op = self.check_expr(f, scope, &v.value, None)?;

                if i == 0 && found.is_none() {
                    f.inferred_return = Some(Some(self.lambda_value_type(op, v.value.span)?));
                }
            }

            f.b.ret(Vec::new());

            return Ok(());
        }

        if values.iter().any(|v| v.name.is_some()) {
            let named = f.named_results.clone();
            let result = self.check_named_return(f, scope, values, span);

            f.named_results = named;

            return result;
        }

        let mut ops: Vec<Operand> = Vec::new();
        // Where each value was written, for errors.
        let mut spans: Vec<Site> = Vec::new();

        for (i, v) in values.iter().enumerate() {
            let op = self.check_expr(f, scope, &v.value, types.get(i).copied())?;

            if values.len() == 1 && types.len() > 1 {
                self.check_ifx_value_counts(v.value.span)?;
            }

            match op {
                // Extra results of a returned call are dropped, like in a declaration.
                Operand::Multi(vals) if values.len() == 1 => {
                    ops.extend(vals.into_iter().take(types.len()));
                    spans.resize(ops.len(), Site::one_of(&v.value));

                    continue;
                }
                // `return f();` or `return v;` of a `void` value: nothing to return.
                op if values.len() == 1 && op.ty() == TypeId::VOID => {}
                other => ops.push(other),
            }

            spans.resize(ops.len(), Site::from(&v.value));
        }

        if ops.is_empty() && !types.is_empty() && f.named_results.iter().all(Option::is_some) {
            self.emit_fallthrough_return(f, span)?;
            return Ok(());
        }

        if ops.len() > types.len() {
            return Err(Box::new(self.too_many_returns(&types, values, span)));
        }

        if ops.len() < types.len() && !ops.is_empty() {
            // Remaining results take their named defaults.
            if let Some(i) = (ops.len()..types.len()).find(|&i| f.named_results[i].is_none()) {
                return Err(Box::new(
                    Diagnostic::new(
                        Code::MissingReturnValue,
                        span,
                        format!("missing return value {} of {}", i + 1, types.len()),
                    )
                    .with_help(self.returns_help("procedure", &types)),
                ));
            }
        } else if ops.is_empty() && !types.is_empty() {
            return Err(Box::new(
                Diagnostic::new(Code::MissingReturnValue2, span, "missing return value")
                    .with_help(self.returns_help("procedure", &types)),
            ));
        }

        let mut scalars = Vec::new();
        let mut returned = Vec::new();
        // A named aggregate result is the caller's memory, which another value may be read from
        // and a `defer` may write. The values are then held aside until both are done.
        let hold = types
            .iter()
            .enumerate()
            .any(|(i, &t)| self.is_memory_type(t) && f.named_results[i].is_some())
            && (types.len() > 1 || !f.defers.is_empty());
        let mut held = Vec::new();

        for (i, &ty) in types.iter().enumerate() {
            let v = if let Some(op) = ops.get(i) {
                let at = spans.get(i).copied().unwrap_or(Site::opaque(span));
                let op = self
                    .convert(f, op.clone(), ty, at)
                    .map_err(|e| self.return_type_mismatch(e, f.proc, i))?;
                let (_, v) = self.rvalue(f, op, at.span)?;

                v
            } else {
                let addr = f.named_results[i].unwrap();

                match self.ir_ty(ty) {
                    Some(t) => f.b.load(t, addr),
                    None => addr,
                }
            };

            returned.push((
                if self.is_memory_type(ty) {
                    f.return_outs[i].unwrap_or(v)
                } else {
                    v
                },
                i,
                ty,
                values.get(i).map_or_else(
                    || spans.get(i).map_or(span, |at| at.span),
                    |arg| uncast_return_span(&arg.value),
                ),
            ));

            // A `void` result is checked like the others but leaves nothing to return.
            if ty == TypeId::VOID {
                continue;
            }

            match f.return_outs[i] {
                Some(out) if self.is_memory_type(ty) && hold => {
                    let size = self.size_of(ty, span)?;
                    let align = self.align_of(ty, span)?;
                    let aside = f.b.alloca(size.max(1), align);

                    f.b.copy(aside, v, size.max(1));
                    held.push((ty, out, v, aside));
                }
                Some(out) if self.is_memory_type(ty) => {
                    self.store_value(f, ty, out, v, span)?;
                }
                out if f.defers.is_empty() => scalars.push((v, None, out)),
                out => {
                    // Keep the value safe from defers that modify locals.
                    let t = self.ir_ty(ty).unwrap();
                    let slot = f.b.alloca(
                        t.size(&self.options.layout()),
                        t.size(&self.options.layout()),
                    );

                    f.b.store(t, slot, v);
                    scalars.push((v, Some((t, slot)), out));
                }
            }
        }

        self.emit_defers(f, 0, span)?;

        if !f.type_only
            && let Some(record) = &mut f.lifetimes
        {
            for (value, index, ty, span) in returned {
                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::Return {
                        constant: None,
                        value,
                        index,
                        ty,
                        span,
                    },
                );
            }
        }

        // The lifetime analysis is told of each value going into its result; the copies through
        // the slot held aside are only the order the bytes move in.
        for (ty, out, v, aside) in held {
            let size = self.size_of(ty, span)?;

            f.lifetime_store(out, v, ty, span);
            f.b.copy(out, aside, size);
        }

        let mut rets = Vec::new();

        for (v, saved, out) in scalars {
            let v = match saved {
                Some((t, slot)) => f.b.load(t, slot),
                None => v,
            };

            match out {
                None => rets.push(v),
                Some(out) => {
                    let t = f.b.val_ty(v);

                    f.b.store(t, out, v);
                }
            }
        }

        f.b.ret(rets);
        Ok(())
    }

    /// Emit deferred statements registered above `depth`, innermost first.
    pub fn emit_defers(&mut self, f: &mut FnCtx, depth: usize, span: Span) -> Result<()> {
        if f.defers.len() <= depth {
            return Ok(());
        }

        let saved = f.defers.clone();
        let saved_context = f.context_binding();
        let result = (|| {
            for i in (depth..saved.len()).rev() {
                // Keep only earlier cleanups visible to a return in deferred code.
                f.defers.truncate(i);
                let entry = &saved[i];
                let previous_lifetime_site = f.lifetime_enter_site(entry.lifetime_site);
                let after = entry.active.map(|active| {
                    let run = f.b.new_block();
                    let after = f.b.new_block();
                    let enabled = f.b.load(Ty::I8, active);

                    f.b.branch(enabled, run, after);
                    f.b.switch_to(run);
                    let no = f.b.iconst(Ty::I8, 0);

                    f.b.store(Ty::I8, active, no);
                    after
                });

                if !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    let deferred = match &entry.action {
                        DeferAction::Statement(stmt, _) => Some(stmt.span),
                        DeferAction::RestoreContext {
                            ..
                        } => None,
                    };

                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Cleanup {
                            exit: span,
                            deferred,
                        },
                    );
                }

                match &entry.action {
                    DeferAction::RestoreContext {
                        previous,
                        saved_slot,
                    } => {
                        let previous_ptr = f.b.load(Ty::Ptr, *saved_slot);

                        if !f.type_only
                            && let (Some(record), Some(source)) = (&mut f.lifetimes, previous)
                        {
                            record.push(
                                f.b.current,
                                crate::ide::lifetimes::LifetimeEvent::ContextAlias {
                                    value: previous_ptr,
                                    source: *source,
                                },
                            );
                        }

                        f.set_context(Some(previous_ptr));
                        f.restore_context_binding(*previous);
                    }
                    DeferAction::Statement(stmt, mark) => {
                        let level = f.deferred_level.replace(f.macros.len());
                        let inner = self.new_hidden_scope(entry.scope);
                        let saved_backtick =
                            std::mem::replace(&mut f.backtick_scope, entry.caller_scope);
                        let saved_macro =
                            std::mem::replace(&mut f.deferred_macro, self.macro_of_scope(inner));
                        let hidden = self.hide_names_after(entry.scope, *mark);
                        let result = self.check_stmt(f, inner, stmt);

                        self.restore_names(entry.scope, hidden);

                        f.deferred_macro = saved_macro;
                        f.backtick_scope = saved_backtick;
                        f.deferred_level = level;
                        result?;
                    }
                }

                f.lifetime_restore_site(previous_lifetime_site);

                if let Some(after) = after {
                    if !f.b.is_terminated() {
                        f.b.jump(after);
                    }

                    f.b.switch_to(after);
                }
            }

            Ok(())
        })();

        f.defers = saved;
        // Exit branches do not change the context used to compile other paths.
        f.restore_context_binding(saved_context);
        result
    }
}


fn uncast_return_span(mut value: &ast::Expr) -> Span {
    while let ast::ExprKind::Cast {
        value: inner, ..
    } = &value.kind
    {
        value = inner;
    }

    value.span
}
