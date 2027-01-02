//! The interpreter's side of a debugger (`-debug_compile_time`, `crate::debugger`): what an
//! `Op::Line` does, and the loop that serves a stopped program's requests.
//!
//! Only the debug form of the code has `Op::Line` (`code::build`), so a run without a debugger
//! never gets here.
use std::sync::Arc;

use super::{Call, Interp, Res, TrapKind};
use crate::program_memory::HostAddr;

/// A source position: file, line, column.
pub(super) type Loc = (u32, u32, u32);

use crate::debugger::{
    Breakpoint, Event, FrameInfo, Granularity, Hub, Request, Resume, StopReason, Stream,
    interpolate,
};
use crate::fxhash::HashMap;
use crate::ir::Program;

/// A source line: file id and line.
type Line = (u32, u32);

/// What a `variablesReference` stands for, until the program goes on.
#[derive(Clone, Copy, Debug)]
pub(super) enum Handle {
    /// The locals of the frame at this index of `Interp::calls`.
    Locals(usize),
    /// A value, which has members or elements.
    Place(super::inspect::Place),
}

/// What the program does after a stop, until the next one.
#[derive(Clone, Copy, Debug)]
enum Step {
    Run,
    /// Stop at the next line of this frame (`depth`) or a caller that is not `at`.
    Over {
        depth: usize,
        at: Loc,
        by: Granularity,
    },
    /// Stop at the next line that is not `at`, or in another frame.
    In {
        depth: usize,
        at: Loc,
        by: Granularity,
    },
    /// Stop at the next line of a caller.
    Out {
        depth: usize,
        by: Granularity,
    },
}

impl Step {
    /// Whether `here` is somewhere other than `at` for a step of this `by`.
    fn left(by: Granularity, here: Loc, at: Loc) -> bool {
        match by {
            Granularity::Line => (here.0, here.1) != (at.0, at.1),
            Granularity::Statement => here != at,
        }
    }
}

/// Per-interpreter debugging state.
pub(super) struct DebugState {
    hub: Arc<Hub>,
    /// `Hub::attention` as of the last refresh.
    seen: u64,
    /// How many of the program's files the table was resolved against.
    files: usize,
    table: HashMap<Line, Arc<Vec<Breakpoint>>>,
    step: Step,
    /// The trap now unwinding was shown to the client; cleared when the program runs a statement
    /// again, so a trap caught and followed by another is shown again.
    trap_reported: bool,
    /// Counts outermost calls (a `#run`, a metaprogram's entry).
    run: u64,
    /// Where each active frame lives: the base address of `Interp::calls[i]`'s frame, noted at
    /// the frame's statements (a frame that has run none has no variables to show yet).
    bases: Vec<HostAddr>,
    /// Runs the compiler parked, outermost first.
    pub(super) parked: Vec<Parked>,
    /// The thread that asked for the step under way.
    step_thread: i64,
    /// Steps of parked runs, held as the compiler runs other code for them (`begin_run`).
    held_steps: Vec<(Step, i64)>,
    /// Threads that gave up the baton, by slot: where each stood (native scheduler).
    pub(super) parked_threads: std::collections::BTreeMap<usize, (Vec<Call>, Option<Loc>)>,
    handles: Vec<Handle>,
    /// Where each procedure's variables are, by procedure; emptied when code is built.
    pub(super) layouts:
        std::cell::RefCell<Vec<Option<std::sync::Arc<super::debug_inspect::FuncLayout>>>>,
}

impl DebugState {
    /// The state of an interpreter in a process with a debugger attached, if there is one.
    pub(super) fn attached() -> Option<Box<Self>> {
        crate::debugger::attached().map(|hub| {
            Box::new(Self {
                hub: Arc::clone(hub),
                seen: 0,
                files: 0,
                table: HashMap::default(),
                step: Step::Run,
                step_thread: 0,
                held_steps: Vec::new(),
                trap_reported: false,
                run: 0,
                bases: Vec::new(),
                parked: Vec::new(),
                parked_threads: std::collections::BTreeMap::new(),
                handles: Vec::new(),
                layouts: std::cell::RefCell::default(),
            })
        })
    }

    /// A new outermost call starts: a step that was under way in an earlier one is over, since
    /// stepping out of a `#run` has no caller worth showing.
    ///
    /// When a parked run is waiting for the compiler, the call is the compiler's own work for
    /// that run (it runs a `#run` the missing procedure needs), not a new run: the parked run's
    /// step is held until `end_run`, and the work stops only at breakpoints. Returns whether a
    /// step was held.
    pub(super) fn begin_run(&mut self) -> bool {
        self.run += 1;

        let held = !self.parked.is_empty();

        if held {
            self.held_steps.push((self.step, self.step_thread));
        }

        self.step = Step::Run;
        held
    }

