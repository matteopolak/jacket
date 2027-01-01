//! Explicit deferred-body dependencies, local to one owning compiler/workspace.
use super::{
    Compiler, Diagnostic, EntityId, FileId, HashMap, HashSet, ProcId, Result, ScopeId, Span, err,
    ir, procs, scope,
};
use crate::diagnostics::Code;

#[derive(Default)]
pub(super) struct Dependencies {
    /// Every active lowering records the placeholder reads beneath it. Nested
    /// generators therefore retain their transitive dependency in the caller.
    lowering: Vec<(ProcId, Vec<EntityId>)>,
    pub bodies: HashMap<ProcId, Vec<EntityId>>,
    pub controllers: Vec<ProcId>,
    pub running_runs: HashSet<usize>,
    pub finished_runs: HashSet<usize>,
    pub bindings: HashMap<EntityId, Vec<EntityId>>,
    pub source_scopes: HashMap<FileId, ScopeId>,
}

/// The error for a call, while compiling, of a procedure whose body is being checked.
fn needed_while_compiled(info: &procs::ProcInfo) -> Diagnostic {
    Diagnostic::new(
        Code::CyclicCompileTime,
        info.span,
        format!(
            "`{0}` is needed at compile time while it is still being compiled",
            info.name
        ),
    )
    .with_help(format!(
        "a `#run` cannot call the procedure that contains it: call another procedure, or move the code it needs out of `{0}`",
        info.name
    ))
}

impl Compiler {
    /// Keeps the run of a pending top-level item (an `#insert`, an `#if`) from starting when it
    /// calls `procedure` while the body of that is being checked, which is how the item was
    /// reached: a run that has started cannot be started again, and this item can be expanded
    /// once the body is done. Any other run that does this calls itself, and fails where it does.
    fn check_not_mid_lowering(&mut self, procedure: ProcId) -> Result<()> {
        if self.ns.expanding.is_none() {
            return Ok(());
        }

        let info = self.proc(procedure);

        if info.body_state != procs::BodyState::Lowering {
            return Ok(());
        }

        let error = needed_while_compiled(info);

        self.epochs.in_progress_misses += 1;
        Err(Box::new(error))
    }

    /// Resolve a guaranteed entry call's body before starting a thunk. This keeps
    /// missing semantic bindings parkable at a workspace phase, without capturing
    /// or cancelling an executed caller. Memory effects/calls/control flow stop
    /// this preflight; those paths use the retained interpreter controller.
    pub(super) fn preflight_thunk_entry(&mut self, function: &ir::Func) -> Result<()> {
        if let Some(callee) = initial_direct_callee(function) {
            let procedure = self.procs_of_func(callee).next();

            if let Some(procedure) = procedure {
                self.check_not_mid_lowering(procedure)?;

                if self.proc(procedure).needs_body() {
                    self.lower_body(procedure)?;
                }
            }
        }

        self.preflight_waiting_bodies(function)
    }

    /// A run that has started cannot be started again, so the bodies it reaches by direct calls
    /// through the workspace's own code are checked first, and one that needs a name a metaprogram
    /// intercepting the workspace may still add keeps the run from starting: it is tried again
    /// when more code has arrived, and at the end, when none can. Any other error is left to the
    /// call that reaches the body, and the standard library's bodies are not waited for.
    fn preflight_waiting_bodies(&mut self, function: &ir::Func) -> Result<()> {
        let mut seen = HashSet::default();
        let mut pending = direct_callees(function);

        while let Some(callee) = pending.pop() {
            if !seen.insert(callee) {
                continue;
            }

            let procedure = self.procs_of_func(callee).next();
            let Some(procedure) = procedure else {
                continue;
            };

            if self.is_library_file(self.proc(procedure).span.file) {
                continue;
            }

            self.check_not_mid_lowering(procedure)?;

            if self.proc(procedure).needs_body()
                && let Err(error) = self.lower_body(procedure)
                && self.epochs.waits_for_name(&error)
            {
                return Err(error);
            }

            if let Some(Some(body)) = self.out.program.funcs.get(callee.0 as usize) {
                pending.extend(direct_callees(body));
            }
        }

        Ok(())
    }

    pub(super) fn unresolved_body_placeholders(&self, procedure: ProcId) -> Vec<EntityId> {
        self.diag
            .dependencies
            .bodies
            .get(&procedure)
            .into_iter()
            .flatten()
            .copied()
            .filter(|placeholder| {
                if self.diag.dependencies.bindings.contains_key(placeholder) {
                    return false;
                }

                let entity = self.entity(*placeholder);

                !self
                    .scope_names(entity.scope, entity.name)
                    .is_some_and(|definitions| {
                        definitions.iter().any(|definition| {
                            !matches!(
                                self.entity(*definition).kind,
                                scope::EntityKind::Placeholder
                            )
                        })
                    })
            })
            .collect()
    }

