//! Entering, running and leaving procedures, trace hooks and runtime hooks.

use super::arith::mask;
#[cfg(not(target_arch = "wasm32"))]
use super::frames::ExecState;
use super::frames::Frame;
#[cfg(debug_assertions)]
use super::frames::poison_registers;
use super::host::Hook;
use super::rets::Rets;
use super::trap::{Trap, TrapKind};
use super::{Interp, MAX_DEPTH, Res, STACK_SIZE, VALUE_STEP_WORDS, exit_forked_child};
use crate::ir::{self, FuncId, Program};
use crate::program_memory::HostAddr;
use crate::program_memory::Registers;

/// Whether a call of `id` through `through` passes values unchanged. A procedure with no body to
/// compare with is left to the call, which reports it.
fn same_widths(program: &Program, id: FuncId, through: &ir::Sig) -> bool {
    let func = program.funcs.get(id.0 as usize).and_then(Option::as_ref);

    func.is_none_or(|f| f.sig.params == through.params && f.sig.returns == through.returns)
}

/// The widths `sig` passes as one number, four bits each: calls compare it instead of the lists.
/// `None` when they do not fit.
pub(super) fn packed_widths(sig: &ir::Sig) -> Option<u64> {
    // Stands between the parameters and the results; the types count from one.
    const RESULTS: u64 = 15;

    if sig.params.len() + sig.returns.len() + 1 > 16 {
        return None;
    }

    let types = |list: &[ir::Ty]| list.iter().map(|&ty| ty as u64 + 1).collect::<Vec<_>>();

    let digits = types(&sig.params)
        .into_iter()
        .chain([RESULTS])
        .chain(types(&sig.returns));

    Some(digits.fold(0, |packed, digit| packed << 4 | digit))
}

/// What a call keeps when its widths do not fit. No procedure has it, so such a call compares the
/// signatures.
pub(super) const UNPACKED_CALL: u64 = u64::MAX;

/// Where the stacks go back to when a fault ends a run (`Interp::guarded`).
pub(super) struct Floor {
    pub(super) sp: u64,
    pub(super) depth: usize,
    /// How many of `Interp::calls` stay.
    pub(super) calls: usize,
}

/// What `exec` saved on entering a frame, to restore when it returns.
pub(super) struct FrameExit {
    pub(super) id: FuncId,
    /// `sp` before the frame.
    pub(super) base: u64,
    saved_loc: Option<(u32, u32, u32)>,
    /// `trace_loc` before the frame, when the program keeps stack traces.
    saved_trace_loc: Option<Option<Option<(u32, u32, u32)>>>,
    /// The `context.stack_trace` slot and its previous top (`trace_enter`).
    pushed: Option<(u64, u64)>,
    /// The caller's profile counts.
    outer: (u64, u64),
}

/// A frame `Interp::enter` pushed.
struct Entered {
    /// `sp` before the frame.
    base: u64,
    /// Address of the frame's slots.
    stack_base: HostAddr,
    /// Its registers.
    regs: Registers,
}

/// Whether `result` is a thread of the sandbox's scheduler switching out (`threads_inline.rs`).
pub(super) fn suspended<T>(result: &Res<T>) -> bool {
    matches!(result, Err(trap) if trap.suspends_frames())
}

/// What a call asked of the interpreter after it closed traps with.
pub const CLOSED: &str = "compile-time code no longer runs: the compile is over";

