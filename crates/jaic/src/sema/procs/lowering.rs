//! Lowering a procedure body, intrinsic wrappers and instantiating polymorphic procedures.
use super::model::{BodyState, ProcInfo, ProcTarget, Signature};
use crate::diagnostics::Code;
use crate::ide::{Owner, Recorder};
use crate::ir::Ty;
use crate::sema::HashSet;
use crate::sema::lower::{FnCtx, Immutable, Operand};
use crate::sema::options_access::Frame;
use crate::sema::scope::{EntityKind, ScopeId, ScopeKind, UsingEntry};
use crate::sema::typed::Unit;
use crate::sema::unit_cache::BodySlot;
use crate::sema::{
    Arc, Compiler, Diagnostic, ProcId, Result, Span, Sym, TypeId, Value, ast, err, ir,
};
use crate::sema::{INTERRUPT_NOTE, SECTION_NOTE};
use crate::types::TypeKind;

/// Which body a scope made since some moment is part of (`Compiler::body_since`).
enum BodySince {
    /// None: a file's, or a struct's declared in a file.
    None,
    /// Local code whose scopes lead to no procedure: a macro expansion or a file's `#run`.
    Unknown,
    Finished,
    Unfinished,
}

impl Compiler {
    /// Lower one procedure body to IR.
    pub fn lower_body(&mut self, id: ProcId) -> Result<()> {
        // An editor that wants this check to stop (see `interrupt`) gets every body failed at
        // once; what the check produces is thrown away.
        self.check_not_stopped(self.proc(id).span)?;

        // IDE-final checks can enter through a compile-time dependency preflight,
        // not just the lenient queue. Share its failure memo at this common entry.
        if let Some(error) = self.ide_cached_body_failure(id, self.lower_epoch()) {
            return Err(error);
        }

        self.pr.body_attempts += 1;

        let misses = (
            self.epochs.placeholder_misses,
            self.epochs.in_progress_misses,
        );
        let frame = Frame::enter();
        let written_in = self.proc(id).bindings.unwrap_or(self.proc(id).scope);
        // A body may use a type whose default values are what asked for it: it starts afresh.
        let defaults = std::mem::take(&mut self.defaults_building);
        let result = self
            .at_instance_depth_of(written_in, |c| c.lower_body_uncached(id))
            .map_err(|mut error| {
                if self.note_instantiation(id, &mut error) {
                    self.ed.instance_failed(id, &error);
                }

                error
            });

        self.defaults_building = defaults;

        self.note_options_read(self.proc(id).span, frame.leave());

        self.ide_record_body_result(id, self.lower_epoch(), misses, &result);
        result
    }

    /// Adds a note at the call that made the instance `id` of a polymorphic procedure, so an
    /// error in its body shows what the variables were bound to. Whether it added one.
    fn note_instantiation(&self, id: ProcId, error: &mut Diagnostic) -> bool {
        let p = self.proc(id);

        if let Some(scope) = p.bindings
            && p.instantiated_at != Span::NONE
        {
            let note = self.instantiation_note(id, scope, &p.lit.header);

            if !error.notes.iter().any(|(_, n)| *n == note) {
                error.notes.push((p.instantiated_at, note));

                return true;
            }
        }

        false
    }

