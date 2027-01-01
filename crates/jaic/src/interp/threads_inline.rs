//! Threads without OS threads, for the sandbox (the browser has none).
//!
//! All threads run on the one host thread, one at a time, each on a value stack of its own.
//! The interpreter is recursive Rust, so a thread cannot simply be paused where it is: one that
//! blocks (a contended mutex, a condition wait, `pthread_join`, `sleep`) or yields (`sched_yield`,
//! or after `POLLS_BEFORE_SWITCH` polls, so a busy wait progresses) *suspends*. It returns a
//! `TrapKind::Suspended` trap, and every interpreted frame it unwinds through saves its state
//! (`SuspFrame`: block, op, value registers; the frame's memory stays on the thread's value
//! stack). The trap reaches the scheduler loop (`inline_schedule`) in the outermost
//! `Interp::call`, which runs another thread; resuming one rebuilds its frames
//! (`resume_frames`) and runs the foreign call it blocked in again, which then finds its wait
//! over. Blocking calls whose progress cannot be read off the scheduler again keep a `Resume`
//! record (a condition wait that has already released its mutex, a sleep's deadline).
//!
//! * A thread runs when its wait is satisfied; the others are tried round-robin from the one
//!   that just stopped, so runs are deterministic.
//! * When nothing can run, the virtual clock jumps to the earliest deadline (timed waits,
//!   sleeps). Threads that only yielded (polling for something) come after that, so a thread
//!   spinning on a flag another thread sets after a sleep lets the sleep end.
//! * With nothing runnable, no deadline and nobody yielding, it is a deadlock error.
//!
//! * A thread's slot is its id, and Jai code holds it as `pthread_t` (slot plus one, with the
//!   slot's generation in the high half). The slot is free for the next thread once the thread
//!   has finished and its handle is gone (`pthread_join`, `pthread_detach`), so a program that
//!   starts many short threads does not grow the scheduler; a handle kept past that is invalid.
//!   The bookkeeping is `Slots`, shared with the native scheduler.
//!
//! The native interpreter uses real OS threads instead (`threads.rs`).

use std::collections::BTreeSet;

use super::thread_sync::{CondQueues, Mutexes, Slots};
use super::{
    ExecState, Frame, FrameExit, FuncId, Interp, Program, Res, Rets, Trap, TrapKind, ValueStack,
    suspended,
};
use crate::fxhash::HashSet;
use crate::interp::errno::Errno;
use crate::interp::word_or_zero;
use crate::macros::raw_enum;
use crate::program_memory::HostAddr;

raw_enum! {
    /// A foreign procedure the thread schedulers (`threads` and the inline one here) implement.
    pub(super) enum ThreadFn by name {
        Create = "pthread_create",
        Join = "pthread_join",
        TryJoin = "pthread_tryjoin_np",
        Detach = "pthread_detach",
        SelfId = "pthread_self",
        SetName = "pthread_setname_np",
        GetName = "pthread_getname_np",
        MutexInit = "pthread_mutex_init",
        MutexDestroy = "pthread_mutex_destroy",
        MutexLock = "pthread_mutex_lock",
        MutexTryLock = "pthread_mutex_trylock",
        MutexUnlock = "pthread_mutex_unlock",
        CondInit = "pthread_cond_init",
        CondDestroy = "pthread_cond_destroy",
        CondSignal = "pthread_cond_signal",
        CondBroadcast = "pthread_cond_broadcast",
        CondWait = "pthread_cond_wait",
        CondTimedWait = "pthread_cond_timedwait",
        CondTimedWait64 = "__pthread_cond_timedwait64",
        Nanosleep = "nanosleep",
        Nanosleep64 = "__nanosleep64",
        Usleep = "usleep",
        Sleep = "sleep",
        SchedYield = "sched_yield",
        YieldNp = "pthread_yield_np",
        YieldForWait = "jai_sched_yield_for_wait",
    }
}


/// Polls (see `inline_poll`) after which a running thread lets the others run.
const POLLS_BEFORE_SWITCH: u64 = 1_000;

/// Value stack of a thread other than the one `Interp::call` started with.
const THREAD_STACK: usize = 8 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Created, not started yet.
    Pending,
    Running,
    /// Blocked or yielded; `ThreadRec::frames` holds where it stopped.
    Suspended,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    /// Yielded: may run again whenever the others let it.
    None,
    /// The thread a `pthread_t` names; over once that has ended, or its handle has gone.
    Join(u64),
    Mutex(u64),
    Cond(u64),
    /// Only a deadline ends it (sleep).
    Time,
    /// Let the others run before it waits for the embedding page (`jai_sched_yield_for_wait`):
    /// unlike a yield, it may run again as soon as they stop, before the clock jumps to a
    /// sleeper's deadline, since its wait takes real time that moves the clock anyway.
    Host,
}

