//! Thread, mutex and condition operations of the interpreter.
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::pthread;
#[cfg(not(windows))]
use super::sched::NATIVE_STACK;
use super::sched::{Block, GThread, PREEMPT_TICKS, Sched, Shared, THREAD_STACK};
#[cfg(windows)]
use super::win32;
#[cfg(not(windows))]
use super::worker::run_worker;
use super::worker::{absolute_deadline, join_ended_worker};
use crate::interp::errno::Errno;
use crate::interp::posix::PosixAbi;
use crate::interp::threads_inline::ThreadFn;
use crate::interp::word_or_zero;
use crate::interp::{ExecState, Interp, Program, Res, Trap, Ty, ir};

impl crate::interp::platform::NativeState {
    /// No thread but the first is alive.
    pub(in crate::interp) fn threads_idle(&self) -> bool {
        self.shared
            .as_ref()
            .is_none_or(|shared| shared.lock().only_first_live())
    }
}

impl Interp {
    /// Whether the running thread may use the interpreter (and the compiler behind it): no
    /// scheduler exists, or a thread holds the baton outside a native call, which is the
    /// running one since interpreted code got here.
    pub(crate) fn holds_baton(&self) -> bool {
        self.native.shared.as_ref().is_none_or(|shared| {
            let s = shared.lock();
            s.current().is_some() && !shared.holder.is_inside()
        })
    }

    /// The slot of the thread holding the baton, once there is a scheduler.
    pub(in crate::interp) fn native_current_slot(&self) -> Option<usize> {
        self.native
            .shared
            .as_ref()
            .and_then(|shared| shared.lock().current())
    }

    /// The scheduler, made on first use (a thread, a lock, or a thunk C may call).
    pub(in crate::interp) fn shared(&mut self) -> Arc<Shared> {
        if let Some(shared) = &self.native.shared {
            return shared.clone();
        }

        let shared = Shared::new(
            std::ptr::from_mut::<Interp>(self) as usize,
            self.layout.pointer_size,
        );

        self.baton_wanted = shared.wanted.clone();
        self.native.shared = Some(shared.clone());
        shared
    }

    /// Runs `call`, a native call, during which other threads may take the baton and C may call
    /// interpreted procedures back; `blocking`: it is one that waits, so they get it at once.
    pub(in crate::interp) fn while_others_may_run<T>(
        &mut self,
        blocking: bool,
        call: impl FnOnce() -> T,
    ) -> T {
        let interp = std::ptr::from_mut::<Interp>(self) as usize;
        let Some(shared) = self.native.shared.as_ref().map(Arc::as_ptr) else {
            return call();
        };
        // SAFETY: the interpreter keeps its scheduler until it is shut down, which its owner does
        // when no code of it runs, and which joins its other threads first. The reference does not
        // borrow the interpreter, which a callback uses during the call; counting it would be a
        // good part of what a short call costs.
        let shared = unsafe { &*shared };
        let me = shared.enter_native(interp, blocking);
        let result = crate::interp::native::calling_out((shared.key(), me), call);

        shared.leave_native(me);
        result
    }

    /// Runs `fork`, a native call after which there may be two processes; `in_copy` tells from its
    /// result whether this is the new one, which goes on without the other threads. No other
    /// thread is in the middle of changing the scheduler when it is copied: this one has its lock.
    pub(in crate::interp) fn while_forking<T>(
        &mut self,
        fork: impl FnOnce() -> T,
        in_copy: impl FnOnce(&T) -> bool,
    ) -> T {
        let Some(shared) = self.native.shared.clone() else {
            return fork();
        };
        let mut s = shared.lock();
        let result = fork();

        if in_copy(&result) {
            s.keep_only_current();
        }

        result
    }

    /// Whether a thread is waiting for the baton.
    pub(in crate::interp) fn baton_requested(&mut self) -> bool {
        self.shared().holder.callback_waiting()
    }

