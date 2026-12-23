//! Retained compile-time calls. Only the owning compiler may service a dependency.
use super::calls::Floor;
use super::{FuncId, Interp, Program, Res, Rets, TrapKind, threads_inline};

pub(crate) struct CompileContinuation {
    frames: Vec<threads_inline::SuspFrame>,
    stack_top: u64,
    depth: usize,
    calls: usize,
    loc: Option<(u32, u32, u32)>,
    trace_loc: Option<Option<(u32, u32, u32)>>,
    /// The waiting fiber (`Interp::fiber_resume`). It goes with the run: compile-time code the
    /// compiler runs meanwhile switches its own fibers.
    fiber: Option<u64>,
}

pub(crate) enum CompileCall {
    Complete(Res<Vec<u64>>),
    NeedsBody {
        function: FuncId,
        callable: bool,
        optional: bool,
        continuation: CompileContinuation,
    },
    /// `#dynamic_specialize` site `site` waits for the `Type` its arguments at `args` make.
    NeedsSpecialization {
        site: u32,
        args: u64,
        continuation: CompileContinuation,
    },
    /// The code reads the type table of the program so far (`Interp::ct_type_table`).
    NeedsTypeTable {
        continuation: CompileContinuation,
    },
    /// `compiler_get_nodes` waits for `code` with its names and types.
    NeedsCodeExport {
        code: usize,
        continuation: CompileContinuation,
    },
}

impl Interp {
    /// Before handing code to a native callback/worker, its reachable code must
    /// be ready: such frames cannot call back into the owning compiler service.
    pub(super) fn require_callable(&mut self, program: &Program, function: FuncId) -> Res<()> {
        if self.compile_time
            && self.defer_missing_bodies
            && !self.ready_callables.contains(&function)
        {
            self.callable_request = Some((function, false));
            self.no_body(program, function)
        } else {
            Ok(())
        }
    }

    /// Wait for the body of every procedure whose address the program has taken so far, as the
    /// first call through it would.
    pub(crate) fn require_procedure_values(&mut self, program: &Program) -> Res<()> {
        for index in 0..self.proc_values.len() {
            if self.proc_values[index] != 0 && program.funcs.get(index).is_some_and(Option::is_none)
            {
                self.require_callable(program, FuncId(index as u32))?;
            }
        }

        Ok(())
    }

    /// Before a managed thread starts or C gets a callback, the code on the stack must be ready,
    /// with what it reaches: a missing body cannot be waited for while another thread or C runs.
    pub(crate) fn require_running_callables(&mut self, program: &Program) -> Res<()> {
        for k in 0..self.calls.len() {
            let function = self.calls[k].0;

            self.require_callable(program, function)?;
        }

        Ok(())
    }