/// What a blocking call that suspended had done already, for when it runs again.
#[derive(Clone, Copy)]
enum Resume {
    /// `pthread_cond_wait` released `held` levels of its mutex and waits for `token`.
    Cond {
        token: u64,
        held: u32,
    },
    /// `pthread_cond_wait` was woken (or timed out) and waits to take its mutex back.
    Relock {
        held: u32,
        timed_out: bool,
    },
    Sleep {
        until: u64,
    },
    Yield,
}

/// An interpreted frame of a suspended thread.
pub(super) struct SuspFrame {
    pub(super) exit: FrameExit,
    /// The frame's layout and code (`Interp::frame`), which outlive the interpreter's use of
    /// them. Its registers are on the thread's own stack, with its slots.
    frame: *const Frame,
    stack_base: HostAddr,
    /// The op it stopped at: the innermost frame runs that op again (the blocking call), or
    /// starts the block there (a preemption); the others take the results of the call at
    /// that op and go on after it.
    at: usize,
}

// SAFETY: `frame` points into the interpreter's own frame tables, which the scheduler's
// interpreter owns and keeps for its lifetime. A suspended frame is only resumed by that
// interpreter, so it moves to another thread with it and is never used from two at once.
#[allow(unsafe_code)]
unsafe impl Send for SuspFrame {
}

struct ThreadRec {
    func: FuncId,
    argument: u64,
    state: State,
    result: u64,
    /// While suspended: what it waits for, and until when at most.
    wait: Wait,
    deadline: Option<u64>,
    /// Picked because its deadline came: the wait it runs again times out.
    expired: bool,
    resume: Option<Resume>,
    /// While suspended: its frames, innermost first, and its value stack and call state.
    frames: Vec<SuspFrame>,
    exec: Option<ExecState>,
}

impl ThreadRec {
    fn new(func: FuncId, argument: u64, state: State) -> Self {
        ThreadRec {
            func,
            argument,
            state,
            result: 0,
            wait: Wait::None,
            deadline: None,
            expired: false,
            resume: None,
            frames: Vec::new(),
            exec: None,
        }
    }
}

pub(super) struct InlineSched {
    /// Indexed by slot (`slots`); a finished thread's slot is reused once its handle is gone
    /// (`pthread_join`, `pthread_detach`), as in the native scheduler.
    threads: Vec<ThreadRec>,
    /// The slots of threads that have not finished: the only ones a scan visits. Add through
    /// `add` and end through `finish`, which keep it in step.
    live: BTreeSet<usize>,
    slots: Slots,
    /// The thread running now. Thread 0 is the one `Interp::call` started with.
    current: usize,
    mutexes: Mutexes,
    cond_waiters: CondQueues<u64>,
    woken: HashSet<u64>,
    next_token: u64,
    /// Polls since the running thread last let the others run.
    polls: u64,
    /// Value stacks of finished threads, for new ones.
    spare_stacks: Vec<ValueStack>,
}

impl InlineSched {
    /// For a program whose thread handles are `handle_size` bytes.
    fn new(handle_size: u8) -> Self {
        let mut slots = Slots::new(handle_size);

        slots.acquire();
        InlineSched {
            threads: vec![ThreadRec::new(FuncId(0), 0, State::Running)],
            live: BTreeSet::from([0]),
            slots,
            current: 0,
            mutexes: Mutexes::default(),
            cond_waiters: CondQueues::default(),
            woken: HashSet::default(),
            next_token: 1,
            polls: 0,
            spare_stacks: Vec::new(),
        }
    }

    /// The thread slots in use or free.
    #[cfg(test)]
    pub(super) fn slot_count(&self) -> usize {
        self.threads.len()
    }

    /// Put a new thread in a free slot, or in a new one, and return its number.
    fn add(&mut self, thread: ThreadRec) -> usize {
        let id = self.slots.acquire();

        if id == self.threads.len() {
            self.threads.push(thread);
        } else {
            self.threads[id] = thread;
        }

        if self.threads[id].state != State::Finished {
            self.live.insert(id);
        }

        id
    }

    /// Thread `t` has ended. Its slot is free at once when its handle is already gone.
    fn finish(&mut self, t: usize) {
        self.threads[t].state = State::Finished;
        self.live.remove(&t);

        if self.slots.is_released(t) {
            self.free(t);
        }
    }