    pub(super) fn with_sched<R>(&mut self, f: impl FnOnce(&mut Sched) -> R) -> R {
        let shared = self.shared();
        let mut s = shared.lock();
        let out = f(&mut s);

        if std::mem::take(&mut s.woke) {
            shared.cv.notify_all();
        }

        out
    }

    pub(super) fn me(&mut self) -> usize {
        self.with_sched(|s| s.current().unwrap_or(0))
    }

    /// Foreign procedures the thread scheduler implements itself. `None`: not one of them.
    pub(in crate::interp) fn thread_foreign(
        &mut self,
        program: &Program,
        symbol: &str,
        args: &[u64],
    ) -> Option<Res<Vec<u64>>> {
        // A declaration may pass fewer words than the Win32 call has parameters; the rest are 0.
        let arg = |i: usize| word_or_zero(args, i);
        let started = self.multi;
        let Some(fun) = ThreadFn::from_name(symbol) else {
            return self.win32_foreign(program, symbol, args);
        };
        let result: Res<u64> = match fun {
            ThreadFn::Create => self.thread_create(program, arg(0), arg(2), arg(3)),
            ThreadFn::Join => self.thread_join(arg(0), arg(1)),
            ThreadFn::TryJoin => self.thread_try_join(arg(0), arg(1)),
            ThreadFn::Detach => Ok(self.thread_detach(arg(0))),
            ThreadFn::SelfId => Ok(self.with_sched(|s| s.handle_of(s.current().unwrap_or(0)))),
            ThreadFn::SetName | ThreadFn::GetName => self.pthread_name(program, fun, args),
            ThreadFn::MutexInit => {
                self.with_sched(|s| s.mutexes.init(arg(0)));
                Ok(0)
            }
            ThreadFn::MutexDestroy => {
                self.with_sched(|s| s.mutexes.destroy(arg(0)));
                Ok(0)
            }
            ThreadFn::MutexLock => self.lock_mutex(arg(0), 1).map(|()| 0),
            ThreadFn::MutexTryLock => Ok(if self.try_lock_mutex(arg(0)) {
                0
            } else {
                Errno::BUSY.returned()
            }),
            ThreadFn::MutexUnlock => Ok(self.unlock_mutex(arg(0)).err().unwrap_or(0)),
            ThreadFn::CondInit | ThreadFn::CondDestroy => {
                self.with_sched(|s| s.cond_waiters.clear(arg(0)));
                Ok(0)
            }
            ThreadFn::CondSignal => {
                self.wake_cond(arg(0), false);
                Ok(0)
            }
            ThreadFn::CondBroadcast => {
                self.wake_cond(arg(0), true);
                Ok(0)
            }
            ThreadFn::CondWait => self.cond_wait(arg(0), arg(1), None),
            ThreadFn::CondTimedWait | ThreadFn::CondTimedWait64 => {
                match self.fetch_timespec(arg(2)) {
                    Ok((secs, nanos)) => {
                        let deadline = absolute_deadline(secs, nanos);

                        self.cond_wait(arg(0), arg(1), Some(deadline))
                            .map(|code| timed_out_for(program, code))
                    }
                    Err(trap) => Err(trap),
                }
            }
            // Sleeping and yielding only matter once another thread may exist.
            ThreadFn::Nanosleep | ThreadFn::Nanosleep64 if started => {
                match self.fetch_sleep(arg(0)) {
                    Ok(Some(wait)) => self.sleep_for(wait),
                    // What answers the call without threads refuses it, with `errno`.
                    Ok(None) => return None,
                    Err(trap) => Err(trap),
                }
            }
            ThreadFn::Usleep if started => {
                self.sleep_for(Duration::from_micros(arg(0) as u32 as u64))
            }
            ThreadFn::Sleep if started => self.sleep_for(Duration::from_secs(arg(0) as u32 as u64)),
            ThreadFn::SchedYield | ThreadFn::YieldNp if started => self.yield_now().map(|()| 0),
            _ => return self.win32_foreign(program, symbol, args),
        };

        Some(result.map(|v| vec![v]))
    }