    /// The call `begin_run` started ended.
    pub(super) fn end_run(&mut self, held: bool) {
        if held && let Some((step, thread)) = self.held_steps.pop() {
            self.step = step;
            self.step_thread = thread;
        }
    }

    /// The base address of frame `i`, when it is known.
    pub(super) fn base_of(&self, i: usize) -> Option<HostAddr> {
        self.bases.get(i).copied().filter(|&b| b != HostAddr(0))
    }

    pub(super) fn handle(&mut self, handle: Handle) -> i64 {
        self.handles.push(handle);

        self.handles.len() as i64
    }

    pub(super) fn handle_at(&self, reference: i64) -> Option<Handle> {
        usize::try_from(reference - 1)
            .ok()
            .and_then(|i| self.handles.get(i).copied())
    }

    /// Resolve the hub's breakpoints (by path) to file ids of `program`.
    fn refresh(&mut self, program: &Program) {
        self.seen = self.hub.attention();
        self.files = program.file_paths.len();
        self.table.clear();

        for (path, list) in self.hub.breakpoints() {
            for (file, candidate) in program.file_paths.iter().enumerate() {
                if *candidate == path {
                    for bp in &list {
                        Arc::make_mut(self.table.entry((file as u32, bp.line)).or_default())
                            .push(bp.clone());
                    }
                }
            }
        }
    }
}

impl Interp {
    /// Whether code is being made in its debug form (with `Op::Line`).
    pub(super) fn debugging(&self) -> bool {
        self.debug.is_some()
    }

    /// The program reached the start of a statement at `loc` (`Op::Line`).
    #[cold]
    #[inline(never)]
    pub(super) fn debug_line(
        &mut self,
        program: &Program,
        loc: (u32, u32, u32),
        first: bool,
        stack_base: HostAddr,
    ) -> Res<()> {
        self.loc = Some(loc);

        let depth = self.calls.len();
        let Some(state) = self.debug.as_mut() else {
            return Ok(());
        };
        let here = (loc.0, loc.1);

        state.trap_reported = false;

        if state.bases.len() < depth {
            state.bases.resize(depth, HostAddr(0));
        }

        // Frames above this one have returned.
        state.bases.truncate(depth);

        if let Some(base) = state.bases.last_mut() {
            *base = stack_base;
        }

        if state.hub.is_disconnected() {
            return self.debug_aborted();
        }

        let mut pause = false;

        if state.hub.attention() != state.seen || state.files != program.file_paths.len() {
            state.refresh(program);
            pause = state.hub.take_pause();
        }

        let mut reason = pause.then_some(StopReason::Pause);
        let mut hit = Vec::new();

        // The list is shared, not copied: a hot line looks here at every pass.
        if let Some(list) = state.table.get(&here).cloned() {
            for bp in list.iter() {
                // A breakpoint with a column is that statement's; one without is the line's
                // first.
                if bp.column.map_or(!first, |column| column != loc.2) {
                    continue;
                }

                if self.breakpoint_stops(program, bp) {
                    hit.push(bp.id);
                }
            }

            if !hit.is_empty() {
                reason = Some(StopReason::Breakpoint);
            }
        }

        let stepping_here = self
            .debug
            .as_ref()
            .is_some_and(|state| matches!(state.step, Step::Run))
            || self
                .debug
                .as_ref()
                .is_some_and(|state| state.step_thread == self.debug_thread_id());
        let state = self.debug.as_mut().expect("checked above");

        // A step belongs to the thread that asked for it: the others run meanwhile and stop
        // only at breakpoints.
        if reason.is_none() && stepping_here {
            // A step by line passes the statements that share their line with an earlier one.
            let by_line = |by| by == Granularity::Line && !first;
            let stepped = match state.step {
                Step::Run => false,
                Step::Over {
                    depth: d,
                    at,
                    by,
                } => !by_line(by) && (depth < d || (depth == d && Step::left(by, loc, at))),
                Step::In {
                    depth: d,
                    at,
                    by,
                } => !by_line(by) && (depth != d || Step::left(by, loc, at)),
                Step::Out {
                    depth: d,
                    by,
                } => !by_line(by) && depth < d,
            };

            if stepped {
                reason = Some(StopReason::Step);
            }
        }

        match reason {
            Some(reason) => self.debug_stop(program, reason, hit, None),
            None => Ok(()),
        }
    }