impl Interp {
    /// Run `func` for C, on whichever thread now holds the baton: on a value stack of its own,
    /// since a thread inside a native call keeps its frames.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn run_callback(
        &mut self,
        program: &Program,
        func: FuncId,
        args: &[u64],
    ) -> Res<Vec<u64>> {
        let stack = self
            .native
            .callback_stacks
            .pop()
            .map_or_else(|| self.new_stack(self.stack_bytes(STACK_SIZE) / 8), Ok)?;
        let outer = self.take_exec_state();

        self.put_exec_state(ExecState {
            stack,
            ..ExecState::default()
        });
        self.call_nesting += 1;
        let result = self.exec(program, func, args);

        self.read_only.seal();
        self.call_nesting -= 1;
        let mine = self.take_exec_state();

        self.put_exec_state(outer);
        self.native.callback_stacks.push(mine.stack);
        result.map(Rets::into_vec)
    }

    // Execution

    /// Call a function with raw argument values.
    pub fn call(&mut self, program: &Program, func: FuncId, args: &[u64]) -> Res<Vec<u64>> {
        if self.closed {
            self.refused_calls += 1;
            return self.trap_of(TrapKind::Closed, CLOSED);
        }

        // Runtime startup loads linked requirements even when the program never
        // calls C. Compile-time pure code need not load another target's libraries;
        // its actual foreign lookups perform the required native initialization.
        if !self.compile_time {
            self.load_required_libraries(program)?;
        }

        if self.stack.is_empty() {
            self.stack = self.new_stack(self.stack_bytes(STACK_SIZE) / 8)?;
            self.sp = 0;
        }

        let (sp, depth, calls) = (self.sp, self.depth, self.calls.len());
        let clock = (self.compile_time && self.call_nesting == 0).then(super::spent::call_begins);

        if clock.is_some() {
            crate::progress::programs::compile_time_began();
        }

        self.call_nesting += 1;

        let held =
            self.call_nesting == 1 && self.debug.as_mut().is_some_and(|debug| debug.begin_run());

        let floor = Floor {
            sp: self.sp,
            depth: self.depth,
            calls,
        };
        let mut result = self.guarded(program, floor, |this| {
            this.unwinding(program, |this| this.exec(program, func, args))
        });

        if self.call_nesting == 1
            && matches!(&result, Err(trap) if trap.kind == Some(TrapKind::Suspended))
        {
            // A thread of the sandbox's scheduler blocked: run the others until this one ends.
            result = self.inline_schedule(program, result);

            if result.is_err() {
                (self.sp, self.depth) = (sp, depth);
                self.calls.truncate(calls);
            }
        }

        self.call_nesting -= 1;

        if let Some(debug) = self.debug.as_mut() {
            debug.end_run(held);
        }

        drop(clock);

        let result = result.map(Rets::into_vec);

        if self.forked_child {
            // Compile-time code forked and the child came back here (its `exec*` failed
            // or it trapped): it must not go on compiling alongside the parent.
            if let Err(t) = &result {
                eprintln!(
                    "error in a process forked by compile-time code: {}",
                    t.message
                );
            }

            exit_forked_child(if result.is_ok() {
                0
            } else {
                127
            });
        }

        result
    }

    /// Runs `body`, which executes or resumes frames. When their calls fill the host's stack, they
    /// come back here as saved frames (`TrapKind::Unwound`), and the innermost goes on from an empty
    /// one: only the interpreter's own limits end a recursion.
    pub(super) fn unwinding(
        &mut self,
        program: &Program,
        body: impl FnOnce(&mut Self) -> Res<Rets>,
    ) -> Res<Rets> {
        let outer = std::mem::replace(&mut self.host_floor, self.depth);
        let mut result = body(self);

        while matches!(&result, Err(trap) if trap.kind == Some(TrapKind::Unwound)) {
            let frames = std::mem::take(&mut self.captured);

            result = self.resume_frames(program, frames);
        }

        self.host_floor = outer;
        result
    }

    /// Run `body` so that a fault in an interpreted load or store ends it with a trap instead
    /// of the process (`guard.rs`): the call stacks go back to `floor`, as if every frame above
    /// it had returned an error. Only compile-time code is guarded, which is where the language
    /// server and `jailint` run untrusted programs.
    pub(super) fn guarded<T>(
        &mut self,
        program: &Program,
        floor: Floor,
        body: impl FnOnce(&mut Self) -> Res<T>,
    ) -> Res<T> {
        if !self.compile_time {
            return body(self);
        }

        let nesting = self.call_nesting;

        match super::guard::guarded(|| body(self)) {
            Ok(result) => result,
            Err(fault) => {
                let trap = self.fault_trap(program, &fault, floor.calls);

                (self.sp, self.depth, self.call_nesting) = (floor.sp, floor.depth, nesting);
                self.calls.truncate(floor.calls);
                Err(trap)
            }
        }
    }

    /// The trap for `fault`, with the procedures running above the `calls` frames the call
    /// started with.
    fn fault_trap(&self, program: &Program, fault: &super::guard::Fault, calls: usize) -> Trap {
        let faulted = self.faulted_op(program, fault, calls);
        let (loc, address, write) = match &faulted {
            Some(op) if op.unsure => (None, op.address, Some(op.write)),
            Some(op) => (op.loc.or(self.loc), op.address, Some(op.write)),
            None => (
                self.loc,
                self.addresses.reported(fault.address),
                fault.write,
            ),
        };
        let access = match write {
            Some(true) => "write to",
            Some(false) => "read from",
            None => "access to",
        };
        let mut trap = Trap::new(format!(
            "invalid memory access: {access} address {address:#x} faulted; it is not memory the program owns",
        ))
        .at(loc)
        .of_kind(Some(TrapKind::MemoryFault));

        for k in (calls.min(self.calls.len())..self.calls.len()).rev() {
            let loc = self.calls.get(k + 1).map_or(loc, |c| c.1);

            if let Some(Some(func)) = program.funcs.get(self.calls[k].0.0 as usize) {
                trap.push_frame(func, loc);
            }
        }

        trap
    }

    /// The access `fault` is of, when an op of the innermost frame above the `calls` ones made it.
    fn faulted_op(
        &self,
        program: &Program,
        fault: &super::guard::Fault,
        calls: usize,
    ) -> Option<super::code::Faulted> {
        let id = self.calls.get(calls..)?.last()?.0.0 as usize;
        let func = program.funcs.get(id)?.as_ref()?;
        let code = &self.frames.get(id)?.as_ref()?.code;

        // The procedure may have changed since it started to run.
        if code.source != super::code::fingerprint(func) {
            return None;
        }

        // The registers are the last thing on the stack (`enter`).
        let end = self.stack.addr() + self.sp;
        let regs = self
            .memory()
            .registers(HostAddr(end.0 - code.regs as u64 * 8));

        self.faulted_access(code, regs, fault)
    }

    /// The body of procedure `id`, or a trap when it has none (yet).
    #[inline(always)]
    fn body<'p>(&mut self, program: &'p Program, id: FuncId) -> Res<&'p ir::Func> {
        match program.funcs.get(id.0 as usize) {
            // Every lowered body has an entry block; one without was released
            // (`Compiler::release_lowered_code`).
            Some(Some(func)) if !func.blocks.is_empty() => {
                if !self.refused_files.is_empty()
                    && self.refused_files.get(func.source_file as usize) == Some(&true)
                {
                    return self.refused_procedure();
                }

                Ok(func)
            }
            _ => self.no_body(program, id),
        }
    }

    /// Compile-time code reached a procedure of a file it may not run (`refuse_files`): what it
    /// would have produced is not known.
    #[cold]
    fn refused_procedure<T>(&mut self) -> Res<T> {
        self.trap_of(
            TrapKind::Unknown,
            "compile-time code is not run in an untrusted workspace",
        )
    }

    /// Makes `body` refuse the procedures of the files marked in `refused` (by file index).
    pub(crate) fn refuse_files(&mut self, refused: Vec<bool>) {
        self.refused_files = refused;
    }

    #[cold]
    pub(super) fn no_body<T>(&mut self, program: &Program, id: FuncId) -> Res<T> {
        self.missing_func = Some(id);
        let name = program
            .func_names
            .get(id.0 as usize)
            .cloned()
            .unwrap_or_default();

        if self.defer_missing_bodies && self.compile_time {
            if self.call_nesting != 1 || !self.compiler_threads_idle() {
                return self.trap(format!(
                    "cannot suspend compile-time body dependency `{name}` across a native callback or managed thread"
                ));
            }

            return self.trap_of(
                TrapKind::CompileDependency(id),
                format!("waiting for the body of `{name}`"),
            );
        }

        self.trap(format!(
            "procedure `{name}` has no body available at this point"
        ))
    }

    /// Call procedure `id` with `args`. This is the way in from outside the dispatch loop;
    /// calls by name in interpreted code use `call_by_name`.
    pub(super) fn exec(&mut self, program: &Program, id: FuncId, args: &[u64]) -> Res<Rets> {
        if let Some(hook) = self
            .hooks
            .get(id.0 as usize)
            .copied()
            .flatten()
            .filter(|hook| hook.active(self.compile_time))
        {
            return self.run_hook(program, hook, args);
        }

        let func = self.body(program, id)?;
        let frame = self.frame(program, id, func);
        let func = frame.body(func);
        let entered = self.enter(program, func, frame)?;
        let n = args.len().min(func.sig.params.len());

        // `enter` checked the frame's registers fit on the stack, and a procedure has at least a
        // register for each parameter.
        entered.regs.set_first(&args[..n]);
        let rets = self.run_entered(program, id, func, frame, &entered)?;

        // The callee left `rets` results at the start of its registers.
        Ok(Rets::collect((0..rets).map(|i| entered.regs.get(i))))
    }

    /// Call a procedure by name from interpreted code: arguments from the registers
    /// `pool[..nargs]` of `regs`, results into the registers `pool[nargs..nargs + nrets]`.
    #[inline(always)]
    pub(super) fn call_by_name(
        &mut self,
        program: &Program,
        regs: Registers,
        pool: &[u32],
        callee: u32,
        nargs: usize,
        nrets: usize,
    ) -> Res<()> {
        let id = FuncId(callee);
        let (args, rets) = pool.split_at(nargs);

        // `code::build` checked every register named in `pool`: each is a register of the
        // caller's frame.
        if self
            .hooks
            .get(callee as usize)
            .copied()
            .flatten()
            .is_some_and(|hook| hook.active(self.compile_time))
        {
            return self.call_hooked(program, id, regs, args, &rets[..nrets]);
        }

        let func = self.body(program, id)?;
        let frame = self.frame(program, id, func);
        let func = frame.body(func);
        let entered = self.enter(program, func, frame)?;

        // `i` is below the callee's parameter count, which `enter` gave registers for.
        for (i, &a) in (0..).zip(args.iter().take(func.sig.params.len())) {
            entered.regs.set(i, regs.get(a));
        }

        let n = self.run_entered(program, id, func, frame, &entered)? as usize;

        // `i` is below the results the callee returned, which sit at the start of its registers.
        for (i, &r) in (0..).zip(rets[..nrets].iter().take(n)) {
            regs.set(r, entered.regs.get(i));
        }

        Ok(())
    }

    /// Call through the procedure value `address`: arguments and results as for `call_by_name`,
    /// followed in `pool` by the block and index of the call in `func` and the halves of its
    /// `packed_widths`.
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "`call_by_name`'s, and the procedure that has the call's signature"
    )]
    pub(super) fn call_pointer(
        &mut self,
        program: &Program,
        func: &ir::Func,
        regs: Registers,
        pool: &[u32],
        address: u64,
        nargs: usize,
        nrets: usize,
    ) -> Res<()> {
        let id = self.func_of(address);
        let &[block, inst, low, high] = &pool[nargs + nrets..nargs + nrets + 4] else {
            unreachable!("`code::build` puts four words after the registers")
        };

        // A procedure that ran has its widths in its frame.
        if let Some(id) = id
            && let Some(Some(frame)) = self.frames.get(id.0 as usize)
            && frame.widths == (u64::from(high) << 32 | u64::from(low))
        {
            return self.call_by_name(program, regs, pool, id.0, nargs, nrets);
        }

        let ir::Inst::Call(call) = &func.blocks[block as usize].insts[inst as usize] else {
            unreachable!("`code::build` names the call")
        };
        let ir::Callee::Indirect(_, sig) = &call.callee else {
            unreachable!("`code::build` names an indirect call")
        };

        if let Some(id) = id
            && same_widths(program, id, sig)
        {
            return self.call_by_name(program, regs, pool, id.0, nargs, nrets);
        }

        let argv: Vec<u64> = pool[..nargs].iter().map(|&a| regs.get(a)).collect();
        let out = match id {
            Some(id) => self.exec_through(program, id, &argv, sig)?,
            None => self.call_address(program, address, &argv, sig)?,
        };

        for (&r, &v) in pool[nargs..nargs + nrets].iter().zip(out.iter()) {
            regs.set(r, v);
        }

        Ok(())
    }

    /// Call procedure `id` through the procedure type `sig`. A cast procedure type may name
    /// other widths than the procedure's own, and each side sees only its own width, as across a
    /// C call.
    pub(super) fn exec_through(
        &mut self,
        program: &Program,
        id: FuncId,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        let Some(Some(func)) = program.funcs.get(id.0 as usize) else {
            return self.exec(program, id, args);
        };

        if same_widths(program, id, sig) {
            return self.exec(program, id, args);
        }

        let own = &func.sig;

        let narrow = |types: &[ir::Ty], values: &[u64]| -> Vec<u64> {
            let types = types.iter().map(Some).chain(std::iter::repeat(None));

            values
                .iter()
                .zip(types)
                .map(|(&v, ty)| ty.map_or(v, |&ty| mask(ty, v)))
                .collect()
        };
        let out = self.exec(program, id, &narrow(&own.params, args))?;

        Ok(narrow(&sig.returns, &out.into_vec()).into())
    }

    /// Call the address `address`, which names no interpreted procedure: a foreign one, or
    /// native code.
    pub(super) fn call_address(
        &mut self,
        program: &Program,
        address: u64,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Res<Rets> {
        match super::proc_addr::proc_of(self.proc_width(), address) {
            Some(super::proc_addr::Proc::Foreign(id)) => self.call_foreign(program, id, args, sig),
            _ if address < 4096 => self.null_trap("call through a null procedure pointer"),
            _ => {
                // Native code of unknown purpose may print.
                crate::progress::before_foreign_call();
                self.call_native(
                    program,
                    address,
                    args,
                    sig,
                    None,
                    super::foreign::NativeScheduling::Short,
                )
            }
        }
    }

    /// Call the hooked procedure `id`: arguments from the registers `args` of `regs`, results into
    /// the registers `rets`. Out of line, so the dispatch loop that `call_by_name` is expanded in
    /// holds only the check that a procedure is hooked, and the code of the hooks cannot change how
    /// the loop is compiled.
    #[inline(never)]
    fn call_hooked(
        &mut self,
        program: &Program,
        id: FuncId,
        regs: Registers,
        args: &[u32],
        rets: &[u32],
    ) -> Res<()> {
        let mut small = [0u64; 8];
        let argv: Vec<u64>;
        let argv = if args.len() <= small.len() {
            for (slot, &a) in small.iter_mut().zip(args) {
                *slot = regs.get(a);
            }

            &small[..args.len()]
        } else {
            argv = args.iter().map(|&a| regs.get(a)).collect();
            &argv
        };
        let out = self.exec(program, id, argv)?;

        for (&r, &v) in rets.iter().zip(out.iter()) {
            regs.set(r, v);
        }

        Ok(())
    }

    /// Push a frame for `func` on the stack: its slots, trace node and registers.
    #[inline(always)]
    fn enter(&mut self, program: &Program, func: &ir::Func, frame: &Frame) -> Res<Entered> {
        #[cfg(all(
            debug_assertions,
            any(unix, windows),
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        super::native_frame::note(self.depth);

        if self.depth + self.depth_deficit >= MAX_DEPTH {
            self.depth_exhausted()?;
        }

        if let Some(lines) = self.lines.as_mut() {
            lines.enter(program, func);
        }

        let base = self.sp;
        let stack_start = self.stack.addr();
        let align = frame.align - 1;
        let start = ((stack_start.0 + base + align) & !align) - stack_start.0;
        let end = start + frame.size + frame.node_size + frame.code.regs as u64 * 8;

        if end > (self.stack.len() * 8) as u64 && !self.stack.grow_to(end, VALUE_STEP_WORDS) {
            return self.trap_of(TrapKind::StackOverflow, "interpreter stack overflow");
        }

        self.sp = end;
        let stack_base = stack_start + start;

        // Registers are not cleared: the IR defines a value before it reads it. Debug builds
        // fill them with a recognizable pattern to catch code that does not.
        // The registers were checked to fit on the stack above.
        let regs = self.memory().registers(frame.regs(stack_base));

        #[cfg(debug_assertions)]
        regs.with(frame.code.regs, poison_registers);
        Ok(Entered {
            base,
            stack_base,
            regs,
        })
    }

    /// Run the procedure in the frame `enter` pushed, whose arguments are in place. Its
    /// results are at the start of its registers; returns how many.
    #[inline(always)]
    fn run_entered(
        &mut self,
        program: &Program,
        id: FuncId,
        func: &ir::Func,
        frame: &Frame,
        entered: &Entered,
    ) -> Res<u32> {
        self.depth += 1;
        self.calls.push((id, self.loc));
        let saved_loc = self.loc;
        let (mut saved_trace_loc, mut pushed) = (None, None);

        if program.stack_trace.is_some() {
            saved_trace_loc = Some(self.trace_loc);

            if frame.node_size != 0 {
                // The callee's first registers are its parameters, which the caller set
                // (`context` is the first).
                let node = self.program_addr(entered.stack_base + frame.size);

                pushed = entered.regs.with(func.sig.params.len(), |args| {
                    self.trace_enter(program, id, func, frame, args, node)
                });
                self.trace_loc = None;
            } else if self.trace_loc.is_none() {
                self.trace_loc = Some(self.loc);
            }
        }

        let outer = if self.profile.is_some() {
            let outer = (self.frame_blocks, self.frame_insts);

            (self.frame_blocks, self.frame_insts) = (0, 0);
            outer
        } else {
            (0, 0)
        };
        let result = self.run_code(program, func, frame, entered.stack_base, entered.regs, None);
        let exit = FrameExit {
            id,
            base: entered.base,
            saved_loc,
            saved_trace_loc,
            pushed,
            outer,
        };

        if suspended(&result) {
            // The thread is switching out: the frame stays on its stack, to be resumed.
            (self.frame_blocks, self.frame_insts) = outer;
            self.capture_frame(exit, frame, entered.stack_base);

            return result;
        }

        self.leave_frame(func, exit, result)
    }

    /// What `run_entered` restores when a frame returns (also for a frame `resume_frames`
    /// resumed).
    #[inline(always)]
    pub(super) fn leave_frame(
        &mut self,
        func: &ir::Func,
        exit: FrameExit,
        mut result: Res<u32>,
    ) -> Res<u32> {
        if let Err(trap) = &mut result {
            trap.push_frame(func, self.loc);
        }

        if let Some(counts) = self.profile.as_mut() {
            counts.add(
                exit.id.0 as usize,
                &func.name,
                self.frame_blocks,
                self.frame_insts,
            );
            (self.frame_blocks, self.frame_insts) = exit.outer;
        }

        if let Some((slot, previous)) = exit.pushed {
            // `slot` is the stack-trace context word `trace_enter` wrote through, in the program's
            // live context memory, and `previous` is the node it held before.
            self.poke(slot, self.layout.pointer_size as usize, previous);
        }

        self.loc = exit.saved_loc;

        if let Some(trace_loc) = exit.saved_trace_loc {
            self.trace_loc = trace_loc;
        }

        self.depth -= 1;
        self.calls.pop();
        self.sp = exit.base;
        result
    }

    /// Push this call onto `context.stack_trace`: the node lives in the caller-visible stack
    /// frame at `node`, and the caller's node learns the line the call was made from.
    /// Returns the context slot and the previous top, to restore on return.
    #[inline]
    fn trace_enter(
        &mut self,
        program: &Program,
        id: FuncId,
        func: &ir::Func,
        frame: &Frame,
        args: &[u64],
        node: u64,
    ) -> Option<(u64, u64)> {
        let layout = program.stack_trace.as_ref()?;
        let n = &layout.node;
        let info = func.trace.as_ref()?;
        let context = *args.first()?;

        if context == 0 {
            return None;
        }

        let slot = context + layout.context;
        let line = self
            .trace_loc
            .unwrap_or(self.loc)
            .map_or(0, |(_, line, _)| line);

        // `context` is the program's live context pointer, so `slot` is its stack-trace word;
        // `previous` and `node` point at stack-trace nodes laid out as `layout.node` describes,
        // `node` inside the frame being entered.
        {
            let word = self.layout.pointer_size as usize;
            let previous = self.peek(slot, word);
            let (mut depth, mut hash) = (1u32, 0xcbf2_9ce4_8422_2325u64);

            if previous != 0 {
                self.poke(previous + n.line_number, 4, u64::from(line));
                depth = (self.peek(previous + n.call_depth, 4) as u32).wrapping_add(1);
                hash = self.peek(previous + n.hash, 8);
            }

            hash = (hash ^ (id.0 as u64) ^ ((line as u64) << 32)).wrapping_mul(0x0100_0000_01b3);
            let info_addr = match frame.trace_info.get() {
                0 => {
                    let addr = self.trace_info(program, id, info);

                    frame.trace_info.set(addr);
                    addr
                }
                addr => addr,
            };

            self.poke(node + n.next, word, previous);
            self.poke(node + n.info, word, info_addr);
            self.poke(node + n.hash, 8, hash);
            self.poke(node + n.call_depth, 4, u64::from(depth));
            self.poke(node + n.line_number, 4, u64::from(info.line));
            self.poke(slot, word, node);
            Some((slot, previous))
        }
    }

    /// The `Stack_Trace_Procedure_Info` of a procedure (name, declaration site, address).
    fn trace_info(&mut self, program: &Program, id: FuncId, info: &ir::TraceInfo) -> u64 {
        if let Some(&addr) = self.trace_infos.get(id.0 as usize)
            && addr != 0
        {
            return addr;
        }

        // The spelling `#file` has, so a frame's file compares equal to it.
        let path = program
            .file_paths
            .get(info.file as usize)
            .map_or_default(|path| crate::paths::program_path(path));
        let Some(layout) = &program.stack_trace else {
            return 0;
        };
        let at = &layout.info;
        let Some(addr) = self.keep(&vec![0; at.size as usize], 16) else {
            return 0;
        };
        let (Some(name), Some(path_data)) = (
            self.keep(info.name.as_bytes(), 1),
            self.keep(path.as_bytes(), 1),
        ) else {
            return 0;
        };
        let (word, data) = (
            self.layout.pointer_size as usize,
            self.layout.builtins().view.data,
        );

        for (offset, size, value) in [
            (at.name, 8, info.name.len() as u64),
            (at.name + data, word, name),
            (at.path, 8, path.len() as u64),
            (at.path + data, word, path_data),
            (at.line, 8, info.line as u64),
            (at.column, 8, info.col as u64),
            (at.procedure_address, word, self.proc_value(program, id)),
        ] {
            // `addr` is a block of `at.size` bytes and every offset written lies within the
            // `Stack_Trace_Procedure_Info` layout.
            self.poke(addr + offset, size, value);
        }

        if self.trace_infos.len() <= id.0 as usize {
            self.trace_infos.resize(id.0 as usize + 1, 0);
        }

        self.trace_infos[id.0 as usize] = addr;
        addr
    }

    fn run_hook(&mut self, program: &Program, hook: Hook, args: &[u64]) -> Res<Rets> {
        match hook {
            Hook::PublicCompiler(index) => {
                let binding = self.public_bindings[index].clone();
                return crate::build::public_api::call(&binding, args, program, self);
            }
            Hook::UnsupportedCompiler(function) => {
                return self.trap(format!(
                    "unsupported compiler operation `{}`",
                    program.func_names[function.0 as usize]
                ));
            }
            Hook::WriteString => {
                let s = args[0];
                let (count, data) = self.fetch_view(s)?;
                let bytes = self.fetch(data, count)?;

                self.effects += 1;
                self.host
                    .write(&bytes, args.get(1).is_some_and(|&v| v & 1 != 0));
            }
            Hook::WriteStrings => {
                let view = args[0];
                let (count, data) = self.fetch_view(view)?;
                let to_stderr = args.get(1).is_some_and(|&v| v & 1 != 0);

                self.effects += 1;

                for i in 0..count {
                    let s = data + i as u64 * self.layout.builtins().view.size;
                    let (n, p) = self.fetch_view(s)?;
                    let bytes = self.fetch(p, n)?;

                    self.host.write(&bytes, to_stderr);
                }
            }
            Hook::DebugBreak => return self.trap("debug_break() was called"),
            Hook::Service => {
                let read = |this: &Self, s: u64| -> Res<Vec<u8>> {
                    let (count, data) = this.fetch_view(s)?;
                    this.fetch(data, count)
                };
                let service = String::from_utf8_lossy(&read(self, args[0])?).into_owned();
                let request = read(self, args[1])?;
                let response = args[2];

                self.effects += 1;
                let reply = self.host.service(&service, &request);
                let count = reply.body.len() as u64;
                let Some(data) = self.keep(&reply.body, 1) else {
                    return self.trap("cannot allocate the service reply");
                };

                if response != 0 {
                    self.store(
                        ir::Ty::I64,
                        response + self.layout.builtins().view.count,
                        count,
                    )?;
                    self.store(
                        ir::Ty::Ptr,
                        response + self.layout.builtins().view.data,
                        data,
                    )?;
                }

                return Ok(Rets::one(reply.status as u64));
            }
            Hook::Unknown => {
                let s = args[0];
                let (count, data) = self.fetch_view(s)?;
                let message = String::from_utf8_lossy(&self.fetch(data, count)?).into_owned();

                return self.trap_of(TrapKind::Unknown, message);
            }
            Hook::HostMonotonicNanos => {
                self.ambient += 1;
                static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                // Start above zero so a reading is never mistaken for an unset value.
                let nanos = ORIGIN
                    .get_or_init(std::time::Instant::now)
                    .elapsed()
                    .as_nanos();

                return Ok(Rets::one((nanos as u64).saturating_add(1_000_000_000)));
            }
            Hook::AssertionFailed {
                context,
                location,
            } => {
                let args = &args[usize::from(context)..];
                let string = |s: &Self, at: u64| -> Res<String> {
                    let (count, data) = s.fetch_view(at)?;
                    Ok(String::from_utf8_lossy(&s.fetch(data, count)?).into_owned())
                };
                let (loc, message) = (args[0], args[1]);
                let path = string(self, loc + location.path)?;
                let line = self.fetch_u64(loc + location.line)? as u32;
                let col = self.fetch_u64(loc + location.column)? as u32;
                let message = string(self, message)?;
                let mut trap = self
                    .trap::<()>(if message.is_empty() {
                        "assertion failed".to_string()
                    } else {
                        format!("assertion failed: {message}")
                    })
                    .unwrap_err();

                trap.assertion = Some(Box::new((path, line, col)));

                if message.is_empty() {
                    trap.kind = Some(TrapKind::BareAssertion);
                }

                return Err(trap);
            }
            Hook::Meta(op, has_context) => {
                self.ambient += 1;
                let Some(workspaces) = self.workspaces() else {
                    return self.trap("this build has no compiler workspaces (Compiler module)");
                };
                let loc = self.loc;

                return crate::build::call(&workspaces, op, has_context, args, self).map_err(
                    |mut t| {
                        t.loc = t.loc.or(loc);
                        t
                    },
                );
            }
            Hook::Lanes(spec) => {
                let spec = crate::ir::LaneSpec::unpack(spec);
                // The operands are the last arguments, after the context pointer if any.
                let (vectors, scalar, to_memory) = spec.operands();
                let operands = vectors + usize::from(scalar) + usize::from(to_memory);
                let result = self.lane_op(spec, &args[args.len() - operands..])?;

                return Ok(if to_memory {
                    Rets::default()
                } else {
                    Rets::one(result)
                });
            }
        }

        Ok(Rets::default())
    }
}

#[cfg(test)]
mod tests {
    use super::packed_widths;
    use crate::ir::{Conv, Sig, Ty};

    fn sig(params: &[Ty], returns: &[Ty]) -> Sig {
        Sig {
            params: params.to_vec(),
            returns: returns.to_vec(),
            conv: Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        }
    }

    #[test]
    fn packed_widths_tell_signatures_apart() {
        let lists: [&[Ty]; 5] = [
            &[],
            &[Ty::I8],
            &[Ty::I64],
            &[Ty::I8, Ty::I8],
            &[Ty::I8, Ty::Ptr],
        ];
        let mut seen = crate::fxhash::HashSet::default();

        for params in lists {
            for returns in lists {
                assert!(seen.insert(packed_widths(&sig(params, returns)).unwrap()));
            }
        }
    }

    #[test]
    fn a_signature_that_does_not_fit_has_no_packed_widths() {
        assert!(
            packed_widths(&sig(&[Ty::F128; 15], &[])).is_some_and(|w| w != super::UNPACKED_CALL)
        );
        assert_eq!(packed_widths(&sig(&[Ty::I8; 15], &[Ty::I8])), None);
    }
}