    /// Naming is an OS operation; scheduler ids must never cross the native ABI.
    fn pthread_name(&mut self, program: &Program, fun: ThreadFn, args: &[u64]) -> Res<u64> {
        if program.cross_target {
            return self
                .trap("pthread naming is unsupported for a cross-target interpreter program");
        }

        let Some(set_arity) = pthread::set_arity() else {
            return self.trap("pthread naming is unsupported on this interpreter host");
        };
        let setting = fun == ThreadFn::SetName;

        if args.len()
            != if setting {
                set_arity
            } else {
                3
            }
        {
            return self.trap("pthread naming signature does not match this interpreter host");
        }

        let shared = self.shared();
        // Retain the scheduler lock through the short native operation: teardown and
        // adopted-slot recycling cannot invalidate the OS identity while it is used.
        let sched = shared.lock();
        let id = if setting && set_arity == 1 {
            sched.current().unwrap_or(0)
        } else {
            let Some(id) = sched.resolve(args[0]) else {
                return self.trap("pthread naming requires a live scheduler thread identity");
            };
            id
        };
        let Some(thread) = sched
            .threads
            .get(id)
            .filter(|thread| !thread.finished && !thread.cancelled)
        else {
            return self.trap("pthread naming requires a live scheduler thread identity");
        };
        let Some(handle) = thread
            .worker
            .as_ref()
            .and_then(pthread::worker_identity)
            .or(thread.native_pthread)
        else {
            return self
                .trap("pthread naming has no retained native identity for this scheduler thread");
        };

        if setting {
            let pointer = args[set_arity - 1];
            // Copy only a bounded C string through checked interpreter memory. An
            // overlong name is terminated just beyond the OS limit so the actual
            // naming API returns its own length error without an unbounded read.
            let mut name = Vec::new();

            for offset in 0..pthread::name_capacity() {
                let address = pointer
                    .checked_add(offset as u64)
                    .ok_or_else(|| Trap::new("pthread name pointer overflow").at(self.loc))?;
                let byte = self.fetch(address, 1)?[0];

                name.push(byte);

                if byte == 0 {
                    break;
                }
            }

            if name.last() != Some(&0) {
                name.push(0);
            }

            Ok(pthread::set_name(handle, &name))
        } else {
            let (status, name) = pthread::get_name(handle, args[2]);

            if status == 0 {
                self.put(args[1], &name)?;
            }

            Ok(status)
        }
    }

    /// Native callback ABI, independent of its nominal pointer types or module.
    pub(super) fn thread_entry_abi(&self, program: &Program, start: u64, result: Ty) -> bool {
        self.func_of(start)
            .and_then(|func| program.func_sig(func))
            .is_some_and(|signature| {
                signature.conv == ir::Conv::C
                    && signature.params == [Ty::Ptr]
                    && signature.returns == [result]
                    && !signature.c_varargs
                    && !signature.has_c_aggregates()
            })
    }

    /// Start a Jai thread running `start(argument)`: its id, or `None` when the OS refused.
    fn spawn_thread(&mut self, program: &Program, start: u64, argument: u64) -> Res<Option<usize>> {
        self.spawn_gated_thread(program, start, argument, false)
    }