    pub(crate) fn mark_callable_ready(&mut self, function: FuncId) {
        self.ready_callables.insert(function);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn inspect_callable(&mut self, program: &Program, function: FuncId) -> Res<()> {
        if self.compile_time
            && self.defer_missing_bodies
            && !self.ready_callables.contains(&function)
            && self.inspected_callables.insert(function)
        {
            self.callable_request = Some((function, true));
            self.no_body(program, function)
        } else {
            Ok(())
        }
    }

    /// `#dynamic_specialize` site `site` ran with its arguments at `args`: only the compiler
    /// that owns this run can instantiate the struct, so the run waits for it like for a body.
    pub(super) fn request_specialization(&mut self, site: u32, args: u64) -> Res<Rets> {
        if !self.compile_time {
            return self.trap("#dynamic_specialize runs only at compile time".to_string());
        }

        if !self.defer_missing_bodies || self.call_nesting != 1 || !self.compiler_threads_idle() {
            return self.trap(
                "cannot run #dynamic_specialize inside a native callback or managed thread"
                    .to_string(),
            );
        }

        self.specialize_request = Some((site, args));
        self.trap_of(
            TrapKind::Specialize,
            "waiting for #dynamic_specialize".to_string(),
        )
    }

    /// The `Type` the waiting `#dynamic_specialize` returns once the run is resumed.
    pub(crate) fn answer_specialization(&mut self, ty: u64) {
        self.specialized = Some(ty);
    }

    /// `compiler_get_nodes` needs `code` exported with its names and types, which only the
    /// compiler that owns this run can do: the run waits for it like for a body, and asks again.
    /// Returns where the run cannot wait (a managed thread or a native callback).
    pub(crate) fn wait_for_code_export(&mut self, code: usize) -> Res<()> {
        if !self.defer_missing_bodies || self.call_nesting != 1 || !self.compiler_threads_idle() {
            return Ok(());
        }

        self.export_request = Some(code);
        self.export_waits += 1;
        self.trap_of(
            TrapKind::CodeExport,
            "waiting for the nodes of a code".to_string(),
        )
    }

    /// The table `get_type_table()` returns to the running code. Only the compiler that owns this
    /// run can describe the types, so the run waits for it like for a body. Code that cannot wait
    /// (a managed thread or a native callback) gets the table made before it started.
    pub(crate) fn current_type_table(&mut self) -> Res<(u64, u64)> {
        let made = std::mem::take(&mut self.type_table_made);
        let can_wait = self.compile_time
            && self.defer_missing_bodies
            && self.call_nesting == 1
            && self.compiler_threads_idle();

        if made || !can_wait {
            return Ok(self.ct_type_table);
        }

        self.trap_of(
            TrapKind::TypeTable,
            "waiting for the type table".to_string(),
        )
    }

    /// The compiler has made the table the waiting code reads once the run is resumed.
    pub(crate) fn answer_type_table(&mut self) {
        self.type_table_made = true;
    }

    pub(crate) fn invalidate_callable_inspections(&mut self) {
        self.inspected_callables.clear();
    }

    pub(crate) fn call_for_compiler(
        &mut self,
        program: &Program,
        function: FuncId,
        args: &[u64],
    ) -> CompileCall {
        let outer = std::mem::replace(&mut self.defer_missing_bodies, true);
        let result = self.call(program, function, args);

        self.defer_missing_bodies = outer;
        self.compiler_outcome(result)
    }

    fn compiler_outcome(&mut self, result: Res<Vec<u64>>) -> CompileCall {
        let kind = match &result {
            Err(trap) => trap.kind,
            Ok(_) => None,
        };

        match kind {
            Some(TrapKind::CompileDependency(function)) => {
                let request = self.callable_request.take();

                CompileCall::NeedsBody {
                    function,
                    callable: request.is_some_and(|(id, _)| id == function),
                    optional: request.is_some_and(|(_, optional)| optional),
                    continuation: self.compile_continuation(),
                }
            }
            Some(TrapKind::Specialize) => {
                let (site, args) = self
                    .specialize_request
                    .take()
                    .expect("a specialization trap records its request");

                CompileCall::NeedsSpecialization {
                    site,
                    args,
                    continuation: self.compile_continuation(),
                }
            }
            Some(TrapKind::TypeTable) => CompileCall::NeedsTypeTable {
                continuation: self.compile_continuation(),
            },
            Some(TrapKind::CodeExport) => CompileCall::NeedsCodeExport {
                code: self
                    .export_request
                    .take()
                    .expect("an export trap records its request"),
                continuation: self.compile_continuation(),
            },
            _ => {
                self.callable_request = None;
                CompileCall::Complete(result)
            }
        }
    }

    /// The frames a trap that waits for the compiler parked, and where the stack stood.
    fn compile_continuation(&mut self) -> CompileContinuation {
        let frames = std::mem::take(&mut self.captured);

        self.debug_park();
        debug_assert!(!frames.is_empty(), "compiler entry thunks have bodies");
        CompileContinuation {
            frames,
            stack_top: self.sp,
            depth: self.depth,
            calls: self.calls.len(),
            loc: self.loc,
            trace_loc: self.trace_loc,
            fiber: self.fiber_resume.take(),
        }
    }

    pub(crate) fn resume_for_compiler(
        &mut self,
        program: &Program,
        continuation: CompileContinuation,
    ) -> CompileCall {
        // Compiler service thunks use the same owning stack above the parked
        // frames, and must unwind back to this boundary before resumption.
        self.debug_unpark();
        self.restore_compile_boundary(&continuation);
        self.fiber_resume = continuation.fiber;
        let outer = std::mem::replace(&mut self.defer_missing_bodies, true);

        self.call_nesting += 1;
        let frames = continuation.frames;
        // A fault leaves every parked frame, as an error does; the outermost is the last.
        let floor = Floor {
            sp: frames.last().map_or(self.sp, |frame| frame.exit.base),
            depth: self.depth.saturating_sub(frames.len()),
            calls: self.calls.len().saturating_sub(frames.len()),
        };
        let clock = super::spent::code_runs();
        let result = self
            .guarded(program, floor, |this| {
                this.unwinding(program, |this| this.resume_frames(program, frames))
            })
            .map(Rets::into_vec);

        drop(clock);

        self.call_nesting -= 1;
        self.defer_missing_bodies = outer;
        self.compiler_outcome(result)
    }

    pub(crate) fn cancel_compiler_call(
        &mut self,
        program: &Program,
        continuation: CompileContinuation,
    ) {
        self.restore_compile_boundary(&continuation);
        self.unwind_compile_frames(program, continuation.frames);
    }

    fn restore_compile_boundary(&mut self, continuation: &CompileContinuation) {
        debug_assert_eq!(self.sp, continuation.stack_top);
        debug_assert_eq!(self.depth, continuation.depth);
        debug_assert_eq!(self.calls.len(), continuation.calls);
        self.loc = continuation.loc;
        self.trace_loc = continuation.trace_loc;
    }
}