    /// Run or resume a fully checked thunk without replaying an executed prefix.
    /// A debugger stopped inside the code about to run needs the types of its variables, which
    /// are otherwise described once the whole program is written. Describing is idempotent.
    fn describe_types_for_debugger(&mut self) {
        if crate::debugger::attached().is_some() {
            self.collect_debug_types();
        }
    }

    pub(super) fn call_with_dependencies(
        &mut self,
        function: ir::FuncId,
        args: &[u64],
        deferred: &mut Option<Box<Diagnostic>>,
    ) -> std::result::Result<Vec<u64>, crate::interp::Trap> {
        use crate::interp::CompileCall;

        // A finished compile runs no code: what the editor checks now may differ from what a
        // compile that ran it would find (see `Compiler::ide_replace_body`).
        if self.ct.interp.is_closed()
            && let Some(facts) = self.ed.facts_mut()
        {
            facts.closed_calls += 1;
        }

        self.describe_types_for_debugger();
        self.read_lane_candidates();

        let mut call = self
            .ct
            .interp
            .call_for_compiler(&self.out.program, function, args);

        loop {
            match call {
                CompileCall::Complete(result) => return result,
                CompileCall::NeedsBody {
                    function,
                    callable,
                    optional,
                    continuation,
                } => {
                    let ready = match self.satisfy_body_dependency(function, callable, optional) {
                        Ok(ready) => ready,
                        Err(error) => {
                            self.ct
                                .interp
                                .cancel_compiler_call(&self.out.program, continuation);
                            *deferred = Some(error);

                            return Err(crate::interp::Trap::new("compile-time dependency failed"));
                        }
                    };

                    if let Some(error) = self.missing_finished_body(function) {
                        self.ct
                            .interp
                            .cancel_compiler_call(&self.out.program, continuation);
                        *deferred = Some(error);

                        return Err(crate::interp::Trap::new("compile-time dependency failed"));
                    }

                    if callable && ready {
                        self.ct.interp.mark_callable_ready(function);
                    }

                    self.describe_types_for_debugger();
                    self.read_lane_candidates();

                    call = self
                        .ct
                        .interp
                        .resume_for_compiler(&self.out.program, continuation);
                }
                CompileCall::NeedsTypeTable {
                    continuation,
                } => {
                    if let Err(error) = self.refresh_type_table() {
                        self.ct
                            .interp
                            .cancel_compiler_call(&self.out.program, continuation);
                        *deferred = Some(error);

                        return Err(crate::interp::Trap::new("the type table cannot be made"));
                    }

                    self.ct.interp.answer_type_table();

                    call = self
                        .ct
                        .interp
                        .resume_for_compiler(&self.out.program, continuation);
                }
                CompileCall::NeedsCodeExport {
                    code,
                    continuation,
                } => {
                    // Without nodes to give, the call that resumes takes the plain ones.
                    let nodes = self.export_code_typed(code);

                    self.ct.interp.code_export = Some(nodes);

                    call = self
                        .ct
                        .interp
                        .resume_for_compiler(&self.out.program, continuation);
                }
                CompileCall::NeedsSpecialization {
                    site,
                    args,
                    continuation,
                } => {
                    match self.specialize(site, args) {
                        Ok(ty) => self.ct.interp.answer_specialization(ty),
                        Err(error) => {
                            self.ct
                                .interp
                                .cancel_compiler_call(&self.out.program, continuation);
                            *deferred = Some(error);

                            return Err(crate::interp::Trap::new("#dynamic_specialize failed"));
                        }
                    }

                    call = self
                        .ct
                        .interp
                        .resume_for_compiler(&self.out.program, continuation);
                }
            }
        }
    }

    /// The error for a procedure whose body is finished but absent from the program. Waiting
    /// for it again would end the same way, so the call stops here and names the procedure.
    fn missing_finished_body(&self, function: ir::FuncId) -> Option<Box<Diagnostic>> {
        let procedure = self.procs_of_func(function).next()?;
        let info = self.proc(procedure);
        let present = matches!(
            self.out.program.funcs.get(function.0 as usize),
            Some(Some(func)) if !func.blocks.is_empty()
        );

        if present || info.body_state != procs::BodyState::Done {
            return None;
        }

        Some(Box::new(Diagnostic::new(
            Code::InternalError,
            info.span,
            format!(
                "internal compiler error: the body of `{}` is finished but missing from the program, so compile-time code that calls it cannot continue",
                info.name
            ),
        )))
    }