    fn lower_body_uncached(&mut self, id: ProcId) -> Result<()> {
        let error_mark = self.ed.error_mark();
        let executions = self.ct.executions;
        let made = (
            self.pr.procs.len(),
            self.ns.scopes.len(),
            self.ty.types.type_count(),
            self.pr.done_log.len(),
        );

        self.diag.dependencies.begin_body(id);
        self.meta.export.expression_types.remove(&id);
        self.meta.typed.remove(Unit::Body(id));

        if self.proc(id).body_state == BodyState::Deferred {
            self.pr.promoted_bodies += 1;
        }

        self.pr.procs[id.0 as usize].body_state = BodyState::Lowering;
        let outermost = (self.pr.lowering_depth == 0).then(|| self.meta.perf.start_lowering());
        let allocated = outermost.is_some().then(crate::memory_limit::tally);
        let checking = crate::progress::enter(crate::progress::Phase::Checking);

        self.pr.lowering_depth += 1;
        let nesting = self.proc(id).code_insert_depth;
        let outer_nesting = std::mem::replace(&mut self.code_insert_depth, nesting);
        let index = self.ide_take_back_failed_body(id);
        let frame = self.ide_enter(Owner::Body(id));
        let slot = self.body_slot(id);
        let log = matches!(slot, BodySlot::Missing(..));

        if log {
            self.effects_begin();
        } else {
            // What this body does is in no log: the bodies being lowered around it cannot say
            // what they did.
            self.effects_taint();
        }

        let result = self.with_open_block(|c| c.lower_body_inner(id, &slot));

        if let BodySlot::Missing(key, epoch) = slot
            && log
        {
            self.keep_body(id, result.is_ok(), key, epoch);
        }

        self.ide_leave(frame);

        if let Some(facts) = self.ed.facts_mut() {
            facts.forget_values(Owner::Body(id));
        }

        if let Some(index) = index {
            self.ide_index_body(id, index);
        }

        self.diag.dependencies.end_body(id, result.is_err());

        if result.is_err()
            && !self.epochs.placeholders_final
            && self.ct.executions == executions
            && (self.epochs.code_may_arrive || !self.unresolved_body_placeholders(id).is_empty())
        {
            // Diagnostics of an unfinished attempt are provisional: a metaprogram may still add
            // a name the body needs (a constant, a module argument), and the body is checked
            // again once it has. A complete retry owns the final diagnostics, including
            // independent errors.
            self.ed.forget_errors(error_mark);
        }

        self.pr.lowering_depth -= 1;
        self.code_insert_depth = outer_nesting;

        if result.is_err() {
            self.meta.export.expression_types.remove(&id);
            self.meta.typed.remove(Unit::Body(id));
            self.discard_attempt_procs(made);
        }

        if self.ed.is_live() {
            if result.is_err() {
                self.ed.body_failed(id, error_mark);
            } else {
                // A body that had failed before waited for a declaration made since.
                self.ed.body_lowered(id);
            }
        }

        if let Some(mark) = outermost {
            self.meta.perf.finish_lowering(mark);
        }

        if let Some(before) = allocated {
            crate::memory_limit::note_body(crate::memory_limit::tally().since(before));
        }

        drop(checking);
        self.pr.procs[id.0 as usize].body_state = if result.is_ok() {
            crate::progress::procedure_checked();
            self.ide_failure_changed(id);
            self.pr.lenient_failures.remove(&id);
            self.pr.done_log.push(id);
            BodyState::Done
        } else {
            BodyState::Queued
        };

        result
    }

    /// A body that failed leaves the procedures its attempt wrote inside it (a nested procedure,
    /// a lambda) with scopes only the attempt could reach: the next attempt writes its own. They
    /// become records nothing refers to, so a body tried again does not leave copies behind and
    /// nothing lowers them. What a body the attempt finished on the way (one that its compile-time
    /// code called) uses is not the attempt's and stays. `made` is how many procedures, scopes, types
    /// and finished bodies there were when it began.
    fn discard_attempt_procs(&mut self, made: (usize, usize, usize, usize)) {
        // The editor keeps what a failed body made, to answer from.
        if self.ed.is_live() {
            return;
        }

        let (procs, scopes, types, finished) = made;

        for index in scopes..self.ns.scopes.len() {
            let scope = ScopeId(index as u32);

            if matches!(self.body_since(scope, scopes), BodySince::Unfinished) {
                self.ns.abandoned_scopes.insert(scope);
            }
        }

        let mut dropped = HashSet::default();
        let mut dropped_instances = Vec::new();

        // An instance of a generic procedure made for a type the attempt declared (a struct written in
        // the body) can be asked for by nothing else: the next attempt declares its own type.
        for index in procs..self.pr.procs.len() {
            let id = ProcId(index as u32);
            let info = &self.pr.procs[index];

            if info.placeholder
                || info.export.is_some()
                || matches!(info.body_state, BodyState::Lowering)
            {
                continue;
            }

            let (Some(generic), Some(_)) = (info.generic, info.bindings) else {
                continue;
            };
            let made_for_attempt = |key: &[crate::sema::InstanceKeyValue]| {
                key.iter().any(|k| {
                    self.declared_in_attempt(k.ty, types, scopes)
                        || matches!(k.value, Value::Type(t) if self.declared_in_attempt(t, types, scopes))
                })
            };
            let instances = &self.pr.procs[generic.0 as usize].instances;
            let Some(key) = instances
                .iter()
                .find(|(key, proc)| **proc == id && made_for_attempt(key))
                .map(|(key, _)| key.clone())
            else {
                continue;
            };

            dropped_instances.push((generic, key, id));
            dropped.insert(id);
        }

        for (index, info) in self.pr.procs.iter().enumerate().skip(procs) {
            if info.placeholder
                || !self.written_in_attempt(info.scope, scopes)
                || info.export.is_some()
                || info.generic.is_some()
                || info.bindings.is_some()
                || matches!(info.body_state, BodyState::Lowering)
            {
                continue;
            }

            dropped.insert(ProcId(index as u32));
        }

        self.keep_what_finished_bodies_use(finished, &mut dropped);

        if dropped.is_empty() {
            return;
        }

        for (generic, key, id) in dropped_instances {
            if dropped.contains(&id) {
                self.pr.procs[generic.0 as usize].instances.remove(&key);
            }
        }

        for id in &dropped {
            let info = &mut self.pr.procs[id.0 as usize];

            info.placeholder = true;
            info.body_state = BodyState::NotNeeded;

            if let Some(ProcTarget::Func(func)) = info.target
                && let Some(slot) = self.out.program.funcs.get_mut(func.0 as usize)
            {
                *slot = None;
            }
        }

        self.pr
            .body_queue
            .retain(|queued| !dropped.contains(queued));
        self.pr
            .anonymous_procs
            .retain(|_, proc| !dropped.contains(proc));
    }