    pub(super) fn spawn_gated_thread(
        &mut self,
        program: &Program,
        start: u64,
        argument: u64,
        suspended: bool,
    ) -> Res<Option<usize>> {
        let Some(func) = self.func_of(start) else {
            return self.trap("pthread_create needs an interpreted thread procedure");
        };

        self.require_callable(program, func)?;
        self.require_running_callables(program)?;
        // The scheduler runs this thunk, not C: it gives no thread of C's a way back in.
        self.native.unseen_thunks.retain(|&t| t != start);
        // In the program's window when it has one, so addresses of the thread's locals fit its
        // pointers.
        let stack = self.new_stack(self.stack_bytes(THREAD_STACK) / 8)?;

        self.multi = true;
        let shared = self.shared();

        // Every step from here may hand the baton on (`Interp::offer_baton`).
        self.baton_wanted
            .store(true, std::sync::atomic::Ordering::Release);
        let id = {
            let mut s = shared.lock();
            let state = ExecState {
                stack,
                ..ExecState::default()
            };
            let mut thread = GThread::new(false, Some(state));

            thread.suspend_count = u32::from(suspended);
            s.add(thread)
        };
        let program = std::ptr::from_ref::<Program>(program) as usize;
        let thread_shared = shared.clone();
        #[cfg(windows)]
        let spawned = win32::spawn_worker(thread_shared, program, id, func, argument);
        #[cfg(not(windows))]
        let spawned = std::thread::Builder::new()
            .stack_size(NATIVE_STACK.0)
            .spawn(move || run_worker(&thread_shared, program, id, func, argument));
        let worker = match spawned {
            Ok(worker) => worker,
            Err(error) => {
                let mut s = shared.lock();

                s.threads[id].start.take();
                s.finish(id);
                // Nobody was ever given a handle to it.
                s.release_handle(id);
                drop(s);
                #[cfg(windows)]
                {
                    win32::creation_error(&error);

                    if error.raw_os_error().is_none() {
                        return self.trap(error.to_string());
                    }
                }
                #[cfg(not(windows))]
                let _ = error;

                return Ok(None);
            }
        };

        #[cfg(windows)]
        {
            let public = match worker.try_clone() {
                Ok(public) => public,
                Err(error) => {
                    shared.lock().threads[id].cancelled = true;
                    shared.cv.notify_all();
                    win32::join_worker(worker);
                    win32::creation_error(&error);

                    if error.raw_os_error().is_none() {
                        return self.trap(error.to_string());
                    }

                    return Ok(None);
                }
            };

            shared.lock().threads[id].native_handle = Some(public);
        }
        shared.lock().threads[id].worker = Some(worker);
        Ok(Some(id))
    }

    fn thread_create(
        &mut self,
        program: &Program,
        out: u64,
        start: u64,
        argument: u64,
    ) -> Res<u64> {
        if !self.thread_entry_abi(program, start, Ty::Ptr) {
            return self.trap("POSIX thread entry ABI requires one pointer argument and one pointer result with C convention");
        }

        let Some(id) = self.spawn_thread(program, start, argument)? else {
            return Ok(11); // Errno::AGAIN
        };

        if out != 0 {
            let handle = self.with_sched(|s| s.handle_of(id));

            self.put_ptr(out, handle)?;
        }

        Ok(0)
    }

    /// `pthread_join`: wait for the thread, take its result and give its slot up. A handle
    /// already joined or detached is invalid, even when another thread has the slot now.
    fn thread_join(&mut self, handle: u64, result_out: u64) -> Res<u64> {
        let me = self.me();
        let id = self.with_sched(|s| s.resolve_joinable(handle));
        let Some(id) = id else {
            return Ok(Errno::INVAL.returned());
        };

        if id == me {
            return Ok(Errno::INVAL.returned());
        }

        let (result, worker) = loop {
            let step = self.with_sched(|s| {
                // Detached (or joined by another thread) while waiting: the handle is dead.
                if s.resolve(handle) != Some(id) || s.slots.is_released(id) {
                    return Err(());
                }

                if !s.threads[id].finished {
                    return Ok(None);
                }

                let result = s.threads[id].result;
                Ok(Some((result, s.release_handle(id))))
            });

            match step {
                Err(()) => return Ok(Errno::INVAL.returned()),
                Ok(Some(done)) => break done,
                Ok(None) => self.block(Block::Join(id))?,
            }
        };

        join_ended_worker(worker);

        if result_out != 0 {
            self.put_ptr(result_out, result)?;
        }

        Ok(0)
    }

    /// `pthread_tryjoin_np`: joins a thread that has finished, and says `EBUSY` of one that
    /// still runs.
    fn thread_try_join(&mut self, handle: u64, result_out: u64) -> Res<u64> {
        let finished =
            self.with_sched(|s| s.resolve_joinable(handle).map(|id| s.threads[id].finished));

        match finished {
            None => Ok(Errno::INVAL.returned()),
            Some(false) => Ok(Errno::BUSY.returned()),
            Some(true) => self.thread_join(handle, result_out),
        }
    }