    fn satisfy_body_dependency(
        &mut self,
        function: ir::FuncId,
        callable: bool,
        optional: bool,
    ) -> Result<bool> {
        // An initializer a type description named before its body could be built.
        if self.build_initializer_called(function)? {
            return Ok(true);
        }

        let Some(procedure) = self.procs_of_func(function).next() else {
            // Compile-time code with no declaration (a `#run` block) already has its body:
            // made callable, it needs only what it reaches.
            if callable {
                if let Some(error) = self.lower_callable(function) {
                    if error.code == Code::PlaceholderNeverDefined {
                        return Ok(self.reads_unknown());
                    }

                    return Err(error);
                }

                if self.reaches_type_table(function) {
                    self.refresh_type_table()?;
                }

                self.settle_record_reads();
                self.settle_kept_nodes();

                return Ok(true);
            }

            return err(
                Code::InternalError,
                Span::NONE,
                "internal compiler error: a compile-time dependency has no declared procedure",
            );
        };
        let info = self.proc(procedure);

        if info.body_state == procs::BodyState::Lowering {
            if optional {
                // An unrelated foreign call inside this body's generator does
                // not constitute an invocation of the callback being lowered.
                return Ok(false);
            }

            return Err(Box::new(needed_while_compiled(info)));
        }

        self.diag.dependencies.controllers.push(procedure);
        let result = self.satisfy_body_dependency_inner(procedure, function, callable, optional);
        let popped = self.diag.dependencies.controllers.pop();

        debug_assert_eq!(popped, Some(procedure));

        // Code handed to a thread or to C cannot wait for the table when it reads it.
        if callable && result.is_ok() && self.reaches_type_table(function) {
            self.refresh_type_table()?;
        }

        // The run that waits for this body goes on to read the messages.
        self.settle_record_reads();

        result
    }

    /// Running code reaches a body that cannot be lowered yet: it waits for a placeholder that
    /// code defines when it gets there (`init_plugins`). That body is waited for when it is
    /// called. Until then what it reads of the messages it is handed is not known, so the
    /// messages leave nothing out (see `Compiler::set_node_reads`). Always true: the request is met.
    fn reads_unknown(&mut self) -> bool {
        self.note_all_records_read();

        true
    }

    fn satisfy_body_dependency_inner(
        &mut self,
        procedure: ProcId,
        function: ir::FuncId,
        callable: bool,
        optional: bool,
    ) -> Result<bool> {
        loop {
            if !callable && self.proc(procedure).body_state == procs::BodyState::Done {
                return Ok(true);
            }

            let traps = self.ct.traps;
            let executions = self.ct.executions;
            let lowered = if callable {
                self.diag.dependencies.begin_body(procedure);
                let failure = self.lower_callable(function);

                self.diag
                    .dependencies
                    .end_body(procedure, failure.is_some());
                failure.map_or(Ok(()), Err)
            } else {
                self.lower_body(procedure)
            };
            let error = match lowered {
                Ok(()) => return Ok(true),
                Err(error) => error,
            };

            if self.ct.traps != traps {
                return Err(error);
            }

            // An inspection (`optional`) of code a callback may run later does not come to this:
            // that body has to be ready before the callback runs, and is waited for.
            if callable && !optional && error.code == Code::PlaceholderNeverDefined {
                // The code that waits may have added the definition already.
                if self.pull_workspace_sources()? {
                    continue;
                }

                return Ok(self.reads_unknown());
            }

            let placeholders = self.unresolved_body_placeholders(procedure);

            if placeholders.is_empty() || self.ct.executions != executions {
                // A completed generator cannot be replayed merely because a
                // later stage of the body encounters another dependency.
                return Err(error);
            }

            if optional {
                // A retained deferred value must not stall an unrelated C call.
                // Direct callback arguments require readiness; opaque memory
                // receives a nonblocking readiness inspection instead.
                return Ok(false);
            }

            let sources = self.pull_workspace_sources()?;

            if sources {
                continue;
            }

            let completed = self.ct.runs_done;

            self.service_top_level_runs()?;

            if self.ct.runs_done == completed {
                let info = self.proc(procedure);
                let mut diagnostic = Diagnostic::new(Code::CompileTimeDependencyDeadlock, info.span, format!(
                    "compile-time dependency deadlock: body of `{}` awaits an unresolved #placeholder",
                    info.name
                )).with_note(error.span, error.message);

                for placeholder in placeholders {
                    let entity = self.entity(placeholder);

                    diagnostic = diagnostic.with_note(
                        entity.span,
                        format!(
                            "definition required for #placeholder `{}` in its declaring scope",
                            entity.name
                        ),
                    );
                }

                return Err(Box::new(diagnostic));
            }
        }
    }
}