    /// The handle of thread `t` is gone (joined or detached): its slot is free once it ends.
    fn release_handle(&mut self, t: usize) {
        if self
            .slots
            .release(t, self.threads[t].state == State::Finished)
        {
            self.free(t);
        }
    }

    /// Free the slot of the finished thread `t`, ending every handle to it. Its locks stay
    /// held, as they would for a thread that exited holding them, but no thread that takes
    /// the slot can own them.
    fn free(&mut self, t: usize) {
        self.mutexes.orphan(t);
        self.slots.free(t);
    }

    /// The slot a `pthread_join` or `pthread_detach` handle names, if its handle is still good.
    fn resolve_joinable(&self, handle: u64) -> Option<usize> {
        self.slots
            .resolve(handle)
            .filter(|&t| !self.slots.is_released(t))
    }

    fn satisfied(&self, thread: usize, wait: Wait) -> bool {
        match wait {
            Wait::None => true,
            // Over once the thread ended, or its handle is gone (detached while waiting).
            Wait::Join(handle) => self.slots.resolve(handle).is_none_or(|t| {
                self.threads[t].state == State::Finished || self.slots.is_released(t)
            }),
            Wait::Mutex(addr) => self.mutexes.available_to(addr, thread),
            Wait::Cond(token) => self.woken.contains(&token),
            Wait::Time => false,
            Wait::Host => true,
        }
    }

    /// The threads that have not finished, round-robin after the current one, which comes
    /// last (unless it has finished).
    fn order(&self) -> impl Iterator<Item = usize> + '_ {
        self.live
            .range(self.current + 1..)
            .chain(self.live.range(..=self.current))
            .copied()
    }

    /// May run now without waiting for anything: not started yet, or its wait is over.
    fn ready(&self, t: usize) -> bool {
        let rec = &self.threads[t];

        match rec.state {
            State::Pending => true,
            // `expired`: its deadline passed while another thread waited for the page.
            State::Suspended => {
                rec.expired || (rec.wait != Wait::None && self.satisfied(t, rec.wait))
            }
            State::Running | State::Finished => false,
        }
    }

    fn yielded(&self, t: usize) -> bool {
        let rec = &self.threads[t];
        rec.state == State::Suspended && rec.wait == Wait::None
    }

    /// The suspended thread (other than `except`) with the earliest deadline.
    fn earliest_deadline(&self, except: Option<usize>) -> Option<(u64, usize)> {
        self.order()
            .filter(|&t| Some(t) != except && self.threads[t].state == State::Suspended)
            .filter_map(|t| self.threads[t].deadline.map(|at| (at, t)))
            .min_by_key(|&(at, _)| at)
    }

    /// Whether any other thread could run, now or once the clock moves.
    fn others_can_go_on(&self) -> bool {
        let me = self.current;

        self.order().any(|t| {
            t != me && (self.ready(t) || self.yielded(t) || self.threads[t].deadline.is_some())
        })
    }
}

impl Interp {
    /// Merely allocating a callback gate does not start a thread. Dependency
    /// service may retain the main call only while no other managed stack lives.
    pub(super) fn compiler_threads_idle(&self) -> bool {
        let inline_idle = self
            .isched
            .as_ref()
            .is_none_or(|scheduler| scheduler.live.iter().all(|&t| t == 0));
        inline_idle && self.native.threads_idle()
    }

    /// The slot of the running thread, when the inline scheduler is in use.
    pub(super) fn inline_current_slot(&self) -> Option<usize> {
        self.isched.as_ref().map(|s| s.current)
    }

    /// The saved stacks of the threads that are not running: slot, calls and location.
    pub(super) fn inline_thread_stacks(
        &self,
    ) -> Vec<(usize, Vec<super::Call>, Option<super::debug::Loc>)> {
        let Some(sched) = self.isched.as_ref() else {
            return Vec::new();
        };

        sched
            .live
            .iter()
            .filter(|&&slot| slot != sched.current)
            .map(|&slot| {
                let rec = &sched.threads[slot];

                match &rec.exec {
                    Some(exec) => (slot, exec.calls.clone(), exec.loc),
                    // Not started yet: it is at its first procedure.
                    None => (slot, vec![(rec.func, None)], None),
                }
            })
            .collect()
    }

    fn isched(&mut self) -> &mut InlineSched {
        let handle_size = self.layout.pointer_size;

        self.isched
            .get_or_insert_with(|| Box::new(InlineSched::new(handle_size)))
    }