    /// Takes out of `dropped` the procedures that the bodies finished since `finished` use, through
    /// each other or through a global.
    fn keep_what_finished_bodies_use(&self, finished: usize, dropped: &mut HashSet<ProcId>) {
        let mut kept: Vec<ProcId> = self.pr.done_log[finished..]
            .iter()
            .copied()
            .filter(|id| !dropped.contains(id))
            .collect();
        let mut globals_seen = HashSet::default();

        while let Some(id) = kept.pop() {
            if dropped.is_empty() {
                return;
            }

            let Some(ProcTarget::Func(func)) = self.proc(id).target else {
                continue;
            };
            let Some(Some(func)) = self.out.program.funcs.get(func.0 as usize) else {
                continue;
            };
            let (mut funcs, mut globals) = (Vec::new(), Vec::new());

            func.each_use(&mut funcs, &mut globals);

            while let Some(global) = globals.pop() {
                if globals_seen.insert(global) {
                    self.out.program.globals[global as usize].each_use(&mut funcs, &mut globals);
                }
            }

            for func in funcs {
                kept.extend(self.procs_of_func(func).filter(|id| dropped.remove(id)));
            }
        }
    }

    /// The body that `scope` is part of, among the scopes numbered `since` or later. A scope of a file,
    /// or of a struct of a file, first looked at since then is part of none.
    fn body_since(&self, scope: ScopeId, since: usize) -> BodySince {
        let mut found = BodySince::None;
        let mut at = Some(scope);

        while let Some(id) = at
            && id.0 as usize >= since
        {
            let scope = self.scope(id);

            // The outermost procedure decides: what is written in a lambda is part of the body
            // around the lambda.
            match (scope.kind, scope.proc) {
                (ScopeKind::Proc, Some(proc)) => {
                    found = if self.proc(proc).body_state == BodyState::Done {
                        BodySince::Finished
                    } else {
                        BodySince::Unfinished
                    };
                }
                (ScopeKind::Proc | ScopeKind::Block | ScopeKind::Macro, _)
                    if matches!(found, BodySince::None) =>
                {
                    found = BodySince::Unknown;
                }
                _ => {}
            }

            at = scope.parent;
        }

        found
    }

    /// Whether `scope` is part of a body numbered `since` or later that did not finish, or of code
    /// that names no body (a macro expansion).
    fn written_in_attempt(&self, scope: ScopeId, since: usize) -> bool {
        matches!(
            self.body_since(scope, since),
            BodySince::Unfinished | BodySince::Unknown
        )
    }

    /// Whether `ty` is, or points to or holds, a struct, enum or distinct type that an attempt wrote:
    /// one numbered `types` or later and declared in a body scope numbered `scopes` or later. A type
    /// of a file that the attempt was the first to use is not its own, and neither is a procedure type
    /// made on the way: something else may already refer to an instance for it.
    fn declared_in_attempt(&self, ty: TypeId, types: usize, scopes: usize) -> bool {
        let written_in = match self.ty.types.kind(ty) {
            TypeKind::Pointer(inner) => return self.declared_in_attempt(*inner, types, scopes),
            TypeKind::Array {
                elem, ..
            } => return self.declared_in_attempt(*elem, types, scopes),
            _ if (ty.0 as usize) < types => return false,
            TypeKind::Struct(s) => {
                let info = &self.ty.types.structs[s.0 as usize];

                if info.poly_args.iter().any(
                    |arg| matches!(arg, Value::Type(t) if self.declared_in_attempt(*t, types, scopes)),
                ) {
                    return true;
                }

                self.ty.struct_asts.get(s).map(|source| source.scope)
            }
            TypeKind::Enum(_) | TypeKind::Distinct(_) => {
                self.ty.nominal_origins.get(&ty).map(|(_, scope)| *scope)
            }
            _ => return false,
        };

        written_in.is_some_and(|scope| self.written_in_attempt(scope, scopes))
    }