    /// `pthread_detach`: nobody will join the thread, so its slot is free once it ends.
    fn thread_detach(&mut self, handle: u64) -> u64 {
        let released = self.with_sched(|s| {
            let id = s.resolve_joinable(handle)?;

            // A thread already blocked in `pthread_join` on it fails now (`EINVAL`).
            s.wake(Block::Join(id));
            Some(s.release_handle(id))
        });

        match released {
            Some(worker) => {
                join_ended_worker(worker);
                0
            }
            None => Errno::INVAL.returned(),
        }
    }

    pub(super) fn try_lock_mutex(&mut self, addr: u64) -> bool {
        self.with_sched(|s| s.mutexes.try_lock(addr, s.current().unwrap_or(0), 1))
    }

    pub(super) fn lock_mutex(&mut self, addr: u64, count: u32) -> Res<()> {
        loop {
            if self.with_sched(|s| s.mutexes.try_lock(addr, s.current().unwrap_or(0), count)) {
                return Ok(());
            }

            self.block(Block::Mutex(addr))?;
        }
    }

    /// Release one level of the mutex; `Err(EPERM)` when the caller does not hold it.
    pub(super) fn unlock_mutex(&mut self, addr: u64) -> Result<(), u64> {
        self.with_sched(|s| {
            if s.mutexes
                .unlock(addr, s.current().unwrap_or(0))
                .map_err(Errno::returned)?
            {
                s.wake(Block::Mutex(addr));
            }

            Ok(())
        })
    }

    pub(super) fn cond_wait(
        &mut self,
        cond: u64,
        mutex: u64,
        deadline: Option<Instant>,
    ) -> Res<u64> {
        // Give the mutex up completely while waiting, and take it back as it was.
        let held = self.with_sched(|s| {
            let me = s.current().unwrap_or(0);
            let held = s.mutexes.release_all(mutex, me);

            if held > 0 {
                s.wake(Block::Mutex(mutex));
            }

            held
        });
        let code = self.queue_on_cond(cond, deadline)?;

        if held > 0 {
            self.lock_mutex(mutex, held)?;
        }

        Ok(code)
    }

    /// Wait to be woken through `cond`: 0, or `ETIMEDOUT`. The caller has given its lock up; no
    /// other thread runs before this one waits.
    pub(super) fn queue_on_cond(&mut self, cond: u64, deadline: Option<Instant>) -> Res<u64> {
        let me = self.with_sched(|s| {
            let me = s.current().unwrap_or(0);

            s.cond_waiters.enqueue(cond, me);
            s.threads[me].timed_out = false;
            me
        });

        self.block(Block::Cond(cond, deadline))?;

        Ok(
            if self.with_sched(|s| std::mem::take(&mut s.threads[me].timed_out)) {
                Errno::TIMEDOUT.returned()
            } else {
                0
            },
        )
    }

    pub(super) fn wake_cond(&mut self, cond: u64, all: bool) {
        self.with_sched(|s| {
            let Sched {
                threads,
                cond_waiters,
                woke,
                ..
            } = s;

            cond_waiters.dequeue(cond, all, |id| {
                if matches!(threads[id].block, Block::Cond(c, _) if c == cond) {
                    threads[id].block = Block::None;
                    *woke = true;
                }
            });
        });
    }

    pub(super) fn sleep_for(&mut self, duration: Duration) -> Res<u64> {
        // A sleep past the end of the host's clock lasts as long as the program does.
        let longest = Duration::from_secs(u32::MAX.into());

        self.block(Block::Sleep(Instant::now() + duration.min(longest)))?;
        Ok(0)
    }