    /// Whether the running thread may suspend: only in the outermost `Interp::call`, where every
    /// Rust frame between it and the scheduler loop is an interpreted frame that can be saved.
    fn can_suspend(&self) -> bool {
        self.call_nesting == 1 && self.isched.is_some()
    }

    fn suspend<T>(&self) -> Res<T> {
        Err(Trap::new("thread suspended")
            .at(self.loc)
            .of_kind(Some(TrapKind::Suspended)))
    }

    fn take_resume(&mut self) -> Option<Resume> {
        let sched = self.isched();
        let me = sched.current;

        sched.threads[me].resume.take()
    }

    fn set_resume(&mut self, resume: Resume) {
        let sched = self.isched();
        let me = sched.current;

        sched.threads[me].resume = Some(resume);
    }

    /// Foreign procedures the inline scheduler implements. `None`: not one of them.
    pub(super) fn inline_thread_foreign(
        &mut self,
        program: &Program,
        symbol: &str,
        args: &[u64],
    ) -> Option<Res<Vec<u64>>> {
        let arg = |i: usize| word_or_zero(args, i);
        let started = self.multi;
        let fun = ThreadFn::from_name(symbol)?;
        let result: Res<u64> = match fun {
            ThreadFn::Create => self.inline_create(program, arg(0), arg(2), arg(3)),
            ThreadFn::Join => self.inline_join(arg(0), arg(1)),
            ThreadFn::TryJoin => {
                let sched = self.isched();

                match sched.resolve_joinable(arg(0)) {
                    Some(id) if sched.threads[id].state == State::Finished => {
                        let value = sched.threads[id].result;

                        sched.release_handle(id);

                        if arg(1) != 0
                            && let Err(trap) = self.put_ptr(arg(1), value)
                        {
                            return Some(Err(trap));
                        }

                        Ok(0)
                    }
                    Some(_) => {
                        self.inline_poll();
                        Ok(Errno::BUSY.returned())
                    }
                    None => Ok(Errno::INVAL.returned()),
                }
            }
            ThreadFn::Detach => {
                let sched = self.isched();

                Ok(match sched.resolve_joinable(arg(0)) {
                    Some(id) => {
                        sched.release_handle(id);
                        0
                    }
                    None => Errno::INVAL.returned(),
                })
            }
            ThreadFn::SelfId => {
                let sched = self.isched();
                Ok(sched.slots.handle_of(sched.current))
            }
            ThreadFn::SetName | ThreadFn::GetName => self.trap(
                "pthread naming is unsupported by the inline scheduler (no OS pthread identity)",
            ),
            ThreadFn::MutexInit => {
                self.isched().mutexes.init(arg(0));
                Ok(0)
            }
            ThreadFn::MutexDestroy => {
                self.isched().mutexes.destroy(arg(0));
                Ok(0)
            }
            ThreadFn::MutexLock => self.inline_lock(arg(0), 1).map(|()| 0),
            ThreadFn::MutexTryLock => {
                let me = self.isched().current;

                if self.isched().mutexes.try_lock(arg(0), me, 1) {
                    Ok(0)
                } else {
                    self.inline_poll();
                    Ok(Errno::BUSY.returned())
                }
            }
            ThreadFn::MutexUnlock => Ok(match self.inline_unlock(arg(0)) {
                Ok(()) => 0,
                Err(code) => code,
            }),
            ThreadFn::CondInit | ThreadFn::CondDestroy => {
                self.isched().cond_waiters.clear(arg(0));
                Ok(0)
            }
            ThreadFn::CondSignal => {
                self.inline_wake(arg(0), false);
                Ok(0)
            }
            ThreadFn::CondBroadcast => {
                self.inline_wake(arg(0), true);
                Ok(0)
            }
            ThreadFn::CondWait => self.inline_cond_wait(arg(0), arg(1), None),
            ThreadFn::CondTimedWait | ThreadFn::CondTimedWait64 => {
                match self.fetch_timespec(arg(2)) {
                    Ok((secs, nanos)) => {
                        let deadline = secs.saturating_mul(1_000_000_000).saturating_add(nanos);
                        self.inline_cond_wait(arg(0), arg(1), Some(deadline))
                    }
                    Err(trap) => Err(trap),
                }
            }
            // Sleeping and yielding only matter once another thread exists.
            ThreadFn::Nanosleep | ThreadFn::Nanosleep64 if started => {
                match self.fetch_sleep(arg(0)) {
                    Ok(Some(wait)) => {
                        self.inline_sleep(u64::try_from(wait.as_nanos()).unwrap_or(u64::MAX))
                    }
                    // As on OS threads: the host refuses it, with `errno`.
                    Ok(None) => return None,
                    Err(trap) => Err(trap),
                }
            }
            ThreadFn::Usleep if started => self.inline_sleep((arg(0) as u32 as u64) * 1_000),
            ThreadFn::Sleep if started => self.inline_sleep((arg(0) as u32 as u64) * 1_000_000_000),
            ThreadFn::SchedYield | ThreadFn::YieldNp if started => self.inline_yield().map(|()| 0),
            ThreadFn::YieldForWait => self.inline_yield_for_wait(),
            _ => return None,
        };

        Some(result.map(|v| vec![v]))
    }