    fn lower_body_inner(&mut self, id: ProcId, slot: &BodySlot) -> Result<()> {
        let Some(ProcTarget::Func(func_id)) = self.proc(id).target else {
            return Ok(());
        };

        let replayed = match slot {
            BodySlot::Kept(body) => self.take_kept_body(id, body),
            _ => None,
        };

        if let Some(func) = replayed {
            if !self.options.verify_stored_bodies {
                self.out.program.funcs[func_id.0 as usize] = Some(func);
                self.note_taken(crate::sema::unit_cache::Taken::Body(id));

                return Ok(());
            }

            // A check of the stored body: lower it as well and compare.
            let result = self.lower_body_code(id, Some(func_id));
            let lowered = self.out.program.funcs[func_id.0 as usize]
                .as_ref()
                .map(|f| self.listing_by_content(f));

            assert_eq!(
                lowered,
                Some(self.listing_by_content(&func)),
                "the stored body of `{}` is not the one lowering it makes",
                self.proc(id).name
            );

            return result;
        }

        self.lower_body_code(id, Some(func_id))
    }

    /// Lower a body into `func_id`, or only typecheck it (`None`: the code is dropped).
    pub(in crate::sema) fn lower_body_code(
        &mut self,
        id: ProcId,
        func_id: Option<ir::FuncId>,
    ) -> Result<()> {
        // Body checking is not a constant's value dependency. Actual emitted
        // body uses are recorded in its FnCtx; #assert/type-only scratch uses
        // must not leak into a surrounding callback/global initializer.
        let captures = std::mem::take(&mut self.out.runtime_storage_dependencies.captures);
        let result = self.lower_body_code_with_runtime_dependencies(id, func_id);

        self.out.runtime_storage_dependencies.captures = captures;
        result
    }