    /// Let another runnable thread go first.
    pub(in crate::interp) fn yield_now(&mut self) -> Res<()> {
        let shared = self.shared();
        let mut s = shared.lock();

        s.expire_waits();
        let Some(me) = s.current() else {
            return Ok(());
        };

        if !s.live_slots().any(|t| t != me && s.runnable(t)) {
            return Ok(());
        }

        self.debug_park_thread(me);

        let state = self.take_exec_state();

        shared
            .holder
            .set_interp(std::ptr::from_mut::<Interp>(self) as usize);
        s.set_current(None);
        s.last = me;
        s.pick();
        shared.cv.notify_all();
        drop(shared.acquire(s, me));
        self.put_exec_state(state);
        self.debug_unpark_thread(me);
        Ok(())
    }

    /// Offers the baton after every `PREEMPT_TICKS`th call.
    pub(in crate::interp) fn preempt(&mut self) -> Res<()> {
        if self.preemption_due() {
            self.yield_now()?;
        }

        Ok(())
    }

    /// Counts a step while several threads may exist: whether to offer the baton to the others.
    pub(in crate::interp) fn preemption_due(&mut self) -> bool {
        self.native.ticks += 1;
        self.native.ticks.is_multiple_of(PREEMPT_TICKS)
    }

    /// Give the baton up until `reason` no longer holds (whoever ends it wakes this thread).
    pub(super) fn block(&mut self, reason: Block) -> Res<()> {
        let shared = self.shared();
        // A debugger lists this thread's stack while it waits.
        let parked = self.debug_park_current();

        let state = self.take_exec_state();
        let deadlocked = {
            let mut s = shared.lock();
            let me = s.current().unwrap_or(0);

            s.threads[me].block = reason;
            shared
                .holder
                .set_interp(std::ptr::from_mut::<Interp>(self) as usize);
            s.release(Some(me));
            shared.cv.notify_all();
            let mut s = shared.acquire(s, me);

            s.threads[me].block = Block::None;
            std::mem::take(&mut s.threads[me].deadlocked)
        };

        self.put_exec_state(state);

        if let Some(me) = parked {
            self.debug_unpark_thread(me);
        }

        if deadlocked {
            return self.trap("deadlock: every thread is blocked");
        }

        Ok(())
    }

    /// The Jai thread `me` has ended: wake its joiners and pass the baton on for good.
    pub(super) fn finish_thread(&mut self, me: usize, result: u64) {
        drop(self.take_exec_state());
        let shared = self.shared();
        let mut s = shared.lock();

        s.threads[me].result = result;
        s.finish(me);
        s.wake(Block::Join(me));
        // Its Win32 handle is now signaled.
        s.wake_object_waiters();
        s.release(None);
        shared.cv.notify_all();
    }
}

/// `code` as the program's C library numbers it: a scheduler result of `ETIMEDOUT` (Linux's
/// number) becomes the target's own `ETIMEDOUT`, whichever OS the host is.
fn timed_out_for(program: &Program, code: u64) -> u64 {
    if code != Errno::TIMEDOUT.returned() {
        return code;
    }

    let darwin = matches!(
        program.target_os,
        Some(crate::target::TargetOs::MacOS | crate::target::TargetOs::IOS)
    );

    PosixAbi::new(darwin, program.target_cpu)
        .errno(Errno::TIMEDOUT)
        .0
        .into()
}

#[cfg(test)]
mod timeout_tests {
    use super::*;
    use crate::target::{TargetCpu, TargetOs};

    fn program(os: TargetOs) -> Program {
        Program {
            target_os: Some(os),
            target_cpu: Some(TargetCpu::X64),
            ..Program::default()
        }
    }

    #[test]
    fn a_timed_out_wait_reports_the_targets_etimedout() {
        assert_eq!(
            timed_out_for(&program(TargetOs::Linux), Errno::TIMEDOUT.returned()),
            110
        );
        assert_eq!(
            timed_out_for(&program(TargetOs::MacOS), Errno::TIMEDOUT.returned()),
            60
        );
    }

    #[test]
    fn other_wait_results_pass_through() {
        assert_eq!(timed_out_for(&program(TargetOs::MacOS), 0), 0);
        assert_eq!(
            timed_out_for(&program(TargetOs::MacOS), Errno::BUSY.returned()),
            Errno::BUSY.returned()
        );
    }
}