    /// Whether hitting `bp` stops: its condition, its hit count; a log point prints instead.
    fn breakpoint_stops(&mut self, program: &Program, bp: &Breakpoint) -> bool {
        if let Some(condition) = &bp.condition {
            match self.debug_condition(program, condition) {
                Ok(true) => {}
                Ok(false) => return false,
                Err(why) => {
                    // A condition that cannot be read stops, so the user sees why.
                    if let Some(state) = self.debug.as_ref() {
                        state.hub.emit(Event::Console {
                            stream: Stream::Console,
                            text: format!("breakpoint condition `{condition}`: {why}\n"),
                        });
                    }
                }
            }
        }

        let Some(state) = self.debug.as_ref() else {
            return false;
        };

        let count = state.hub.hit(bp.id);

        if bp.hit_count.is_some_and(|h| !h.accepts(count)) {
            return false;
        }

        let Some(message) = &bp.log_message else {
            return true;
        };
        let said = interpolate(message, |text| self.debug_said(program, text));

        if let Some(state) = self.debug.as_ref() {
            state.hub.emit(Event::Console {
                stream: Stream::Console,
                text: format!("{said}\n"),
            });
        }

        false
    }

    /// A procedure failed with `trap`: let the client look at the stack before it unwinds. The
    /// trap goes on afterwards, or the stop error replaces it when the client left.
    #[cold]
    #[inline(never)]
    pub(super) fn debug_trap(&mut self, program: &Program, trap: super::Trap) -> super::Trap {
        let Some(state) = self.debug.as_mut() else {
            return trap;
        };
        let flow = matches!(
            trap.kind,
            Some(
                TrapKind::Exit(_)
                    | TrapKind::ThreadExit(_)
                    | TrapKind::Suspended
                    | TrapKind::Unwound
                    | TrapKind::CompileDependency(_)
                    | TrapKind::Specialize
                    | TrapKind::TypeTable
                    | TrapKind::CodeExport
                    | TrapKind::Stopped
                    | TrapKind::Unknown
            )
        );

        if flow || state.trap_reported {
            return trap;
        }

        state.trap_reported = true;
        self.loc = trap.loc.or(self.loc);

        match self.debug_stop(
            program,
            StopReason::Exception,
            Vec::new(),
            Some(trap.message.clone()),
        ) {
            Ok(()) => trap,
            Err(stopped) => stopped,
        }
    }

    fn debug_aborted<T>(&self) -> Res<T> {
        self.trap_of(TrapKind::Stopped, "compile stopped by the debugger")
    }

    /// The program stops here and answers the client until it is told to go on.
    pub(super) fn debug_stop(
        &mut self,
        program: &Program,
        reason: StopReason,
        breakpoints: Vec<i64>,
        text: Option<String>,
    ) -> Res<()> {
        let hub = Arc::clone(&self.debug.as_ref().expect("debugging").hub);

        hub.set_stopped(true);
        hub.emit(Event::Stopped {
            thread: self.debug_thread_id(),
            reason,
            text,
            breakpoints,
        });

        let depth = self.calls.len();
        let at = self.loc.unwrap_or_default();
        let resumed = loop {
            match hub.next_request() {
                Some(Request::Resume(how)) => break Some(how),
                Some(Request::StackTrace(thread, reply)) => {
                    let _ = reply.send(self.debug_stack_of(program, thread));
                }
                Some(Request::Threads(reply)) => {
                    let _ = reply.send(self.debug_threads(program));
                }
                Some(Request::Scopes {
                    frame,
                    reply,
                }) => {
                    let _ = reply.send(self.debug_scopes(frame));
                }
                Some(Request::Variables {
                    reference,
                    start,
                    count,
                    reply,
                }) => {
                    let _ = reply.send(self.debug_variables(program, reference, start, count));
                }
                Some(Request::Evaluate {
                    frame,
                    expression,
                    reply,
                }) => {
                    let _ = reply.send(self.debug_evaluate(program, frame, &expression));
                }
                Some(Request::Disconnect) | None => break None,
            }
        };

        hub.set_stopped(false);

        if let Some(state) = self.debug.as_mut() {
            state.handles.clear();
        }

        let Some(how) = resumed else {
            return self.debug_aborted();
        };

        let thread = self.debug_thread_id();

        if let Some(state) = self.debug.as_mut() {
            state.step_thread = thread;
            state.step = match how {
                Resume::Continue => Step::Run,
                Resume::Next(by) => Step::Over {
                    depth,
                    at,
                    by,
                },
                Resume::In(by) => Step::In {
                    depth,
                    at,
                    by,
                },
                Resume::Out(by) => Step::Out {
                    depth,
                    by,
                },
            };
        }

        Ok(())
    }

    /// The call stack, innermost first.
    pub(super) fn debug_frames(&self, program: &Program) -> Vec<FrameInfo> {
        let mut frames = self.local_frames(program);

        // Interpreters waiting for this one (a metaprogram driving this workspace).
        if let Some(state) = self.debug.as_ref() {
            for outer in state.hub.outer_stacks() {
                frames.push(compiler_marker());
                frames.extend(outer);
            }
        }

        frames
    }