    fn lower_body_code_with_runtime_dependencies(
        &mut self,
        id: ProcId,
        func_id: Option<ir::FuncId>,
    ) -> Result<()> {
        let span = self.proc(id).span;
        let sig = self.signature(id, span)?;
        let lit = self.proc(id).lit.clone();
        let header = lit.header.clone();
        let ir_sig = self.ir_sig(sig.ty, span)?;
        let file = self.scope_file(sig.scope);
        let name = match func_id {
            Some(func_id) => self.out.program.func_names[func_id.0 as usize].clone(),
            None => "typecheck".into(),
        };
        let mut f = FnCtx::new(name, ir_sig, file);

        self.lifetime_begin_body(&mut f, id);

        f.proc = Some(id);
        f.checks_off = header.flags.checks_off();

        if !self.options.array_bounds_check() {
            f.checks_off = f.checks_off.with(ast::CheckBits::NO_ABC);
        }

        f.b.func.inline = match header.flags.inline {
            ast::CallHintFlag::Inline => ir::InlineHint::Always,
            ast::CallHintFlag::NoInline => ir::InlineHint::Never,
            ast::CallHintFlag::None => ir::InlineHint::Default,
        };
        f.b.func.cold = self.proc_has_note(id, crate::sema::COLD_NOTE);
        f.b.func.section = self.proc_note_string(id, SECTION_NOTE);
        self.check_interrupt_handler(id, span)?;
        f.b.func.target_features = header.flags.target_features.as_deref().map(str::to_string);

        if func_id.is_some() && self.options.null_pointer_check() && !header.flags.no_abc() {
            f.b.func.null_checks = true;
            self.note_check_handler(span)?;
        }

        if let Some(name) = &self.proc(id).export {
            f.b.func.linkage = ir::Linkage::Export(name.clone());
        }

        if func_id.is_some() {
            f.b.func.debug_hidden = header.flags.no_debug();
            self.begin_func_debug(&mut f, id, span, &sig.returns);
        }

        if sig.has_context
            && func_id.is_some()
            && header.flags.inline != ast::CallHintFlag::Inline
            && !header.flags.no_debug()
        {
            let (line, col) = self.src.sources.get(span.file).line_col(span.start);

            f.b.func.trace = Some(ir::TraceInfo {
                name: self.proc(id).name.to_string(),
                file: span.file.0,
                line,
                col,
            });
        }

        let module = self.scope(sig.scope).module;
        let scope = self.new_scope(ScopeKind::Proc, Some(sig.scope), module, None);

        self.scope_mut(scope).proc = Some(id);

        if header.flags.lambda == ast::LambdaKind::Expr {
            self.pr.lambda_bodies.insert(scope, sig.scope);
        }

        let Some(body) = self.proc_body(module, &lit)? else {
            // Intrinsic or #compiler without a body: synthesize a forwarding body.
            let Some(func_id) = func_id else {
                return Ok(());
            };
            return self.lower_intrinsic_wrapper(id, func_id, f, &sig, &header);
        };
        let mut next = 0usize;

        if sig.has_context {
            f.take_context_param(f.b.param(0));
            f.b.func.trusted.push(f.b.param(0));
            next = 1;
        }

        for param in &sig.params {
            let incoming = f.b.param(next);

            next += 1;

            // An aggregate arrives as the address of the caller's copy, never null.
            if self.is_memory_type(param.ty) {
                f.b.func.trusted.push(incoming);
            }

            if param.discard {
                if let Some(name) = param.name {
                    let e = self.add_const(scope, name, param.span, Value::Int(0), TypeId::S64);

                    self.pr.discard_params.insert(e);
                }

                continue;
            }

            // An aggregate arrives as the address of the caller's value, which the procedure
            // reads in place unless it takes an address inside it (see `Builder::param_copy`).
            // `#compile_time` procedures may assign to their parameters, so they always copy.
            let compile_time = header
                .flags
                .other
                .iter()
                .any(|flag| flag.name.as_str() == "compile_time");
            let addr = self.param_storage(&mut f, compile_time, param.ty, incoming, param.span)?;

            if !f.type_only
                && let Some(record) = &mut f.lifetimes
            {
                let formal = header
                    .params
                    .iter()
                    .position(|p| p.span == param.span)
                    .expect("runtime formal");

                record.push(
                    f.b.current,
                    crate::ide::lifetimes::LifetimeEvent::Parameter {
                        formal,
                        place: addr,
                        incoming,
                        ty: param.ty,
                        span: param.span,
                    },
                );
            }

            if let Some(name) = param.name {
                self.debug_var(
                    &mut f,
                    scope,
                    name,
                    param.span,
                    (param.ty, addr),
                    next as u32,
                );
                let depth = self.scope(scope).proc_depth;
                let e = self.add_entity(
                    scope,
                    name,
                    param.span,
                    EntityKind::Local {
                        ty: param.ty,
                        addr,
                        depth,
                    },
                    false,
                );

                // `#compile_time` procedures run in the compiler, whose arguments are plain
                // locals.
                if self.is_memory_type(param.ty) && !compile_time {
                    f.immutable.push((addr, Immutable::Argument));
                }

                if let Some(info) = &param.callable {
                    self.pr.callable_entities.insert(e, info.clone());
                }

                if param.using {
                    let mut entry = UsingEntry::Place {
                        ty: param.ty,
                        entity: e,
                    };

                    if let Some(filter) = &param.using_filter {
                        entry = self.filter_using_entry(scope, entry, filter, param.span)?;
                    }

                    self.push_using(scope, entry);
                }
            }
        }

        f.return_types.clone_from(&sig.returns);

        let mut free = self.result_registers();

        for (i, &rt) in sig.returns.iter().enumerate() {
            if self.result_in_memory(&mut free, rt) {
                // The caller's result slot, never null.
                f.b.func.trusted.push(f.b.param(next));
                f.return_outs.push(Some(f.b.param(next)));
                next += 1;
            } else {
                f.return_outs.push(None);
            }

            // Named results get a slot initialized to their default.
            if let Some(name) = sig.return_names[i] {
                // A scalar returned through memory keeps a local of its own, like one returned
                // in a register: a `defer` that assigns it does not change what was returned.
                let addr = if let Some(out) = f.return_outs[i]
                    && self.is_memory_type(rt)
                {
                    out
                } else {
                    let size = self.size_of(rt, span)?;
                    let align = self.align_of(rt, span)?;

                    f.b.alloca(size, align)
                };
                let default = header
                    .returns
                    .iter()
                    .filter(|r| r.name.map(|n| n.name) == Some(name))
                    .find_map(|r| r.default.clone());

                match default {
                    Some(d) => {
                        let op = self.check_expr(&mut f, scope, &d, Some(rt))?;
                        let op = self.convert(&mut f, op, rt, &d)?;
                        let (_, v) = self.rvalue(&mut f, op, d.span)?;

                        self.store_value(&mut f, rt, addr, v, d.span)?;
                    }
                    None => self.init_default(&mut f, rt, addr, span)?,
                }

                // A result named like a parameter is only reachable through `return`.
                if self.scope_names(scope, name).is_none() {
                    self.debug_var(&mut f, scope, name, span, (rt, addr), 0);
                    let depth = self.scope(scope).proc_depth;

                    self.add_entity(
                        scope,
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

                f.named_results.push(Some(addr));
            } else {
                f.named_results.push(None);
            }
        }

        self.note_parameters(&f, scope, &header);

        // Parameters and named results live in an outer scope; the body may shadow them.
        let body_scope = self.new_block_scope(scope, body.span);

        if let Err(error) = self.check_block_stmts(&mut f, body_scope, &body.stmts) {
            // An editor goes on past the statements that failed, and the body's shape is still
            // there to be read: a result owed at its end does not depend on them.
            if self.ed.continues_past_errors() && self.ide_require_parsed_body(body.span).is_ok() {
                let owes = !f.return_types.is_empty()
                    && !f.named_results.iter().all(Option::is_some)
                    && !f.macro_returned
                    && !self.stmts_return(&f, &body.stmts);

                if owes {
                    self.warn_missing_return(&header, body);
                }
            }

            return Err(error);
        }

        self.ide_require_parsed_body(body.span)?;
        // The body is read for what Jai warns about: a result still owed at its end, and
        // statements written after one that leaves the block.
        // Named results are returned at the end (a feature newer than the warning), so a body
        // that names them all is never short of a `return`.
        let reaches_end = self.warn_unreachable(&f, body);

        if f.macro_returned {
            self.ed.macro_returned(id);
        }

        // An editor analysis also drops the warning where the walk shows the end is never
        // reached (`if x >= 0 { return 1; } else if x < 0 { return 2; }` on an unsigned `x`
        // cannot, but the batch compiler keeps its rule and warns).
        let owes_result = !f.return_types.is_empty()
            && !f.named_results.iter().all(Option::is_some)
            && !f.macro_returned
            && !self.stmts_return(&f, &body.stmts)
            && (!self.ed.trusts_reachability() || reaches_end);

        if !f.b.is_terminated() {
            self.emit_fallthrough_return(&mut f, body.span)?;
        }

        self.lifetime_finish_body(&mut f, id, &lit);
        let outs: Vec<_> = f.return_outs.iter().flatten().copied().collect();

        self.check_temporaries(&f, &outs)?;
        let storage_constants = f.runtime_storage_constants;
        let func = f.b.finish();

        if owes_result {
            self.warn_missing_return(&header, body);
        }

        if let Some(func_id) = func_id {
            self.out
                .runtime_storage_dependencies
                .functions
                .insert(func_id, (storage_constants, span));
            self.out.program.funcs[func_id.0 as usize] = Some(func);
        }

        Ok(())
    }

    /// Warn that the procedure with `header` can reach the end of `body` without returning the
    /// result it owes.
    pub(in crate::sema) fn warn_missing_return(
        &mut self,
        header: &ast::ProcHeader,
        body: &ast::Block,
    ) {
        let mut warning = Diagnostic::new(
            Code::ProcNotAllControl,
            header.span,
            "not all control paths return a value",
        )
        .with_label("this procedure can reach its end without returning")
        .with_help("end the body with a `return`; a switch needs a default `case;` or `#complete`");
        // The closing brace is where control runs out.
        let brace = Span::new(
            body.span.file,
            (body.span.end as usize).saturating_sub(1),
            body.span.end as usize,
        );

        if self.src.sources.snippet(brace) == "}" {
            warning = warning.with_note(brace, "the body ends here without a `return`");
        }

        self.warn(warning);
    }

    /// Falling off the end of a body: return named results, or nothing.
    /// Where a parameter lives in the body: aggregates may be read in place
    /// (`Builder::param_copy`), anything else is spilled to a slot.
    fn param_storage(
        &mut self,
        f: &mut FnCtx,
        compile_time: bool,
        ty: TypeId,
        incoming: ir::Val,
        span: Span,
    ) -> Result<ir::Val> {
        if !self.is_memory_type(ty) || compile_time {
            return self.spill(f, ty, incoming, span);
        }

        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let addr = f.b.param_copy(incoming, size, align);

        // The lifetime record sees the copy `spill` would make, elided or not.
        f.lifetime_store(addr, incoming, ty, span);
        Ok(addr)
    }

    /// Ends a body whose control can reach its end: runs the pending `defer`s, then returns nothing if there are no results, returns the named results if every result is named, and otherwise traps with `CheckReason::MissingReturn`.
    pub fn emit_fallthrough_return(&mut self, f: &mut FnCtx, span: Span) -> Result<()> {
        self.emit_defers(f, 0, span)?;

        if f.return_types.is_empty() {
            f.b.ret(Vec::new());
            return Ok(());
        }

        if f.named_results.iter().all(Option::is_some) {
            let mut values = Vec::new();

            for (i, &rt) in f.return_types.clone().iter().enumerate() {
                let addr = f.named_results[i].unwrap();
                let v = if let Some(t) = self.ir_ty(rt) {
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
                } else {
                    addr
                };

                if !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Return {
                            constant: None,
                            value: v,
                            index: i,
                            ty: rt,
                            span,
                        },
                    );
                }

                match f.return_outs[i] {
                    None => values.push(v),
                    // An aggregate's named storage is the caller's memory already.
                    Some(out) => {
                        if let Some(t) = self.ir_ty(rt) {
                            f.b.store(t, out, v);
                        }
                    }
                }
            }

            f.b.ret(values);

            return Ok(());
        }

        // Missing return: trap at runtime, only for an end that control can reach.
        self.emit_trap(f, ir::CheckReason::MissingReturn, span)?;
        Ok(())
    }