    fn inline_create(
        &mut self,
        program: &Program,
        out: u64,
        start: u64,
        argument: u64,
    ) -> Res<u64> {
        let Some(func) = self.func_of(start) else {
            return self.trap("pthread_create needs an interpreted thread procedure");
        };

        self.require_callable(program, func)?;
        self.require_running_callables(program)?;
        let sched = self.isched();
        let id = sched.add(ThreadRec::new(func, argument, State::Pending));
        let handle = sched.slots.handle_of(id);

        (self.multi, self.block_preempt) = (true, true);

        if out != 0 {
            self.put_ptr(out, handle)?;
        }

        Ok(0)
    }

    fn inline_join(&mut self, handle: u64, result_out: u64) -> Res<u64> {
        let sched = self.isched();
        let me = sched.current;

        if sched.resolve_joinable(handle).is_none_or(|id| id == me) {
            return Ok(Errno::INVAL.returned());
        }

        self.wait_until(Wait::Join(handle), None)?;
        // Another joiner or a detach may have taken the thread while this one waited.
        let sched = self.isched();
        let Some(id) = sched.resolve_joinable(handle) else {
            return Ok(Errno::INVAL.returned());
        };
        let value = sched.threads[id].result;

        sched.release_handle(id);

        if result_out != 0 {
            self.put_ptr(result_out, value)?;
        }

        Ok(0)
    }

    fn inline_lock(&mut self, addr: u64, count: u32) -> Res<()> {
        loop {
            let me = self.isched().current;

            if self.isched().mutexes.try_lock(addr, me, count) {
                return Ok(());
            }

            self.wait_until(Wait::Mutex(addr), None)?;
        }
    }

    /// Release one level of the mutex; `Err(EPERM)` when the caller does not hold it.
    fn inline_unlock(&mut self, addr: u64) -> Result<(), u64> {
        let me = self.isched().current;

        self.isched()
            .mutexes
            .unlock(addr, me)
            .map(|_| ())
            .map_err(Errno::returned)
    }

    fn inline_cond_wait(&mut self, cond: u64, mutex: u64, deadline: Option<u64>) -> Res<u64> {
        let (held, timed_out) = match self.take_resume() {
            Some(Resume::Relock {
                held,
                timed_out,
            }) => (held, timed_out),
            resume => {
                let (token, held) = match resume {
                    Some(Resume::Cond {
                        token,
                        held,
                    }) => (token, held),
                    _ => self.inline_cond_enter(cond, mutex),
                };
                let outcome = self.wait_until(Wait::Cond(token), deadline);

                if suspended(&outcome) {
                    self.set_resume(Resume::Cond {
                        token,
                        held,
                    });
                    return outcome.map(|_| 0);
                }

                let sched = self.isched();

                sched.woken.remove(&token);
                sched.cond_waiters.remove(cond, token);
                (held, outcome?)
            }
        };

        if held > 0 {
            let relocked = self.inline_lock(mutex, held);

            if suspended(&relocked) {
                self.set_resume(Resume::Relock {
                    held,
                    timed_out,
                });
            }

            relocked?;
        }

        Ok(if timed_out {
            Errno::TIMEDOUT.returned()
        } else {
            0
        })
    }

    /// Release the mutex completely and queue a wait on `cond`: its token and the levels held.
    fn inline_cond_enter(&mut self, cond: u64, mutex: u64) -> (u64, u32) {
        let me = self.isched().current;
        let sched = self.isched();
        let held = sched.mutexes.release_all(mutex, me);
        let token = sched.next_token;

        sched.next_token += 1;
        sched.cond_waiters.enqueue(cond, token);
        (token, held)
    }