    /// This interpreter's own frames, and the runs it parked.
    fn local_frames(&self, program: &Program) -> Vec<FrameInfo> {
        let mut frames = Vec::with_capacity(self.calls.len());

        push_frames(program, &self.calls, self.loc, true, &mut frames);

        // Runs the compiler paused to answer a call (`compiler_wait_for_message`, a missing
        // body) wait underneath: their frames follow, set off by a `[compiler]` marker.
        if let Some(state) = self.debug.as_ref() {
            for parked in state.parked.iter().rev() {
                frames.push(compiler_marker());
                push_frames(program, &parked.calls, parked.loc, false, &mut frames);
            }
        }

        frames
    }

    /// This interpreter is about to wait for another one to run: show its stack beneath.
    pub(crate) fn debug_nested_enter(&self, program: &Program) {
        if let Some(state) = self.debug.as_ref() {
            let mut frames = self.local_frames(program);

            // Their memory is not ours to read while another interpreter holds the baton.
            for frame in &mut frames {
                frame.id = -1;
            }

            state.hub.push_outer(frames);
        }
    }

    pub(crate) fn debug_nested_leave(&self) {
        if let Some(state) = self.debug.as_ref() {
            state.hub.pop_outer();
        }
    }

    /// The frames of a run the compiler parked (see `compile_continuation`).
    pub(super) fn debug_park(&mut self) {
        let (calls, loc) = (self.calls.clone(), self.loc);

        if let Some(state) = self.debug.as_mut() {
            state.parked.push(Parked {
                calls,
                loc,
            });
        }
    }

    /// The parked run resumed.
    pub(super) fn debug_unpark(&mut self) {
        if let Some(state) = self.debug.as_mut() {
            state.parked.pop();
        }
    }

    /// A debug-form procedure was made: tell the client which breakpoints now have code.
    pub(super) fn debug_built(&mut self, program: &Program, lines: &[(u32, u32, u32, bool)]) {
        let Some(state) = self.debug.as_mut() else {
            return;
        };

        // Only a statement reads the pause flag, so this must leave the hub's change counter as
        // it was: a pause asked for meanwhile is still news to the next statement.
        let seen = state.seen;

        state.refresh(program);
        state.seen = seen;
        state.layouts.get_mut().clear();

        for &(file, line, col, first) in lines {
            for bp in state
                .table
                .get(&(file, line))
                .into_iter()
                .flat_map(|list| list.iter())
                .filter(|bp| bp.column.map_or(first, |column| column == col))
            {
                state.hub.emit(Event::BreakpointVerified {
                    id: bp.id,
                    line: bp.line,
                    column: bp.column,
                    path: program.file_paths[file as usize].clone(),
                });
            }
        }
    }
}

/// The frame between two runs, where the compiler did its work.
fn compiler_marker() -> FrameInfo {
    FrameInfo {
        id: -1,
        name: "[compiler]".into(),
        path: String::new(),
        line: 0,
        column: 0,
        subtle: true,
    }
}


/// A run the compiler parked while it answers a call: the frames it had and where it was.
pub(super) struct Parked {
    calls: Vec<Call>,
    loc: Option<Loc>,
}

/// Add the frames of `calls`, innermost first, to `frames`. `selectable` frames have variables
/// (their id is their place in `calls`); a parked run's do not.
pub(super) fn push_frames(
    program: &Program,
    calls: &[Call],
    mut loc: Option<Loc>,
    selectable: bool,
    frames: &mut Vec<FrameInfo>,
) {
    let debug_of = |func: crate::ir::FuncId| {
        program
            .funcs
            .get(func.0 as usize)
            .and_then(Option::as_ref)
            .and_then(|f| f.debug.as_deref())
    };
    // A procedure without debug information (a generated thunk) is no frame of the user's.
    let all_hidden = !calls.iter().any(|&(func, _)| debug_of(func).is_some());

    for (i, &(func, call_loc)) in calls.iter().enumerate().rev() {
        let debug = debug_of(func);

        if !all_hidden && debug.is_none() {
            loc = call_loc;

            continue;
        }

        // A thunk has no statement at its call: it is where it was written.
        let place = loc.or_else(|| debug.map(|d| (d.file, d.line, 1)));
        let (path, line, column) = place.map_or_default(|(file, line, col)| {
            (
                program
                    .file_paths
                    .get(file as usize)
                    .cloned()
                    .unwrap_or_default(),
                line,
                col,
            )
        });

        frames.push(FrameInfo {
            id: if selectable {
                i as i64
            } else {
                -1
            },
            name: program
                .func_names
                .get(func.0 as usize)
                .cloned()
                .unwrap_or_else(|| "<procedure>".into()),
            path,
            line,
            column,
            subtle: false,
        });
        loc = call_loc;
    }
}