    /// Body for `#intrinsic`/`#compiler` declarations referenced as values.
    fn lower_intrinsic_wrapper(
        &mut self,
        id: ProcId,
        func_id: ir::FuncId,
        mut f: FnCtx,
        sig: &Signature,
        _header: &ast::ProcHeader,
    ) -> Result<()> {
        let name = self.proc(id).name;

        if name.as_str() == crate::sema::private_names::RUNTIME_TEMPORARY_STORAGE_SIZE {
            let Operand::Value {
                val, ..
            } = self.runtime_storage_operand(&mut f, sig, self.proc(id).span)?
            else {
                unreachable!();
            };

            f.b.ret(vec![val]);
            self.out.program.funcs[func_id.0 as usize] = Some(f.b.finish());

            return Ok(());
        }

        let start = usize::from(sig.has_context);
        let args: Vec<ir::Val> = (start..f.b.func.sig.params.len())
            .map(|i| f.b.param(i))
            .collect();
        let returns = f.b.func.sig.returns.clone();
        let op = match name.as_str() {
            "memcpy" => ir::Intrinsic::Memcpy,
            "memset" => ir::Intrinsic::Memset,
            "memcmp" => ir::Intrinsic::Memcmp,
            "debug_break" | "compile_time_debug_break" => ir::Intrinsic::DebugBreak,
            _ => ir::Intrinsic::Trap,
        };

        if op == ir::Intrinsic::Trap {
            // Compile-time-only primitives (`#compiler` hooks) have no runtime body. The
            // interpreter calls the hook itself, so only compiled code reaches this stub: say
            // why it stops, instead of a bare trap.
            let text: Arc<[u8]> = format!(
                "runtime error: `{name}` is a compiler primitive; it runs only at compile time\n"
            )
            .into_bytes()
            .into();
            let data = self.out.string_global(&text);
            let data = f.b.global_addr(data);
            let count = f.b.iconst(Ty::I64, text.len() as u64);
            let to_stderr = f.b.iconst(Ty::I8, 1);

            f.b.intrinsic(
                ir::Intrinsic::CompilerWrite,
                vec![data, count, to_stderr],
                &[],
            );
            f.b.intrinsic(op, Vec::new(), &[]);
            f.b.terminate(ir::Term::Unreachable);
        } else {
            let results = f.b.intrinsic(op, args, &returns);

            f.b.ret(results.collect());
        }

        self.out.program.funcs[func_id.0 as usize] = Some(f.b.finish());
        Ok(())
    }