    fn inline_wake(&mut self, cond: u64, all: bool) {
        let InlineSched {
            cond_waiters,
            woken,
            ..
        } = self.isched();

        cond_waiters.dequeue(cond, all, |token| {
            woken.insert(token);
        });
    }

    /// Sleeping waits until the virtual clock reaches the deadline, which happens once no
    /// thread can run without it moving (see the module comment).
    fn inline_sleep(&mut self, nanoseconds: u64) -> Res<u64> {
        let until = match self.take_resume() {
            Some(Resume::Sleep {
                until,
            }) => until,
            Some(Resume::Yield) => return Ok(0),
            _ => match self.host.virtual_now_ns() {
                Some(now) if nanoseconds > 0 => now.saturating_add(nanoseconds),
                _ => return self.inline_yield().map(|()| 0),
            },
        };
        let outcome = self.wait_until(Wait::Time, Some(until));

        if suspended(&outcome) {
            self.set_resume(Resume::Sleep {
                until,
            });
        }

        outcome.map(|_| 0)
    }

    /// Let the other threads run, if any can.
    fn inline_yield(&mut self) -> Res<()> {
        if let Some(Resume::Yield) = self.take_resume() {
            return Ok(());
        }

        if !self.can_suspend() || !self.isched().others_can_go_on() {
            return Ok(());
        }

        self.set_resume(Resume::Yield);
        self.suspend_as(Wait::None, None)
    }

    /// `jai_sched_yield_for_wait` (stdlib/Extensions/WebGPU/wasm.jai): the running thread is about to wait
    /// for the embedding page, which stops every thread. First the threads that can run now run
    /// (this one suspends with `Wait::Host`); then the result says whether another thread may
    /// still run later (a sleeper, a yielded thread), so the caller waits in short slices and
    /// asks again. Sleepers whose deadline the page's real time has passed count as ready.
    fn inline_yield_for_wait(&mut self) -> Res<u64> {
        if !self.multi || self.isched.is_none() {
            return Ok(0);
        }

        let resumed = matches!(self.take_resume(), Some(Resume::Yield));

        if let Some(now) = self.host.virtual_now_ns() {
            for rec in &mut self.isched().threads {
                if rec.state == State::Suspended && rec.deadline.is_some_and(|at| at <= now) {
                    rec.expired = true;
                }
            }
        }

        let can_suspend = self.can_suspend();
        let sched = self.isched();
        let me = sched.current;

        if !resumed && can_suspend && sched.order().any(|t| t != me && sched.ready(t)) {
            self.set_resume(Resume::Yield);
            return self.suspend_as(Wait::Host, None);
        }

        Ok(u64::from(self.isched().others_can_go_on()))
    }

    /// A sign that the running thread waits for another one: an atomic compare-and-swap that
    /// fails or writes the value already there (`atomic_read`, a spin on a taken lock), a
    /// `pause`, or a `trylock`/`tryjoin` that finds the mutex or thread busy.
    pub(super) fn inline_poll(&mut self) {
        self.isched().polls += 1;
    }

    /// Called between basic blocks while threads exist: once the running thread has polled
    /// for a while, it yields, so a busy wait progresses. Only polling switches, which keeps
    /// runs deterministic and switches rare.
    pub(super) fn inline_preempt(&mut self, _program: &Program) -> Res<()> {
        let sched = self.isched();

        if sched.polls < POLLS_BEFORE_SWITCH {
            return Ok(());
        }

        sched.polls = 0;

        if !self.can_suspend() || !self.isched().others_can_go_on() {
            return Ok(());
        }

        self.suspend_as(Wait::None, None)
    }

    /// Record what the running thread waits for and unwind it (`TrapKind::Suspended`).
    fn suspend_as<T>(&mut self, wait: Wait, deadline: Option<u64>) -> Res<T> {
        let sched = self.isched();
        let me = sched.current;
        let rec = &mut sched.threads[me];

        rec.wait = wait;
        rec.deadline = deadline;
        self.suspend()
    }