/// The functions `function` calls directly, in any block.
fn direct_callees(function: &ir::Func) -> Vec<ir::FuncId> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.insts)
        .filter_map(|instruction| match instruction {
            ir::Inst::Call(call) => match call.callee {
                ir::Callee::Func(id) => Some(id),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Only register/address preparation and direct thunk-slot accesses may precede
/// the guaranteed call. Never speculate across external memory, a branch,
/// intrinsic or another call. No instruction is executed by this preflight.
fn initial_direct_callee(function: &ir::Func) -> Option<ir::FuncId> {
    let mut slots = HashSet::default();

    for instruction in &function.blocks.first()?.insts {
        match instruction {
            ir::Inst::SlotAddr {
                dst, ..
            } => {
                slots.insert(*dst);
            }
            ir::Inst::Load {
                addr, ..
            }
            | ir::Inst::Store {
                addr, ..
            } if slots.contains(addr) => {}
            ir::Inst::IConst {
                ..
            }
            | ir::Inst::FConst {
                ..
            }
            | ir::Inst::GlobalAddr {
                ..
            }
            | ir::Inst::FuncAddr {
                ..
            }
            | ir::Inst::PtrAdd {
                ..
            } => {}
            ir::Inst::Call(call) => {
                return match call.callee {
                    ir::Callee::Func(id) => Some(id),
                    _ => None,
                };
            }
            _ => return None,
        }
    }

    None
}

impl Dependencies {
    pub(super) fn read_placeholder(&mut self, entity: EntityId) {
        for (_, reads) in &mut self.lowering {
            if !reads.contains(&entity) {
                reads.push(entity);
            }
        }
    }

    pub(super) fn begin_body(&mut self, procedure: ProcId) {
        self.lowering.push((procedure, Vec::new()));
    }

    pub(super) fn end_body(&mut self, procedure: ProcId, failed: bool) {
        let (owner, reads) = self.lowering.pop().expect("paired body lowering");

        debug_assert_eq!(owner, procedure);

        if failed && !reads.is_empty() {
            self.bodies.insert(procedure, reads);
        } else {
            self.bodies.remove(&procedure);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder() -> ir::Builder {
        ir::Builder::new(
            "entry-preflight".into(),
            ir::Sig {
                params: vec![],
                returns: vec![],
                conv: ir::Conv::Jai,
                c_varargs: false,
                c_fixed: 0,
                c_abi: None,
            },
        )
    }

    /// A body that is finished yet absent from the program stops the call with an error naming
    /// the procedure; it used to be waited for again, and again.
    #[test]
    fn a_finished_body_missing_from_the_program_is_an_error() {
        let (done, finished) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            let mut fs = crate::sema::VirtualFs::default();

            fs.insert(
                "/main.jai",
                b"helper :: () -> s64 { return 1; } entry :: () -> s64 { return helper(); } main :: () { entry(); }".as_slice(),
            );
            let mut options = crate::sema::Options::host();

            options.runtime_support = false;
            options.stack_trace = false;
            let mut compiler = Compiler::new(options, std::sync::Arc::new(fs));

            compiler
                .compile_program(std::path::Path::new("/main.jai"))
                .unwrap();
            let find = |name: &str| {
                compiler
                    .out
                    .program
                    .func_names
                    .iter()
                    .position(|n| n == name)
                    .unwrap()
            };
            let (helper, entry) = (find("helper"), find("entry"));
            let function = ir::FuncId(entry as u32);

            compiler.out.program.funcs[helper] = None;
            let mut deferred = None;
            let result = compiler.call_with_dependencies(function, &[], &mut deferred);

            let _ = done.send((result.is_err(), deferred.map(|d| d.message)));
        });

        let (failed, message) = finished
            .recv_timeout(std::time::Duration::from_secs(120))
            .expect("the call kept waiting for a body that is not coming");

        assert!(failed);
        assert!(message.unwrap().contains("`helper`"));
    }

    #[test]
    fn initial_call_preflight_accepts_local_setup_but_not_external_effects_or_branches() {
        let mut b = builder();
        let local = b.alloca(8, 8);
        let zero = b.iconst(ir::Ty::I64, 0);

        b.store(ir::Ty::I64, local, zero);
        let value = b.load(ir::Ty::I64, local);

        b.call(ir::Callee::Func(ir::FuncId(2)), vec![value], &[]);
        assert_eq!(initial_direct_callee(&b.func), Some(ir::FuncId(2)));

        let mut b = builder();
        let global = b.global_addr(ir::GlobalId(0));
        let zero = b.iconst(ir::Ty::I64, 0);

        b.store(ir::Ty::I64, global, zero);
        b.call(ir::Callee::Func(ir::FuncId(2)), vec![], &[]);
        assert_eq!(initial_direct_callee(&b.func), None);

        let mut b = builder();
        let later = b.new_block();

        b.jump(later);
        b.switch_to(later);
        b.call(ir::Callee::Func(ir::FuncId(2)), vec![], &[]);
        assert_eq!(initial_direct_callee(&b.func), None);
    }
}