    /// Instantiate a polymorphic procedure with bindings (name → value).
    pub fn instantiate(
        &mut self,
        id: ProcId,
        bindings: Vec<(Sym, Value, TypeId)>,
        span: Span,
    ) -> Result<ProcId> {
        self.keeping_instance_depth(|c| c.instantiate_one(id, bindings, span))
    }

    fn instantiate_one(
        &mut self,
        id: ProcId,
        bindings: Vec<(Sym, Value, TypeId)>,
        span: Span,
    ) -> Result<ProcId> {
        self.check_not_stopped(span)?;
        let mut key = std::mem::take(&mut self.meta.instance_key);

        key.extend(
            bindings
                .iter()
                .map(|(_, v, t)| crate::sema::instance_key_value(v, *t)),
        );

        let existing = self.proc(id).instances.get(key.as_slice()).copied();

        if let Some(inst) = existing {
            key.clear();
            self.meta.instance_key = key;
            self.meta.perf.poly_request(id, true, span);
            self.ide_note_tried_instance(inst);

            // An edit replaced the call that first asked for it: this one is the first now.
            if self.proc(inst).instantiated_at == Span::NONE && !self.ed.sketching() {
                self.pr.procs[inst.0 as usize].instantiated_at = span;
            }

            return Ok(inst);
        }

        self.meta.perf.poly_request(id, false, span);
        let signature_only = self.ide_sketch_refuses(&bindings);

        self.enter_instance(self.proc(id).name, span)?;
        let parent = self.proc(id).scope;
        let scope = self.new_hidden_scope(parent);

        self.note_instance_scope(scope);
        let header = self.proc(id).lit.header.clone();
        let binders = self.poly_binders(&header);
        let mut bound = Vec::new();
        // The instance's header, binders included, is the instance's: it outlives the body
        // that first asked for it, which may be checked again (`ide_replace_body`).
        let lit = self.proc(id).lit.clone();
        let inst = self.pr.next_id(&lit);
        let frame = self.ide_enter(Owner::Signature(inst));

        for (name, value, ty) in &bindings {
            // Declared at its `$T`, so go to definition from the body lands there.
            let binder = binders.iter().find(|(n, _)| n == name).map(|&(_, s)| s);
            let param = header
                .params
                .iter()
                .find(|p| p.name.is_some_and(|n| n.name == *name));
            let id = match (binder, param) {
                (Some(at), _) => self.add_const(scope, *name, at, value.clone(), *ty),
                // `$T: Type`: its parameter's name.
                (None, Some(p)) if p.baked || p.auto_bake => {
                    let at = p.name.map_or(span, |n| n.span);
                    self.add_const(scope, *name, at, value.clone(), *ty)
                }
                // A runtime parameter typed with a bare polymorphic struct binds its name to
                // the instance for the later parameter types; the parameter itself declares
                // the name the body sees.
                (None, Some(p)) => self.new_const(scope, *name, p.span, value.clone(), *ty),
                // The header declares no such name (a `#modify` or the argument's own struct bound
                // it), so no place in the source does: the call is not its declaration.
                (None, None) => self.new_const(scope, *name, span, value.clone(), *ty),
            };
            // An integer argument converts to the integer type a use wants when it fits, as
            // the literal it was written as would. An untyped or polymorphic parameter keeps
            // the argument's own type: `type_of` sees a `cast(u32)` argument as `u32`.
            let declared =
                param.is_none_or(|p| p.ty.as_ref().is_some_and(|t| !super::model::has_poly(t)));

            if declared
                && matches!(value, Value::Int(_))
                && matches!(self.ty.types.kind(*ty), crate::types::TypeKind::Int { .. })
            {
                let entity = self.entity_mut(id);

                entity.untyped_const = true;
                // A parameter written with a type has it.
                entity.own_type = param.is_some();
            }

            bound.push((*name, id));
        }

        if self.ed.is_live() {
            self.ide_note_poly_header(&header, &bound, parent);
        }

        self.ide_leave(frame);

        let p = self.proc(id);
        let (name, pspan, is_macro) = (p.name, p.span, p.is_macro);
        let instance_hash = self.instance_hash(&key);

        self.pr.add(
            inst,
            ProcInfo {
                is_macro,
                code_insert_depth: self.code_insert_depth,
                bindings: Some(scope),
                instantiated_at: span,
                instance_hash,
                generic: Some(id),
                ..ProcInfo::new(name, lit, parent, pspan)
            },
        );
        self.pr.procs[id.0 as usize].instances.insert(key, inst);
        self.note_nested_proc(inst, parent);
        self.ide_note_tried_instance(inst);

        if signature_only {
            self.ed.signature_only(inst);
        }

        self.meta.perf.poly_instance(id, inst, span);

        if let Some(notes) = self.pr.proc_decl_notes.get(&id).cloned() {
            self.pr.proc_decl_notes.insert(inst, notes);
        }

        Ok(inst)
    }
}

impl Compiler {
    /// `@Interrupt`: the hardware enters the procedure, so it cannot take a context, parameters or
    /// a result. (The arch's interrupt-entry code follows from the note where the architecture
    /// has one; see docs/extensions/embedded.md.)
    fn check_interrupt_handler(&mut self, id: ProcId, span: Span) -> Result<()> {
        if !self.proc_has_note(id, INTERRUPT_NOTE) {
            return Ok(());
        }

        let header = &self.proc(id).lit.header;

        if header.flags.c_call()
            && header.flags.no_context()
            && header.params.is_empty()
            && header.returns.is_empty()
        {
            return Ok(());
        }

        err(
            Code::InterruptSignature,
            span,
            "an `@Interrupt` procedure must be `#c_call #no_context` with no parameters and no results",
        )
    }
}