    /// Block the running thread until `wait` holds. `deadline` (absolute virtual nanoseconds)
    /// makes it return `true` instead once it passes. When other threads must run first, this
    /// suspends the thread; the call that blocked runs again when it resumes and comes back
    /// here. `Err` also for a wait nothing can ever satisfy (a deadlock).
    fn wait_until(&mut self, wait: Wait, deadline: Option<u64>) -> Res<bool> {
        let sched = self.isched();
        let me = sched.current;
        let expired = std::mem::take(&mut sched.threads[me].expired);

        if sched.satisfied(me, wait) {
            return Ok(false);
        }

        if expired {
            return Ok(true);
        }

        let now = self.host.virtual_now_ns();

        if let (Some(at), Some(now)) = (deadline, now)
            && now >= at
        {
            return Ok(true);
        }

        let can_suspend = self.can_suspend();
        let sched = self.isched();
        let others_ready = sched.order().any(|t| t != me && sched.ready(t));

        if !others_ready || !can_suspend {
            // Nothing else runs before the clock moves: when this deadline comes first, it is
            // over now.
            let other = sched.earliest_deadline(Some(me)).map(|(at, _)| at);

            if let Some(at) = deadline
                && (other.is_none_or(|o| at <= o) || !can_suspend)
            {
                if let Some(now) = now {
                    self.host.advance_clock(at.saturating_sub(now));
                }

                return Ok(true);
            }

            if !can_suspend || !self.isched().others_can_go_on() {
                return self.trap("deadlock: every thread is blocked");
            }
        }

        self.suspend_as(wait, deadline)
    }

    /// The scheduler loop: `result` is the outcome of the thread `Interp::call` started with,
    /// which has suspended. Runs threads until that one returns.
    pub(super) fn inline_schedule(
        &mut self,
        program: &Program,
        mut result: Res<Rets>,
    ) -> Res<Rets> {
        let main = self.isched().current;

        loop {
            let current = self.isched().current;

            match result {
                Err(trap) if trap.kind == Some(TrapKind::Suspended) => {
                    let frames = std::mem::take(&mut self.captured);
                    let exec = self.take_exec_state();
                    let rec = &mut self.isched().threads[current];

                    rec.frames = frames;
                    rec.exec = Some(exec);
                    rec.state = State::Suspended;
                }
                Ok(rets) if current == main => return Ok(rets),
                Ok(rets) => {
                    let stack = self.take_exec_state().stack;
                    let sched = self.isched();

                    sched.threads[current].result = rets.first().copied().unwrap_or(0);
                    sched.finish(current);
                    sched.spare_stacks.push(stack);
                }
                Err(trap) => {
                    self.inline_back_to(main);

                    if current == main {
                        return Err(trap);
                    }

                    let at = trap
                        .loc
                        .map_or_default(|(_, line, col)| format!(" (line {line}, column {col})"));

                    return Err(trap.map_message(|m| format!("runtime error in a thread: {m}{at}")));
                }
            }

            let Some(next) = self.inline_pick() else {
                // Report where the last thread to stop waits, or else where `main` does.
                let sched = self.isched();
                let loc_of = |t: usize| sched.threads[t].exec.as_ref().and_then(|e| e.loc);
                let loc = loc_of(current).or_else(|| loc_of(main));

                self.inline_back_to(main);
                self.loc = loc;

                return self.trap("deadlock: every thread is blocked");
            };
            let sched = self.isched();

            sched.current = next;
            sched.polls = 0;
            let rec = &mut sched.threads[next];
            let was = rec.state;

            rec.state = State::Running;
            rec.wait = Wait::None;
            rec.deadline = None;
            let (func, argument) = (rec.func, rec.argument);
            let frames = std::mem::take(&mut rec.frames);
            let exec = rec.exec.take();

            result = if was == State::Pending {
                let stack = sched
                    .spare_stacks
                    .pop()
                    .map_or_else(|| self.new_stack(self.stack_bytes(THREAD_STACK) / 8), Ok)?;

                self.put_exec_state(ExecState {
                    stack,
                    ..ExecState::default()
                });
                self.unwinding(program, |this| this.exec(program, func, &[argument]))
            } else {
                self.put_exec_state(exec.unwrap_or_default());
                self.unwinding(program, |this| this.resume_frames(program, frames))
            };
        }
    }

    /// The thread to run next (see the module comment); moves the clock to a deadline if
    /// that is what lets one run. `None`: a deadlock.
    fn inline_pick(&mut self) -> Option<usize> {
        let sched = self.isched();

        if let Some(t) = sched.order().find(|&t| sched.ready(t)) {
            return Some(t);
        }

        if let Some((at, t)) = sched.earliest_deadline(None) {
            sched.threads[t].expired = true;

            if let Some(now) = self.host.virtual_now_ns() {
                self.host.advance_clock(at.saturating_sub(now));
            }

            return Some(t);
        }

        let sched = self.isched();
        sched.order().find(|&t| sched.yielded(t))
    }

    /// After an error: put back the value stack and call state of thread `main`, so the
    /// interpreter can run more code.
    fn inline_back_to(&mut self, main: usize) {
        let sched = self.isched();
        let current = sched.current;

        sched.current = main;
        let live = self.take_exec_state();

        if current == main {
            self.put_exec_state(live);
        } else {
            let sched = self.isched();

            if sched.threads[current].state == State::Running {
                sched.finish(current);
            }

            if !live.stack.is_empty() {
                sched.spare_stacks.push(live.stack);
            }
        }

        let rec = &mut self.isched().threads[main];

        rec.state = State::Running;
        rec.frames.clear();

        if let Some(exec) = rec.exec.take() {
            self.put_exec_state(exec);
        }
    }

    /// `exec` of a suspending thread: save the frame it is unwinding.
    pub(super) fn capture_frame(&mut self, exit: FrameExit, frame: &Frame, stack_base: HostAddr) {
        let at = self
            .suspend_at
            .take()
            .expect("a suspending frame records where");

        self.captured.push(SuspFrame {
            exit,
            frame,
            stack_base,
            at,
        });
    }

    /// Restore trace/context/call state before releasing a compiler-owned wait.
    pub(super) fn unwind_compile_frames(&mut self, program: &Program, frames: Vec<SuspFrame>) {
        let mut result = Err(Trap::new("compile-time dependency cancelled"));

        for frame in frames {
            let func = program.funcs[frame.exit.id.0 as usize]
                .as_ref()
                .expect("suspended compiler frames retain their bodies");

            result = self.leave_frame(func, frame.exit, result);
        }
    }

    /// Continue a suspended thread: run its innermost frame from where it stopped, then each
    /// caller with the results of the frame above it.
    pub(super) fn resume_frames(&mut self, program: &Program, frames: Vec<SuspFrame>) -> Res<Rets> {
        let mut rets: Option<Rets> = None;
        let mut frames = frames.into_iter();

        while let Some(mut f) = frames.next() {
            let func = program.funcs[f.exit.id.0 as usize]
                .as_ref()
                .expect("a suspended frame's procedure has a body");
            // SAFETY: frames are never freed while the interpreter lives (`Interp::frame`).
            #[allow(unsafe_code, reason = "as in `Interp::frame`")]
            let frame = unsafe { &*f.frame };
            let func = frame.body(func);
            let regs = self.memory().registers(frame.regs(f.stack_base));
            let mut op = f.at;

            if let Some(rets) = rets.take() {
                for (r, &v) in frame.code.call_results(func, op).iter().zip(rets.iter()) {
                    // A register of the frame, which `enter` made room for.
                    regs.set(*r, v);
                }

                op += 1;
            }

            (self.frame_blocks, self.frame_insts) = (0, 0);
            self.host_floor = self.depth;
            let result = self.run_code(program, func, frame, f.stack_base, regs, Some(op));

            if suspended(&result) {
                f.at = self
                    .suspend_at
                    .take()
                    .expect("a suspending frame records where");
                self.captured.push(f);
                self.captured.extend(frames);

                return result.map(|_| Rets::default());
            }

            match self.leave_frame(func, f.exit, result) {
                Ok(n) => {
                    // The frame's callee left `n` results at the start of its registers.
                    rets = Some(Rets::collect((0..n).map(|i| regs.get(i))));
                }
                Err(mut trap) => {
                    for f in frames {
                        let func = program.funcs[f.exit.id.0 as usize].as_ref().unwrap();

                        trap = self.leave_frame(func, f.exit, Err(trap)).unwrap_err();
                    }

                    return Err(trap);
                }
            }
        }

        Ok(rets.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_visit_only_threads_that_have_not_finished() {
        let mut sched = InlineSched::new(8);
        let ids: Vec<usize> = (0..3)
            .map(|n| sched.add(ThreadRec::new(FuncId(0), n, State::Pending)))
            .collect();

        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(sched.order().collect::<Vec<_>>(), [1, 2, 3, 0]);
        // One thread ended with its handle gone (slot free), one ended with its handle kept.
        sched.release_handle(ids[0]);
        sched.finish(ids[0]);
        sched.finish(ids[1]);
        assert_eq!(sched.order().collect::<Vec<_>>(), [3, 0]);
        sched.current = 3;
        assert_eq!(sched.order().collect::<Vec<_>>(), [0, 3]);
        // A new thread takes the free slot and is scanned again.
        let again = sched.add(ThreadRec::new(FuncId(0), 9, State::Pending));

        assert_eq!(again, 1);
        assert_eq!(sched.order().collect::<Vec<_>>(), [0, 1, 3]);
    }
}
