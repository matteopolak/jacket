//! Taking the baton, waiting for a turn and shutting the scheduler down.
use std::collections::BTreeSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

use super::pthread;
use super::sched::{Block, DEADLOCK_GRACE, GThread, NATIVE_SLICE, Sched, Shared, WorkerCancelled};
#[cfg(windows)]
use super::win32;
use crate::interp::thread_sync::{CondQueues, Mutexes, Slots};
use crate::interp::{HashMap, Interp, Program, Trap, native};

impl Shared {
    /// A scheduler whose only thread (0, the caller) holds the baton, for a program whose
    /// thread handles are `handle_size` bytes.
    pub(super) fn new(interp: usize, handle_size: u8) -> Arc<Shared> {
        let mut main = GThread::new(false, None);

        main.native_pthread = pthread::current();
        let mut slots = Slots::new(handle_size);

        slots.acquire();
        Arc::new(Shared {
            sched: Mutex::new(Sched {
                threads: vec![main],
                live: BTreeSet::from([0]),
                current: Some(0),
                last: 0,
                in_native: false,
                native_calls: 0,
                urgent: 0,
                callbacks: false,
                woke: false,
                mutexes: Mutexes::default(),
                #[cfg(unix)]
                posix: super::posix_sync::PosixSync::default(),
                cond_waiters: CondQueues::default(),
                objects: HashMap::default(),
                next_object: 0,
                slots,
                ending: Vec::new(),
                interp,
                dead: false,
            }),
            cv: Condvar::new(),
            wanted: Arc::default(),
        })
    }

    /// Takes the scheduler's lock. Waiting for a held lock is a system call that can set `errno`,
    /// which belongs to the program: it is put back.
    pub(super) fn lock(&self) -> MutexGuard<'_, Sched> {
        let _error = crate::interp::last_error::keep();

        self.sched
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The identity C callbacks compare with `native::caller`.
    pub(in crate::interp) fn key(&self) -> usize {
        std::ptr::from_ref::<Shared>(self) as usize
    }

    /// Wait until `me` (runnable, or blocked waiting to be woken) holds the baton.
    pub(super) fn acquire<'a>(
        &'a self,
        s: MutexGuard<'a, Sched>,
        me: usize,
    ) -> MutexGuard<'a, Sched> {
        self.wait_turn(s, me, false).unwrap_or_else(|| {
            // Bypass the panic hook: this is cooperative cancellation, not a Rust error.
            // Unwind Rust frames without touching the interpreter after losing the baton.
            std::panic::resume_unwind(Box::new(WorkerCancelled))
        })
    }

    /// `acquire` for a callback from C, which takes the baton at once from a holder inside a
    /// native call. `None`: the interpreter is gone.
    fn acquire_callback<'a>(
        &'a self,
        s: MutexGuard<'a, Sched>,
        me: usize,
    ) -> Option<MutexGuard<'a, Sched>> {
        self.wait_turn(s, me, true)
    }

    /// Any waiter that finds the baton free hands it on. A runnable waiter takes it from a
    /// holder that has been in one native call for `NATIVE_SLICE` (`urgent`: at once).
    fn wait_turn<'a>(
        &'a self,
        mut s: MutexGuard<'a, Sched>,
        me: usize,
        urgent: bool,
    ) -> Option<MutexGuard<'a, Sched>> {
        // Waiting is timed, and a timed wait that runs out sets `errno` (ETIMEDOUT on Linux): the
        // program reads the one its last call left, so it is put back.
        let _error = crate::interp::last_error::keep();

        if urgent {
            s.urgent += 1;
            self.wanted
                .store(true, std::sync::atomic::Ordering::Release);
        }

        // The holder's native call this thread saw, and when it first saw it.
        let mut watched: Option<(u64, Instant)> = None;
        // When this thread found every thread blocked for good.
        let mut stuck_since: Option<Instant> = None;

        loop {
            if s.dead || s.threads[me].cancelled {
                if urgent {
                    s.urgent -= 1;
                }

                return None;
            }

            if s.current == Some(me) {
                break;
            }

            if s.threads[me]
                .block
                .deadline()
                .is_some_and(|d| d <= Instant::now())
            {
                // Runnable now: wait for a turn like any runnable thread.
                s.expire_waits();
            }

            let mut timeout = None;

            match s.current {
                None => {
                    if s.pick() {
                        self.cv.notify_all();
                        continue;
                    }

                    if s.stuck() {
                        let since = *stuck_since.get_or_insert_with(Instant::now);
                        let left = DEADLOCK_GRACE.saturating_sub(since.elapsed());

                        if left.is_zero() {
                            s.report_deadlock(None);
                            self.cv.notify_all();

                            continue;
                        }

                        timeout = Some(left);
                    } else {
                        stuck_since = None;
                    }
                }
                Some(holder) if s.in_native => {
                    s.expire_waits();

                    if s.runnable(me) {
                        let call = s.native_calls;
                        let now = Instant::now();
                        let long = match watched {
                            Some((c, since)) if c == call => now - since >= NATIVE_SLICE,
                            _ => {
                                watched = Some((call, now));
                                false
                            }
                        };

                        if urgent || long {
                            s.threads[holder].block = Block::Native;
                            s.current = None;
                            s.pick();
                            self.cv.notify_all();

                            continue;
                        }
                    }
                }
                Some(_) => watched = None,
            }

            let timeout = if s.runnable(me) {
                Some(NATIVE_SLICE)
            } else {
                let deadline = s.threads[me]
                    .block
                    .deadline()
                    .map(|d| d.saturating_duration_since(Instant::now()));
                deadline.into_iter().chain(timeout).min()
            };

            s = match timeout {
                Some(t) => {
                    self.cv
                        .wait_timeout(s, t)
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .0
                }
                None => self
                    .cv
                    .wait(s)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            };
        }

        if urgent {
            s.urgent -= 1;
        }

        s.in_native = false;
        Some(s)
    }

    /// Enter C with this caller's identity. Known blocking waits hand available work on now;
    /// short or opaque calls keep the existing timed-steal policy. Returns the caller's id.
    pub(in crate::interp) fn enter_native(&self, interp: usize, blocking: bool) -> usize {
        let mut s = self.lock();
        let caller = s.current.unwrap_or(0);

        s.native_calls += 1;
        s.interp = interp;

        if blocking {
            s.threads[caller].block = Block::Native;
            s.release(None);
            self.cv.notify_all();
        } else {
            s.in_native = true;

            if s.urgent > 0 {
                self.cv.notify_all();
            }
        }

        caller
    }

    /// Thread `me` is back from C: take the baton back, waiting for it if it was taken.
    pub(in crate::interp) fn leave_native(&self, me: usize) {
        let mut s = self.lock();

        if s.current == Some(me) {
            s.in_native = false;
            return;
        }

        s.threads[me].block = Block::None;
        drop(self.acquire(s, me));
    }

    /// C may have been given a thunk.
    pub(in crate::interp) fn callbacks_possible(&self) {
        self.lock().callbacks = true;
    }

    /// The process is about to exit: threads waiting for the baton stop, and the others are left
    /// to the exit, as a native program's are.
    pub(in crate::interp) fn stop(&self) {
        self.lock().dead = true;
        self.cv.notify_all();
    }

    /// The interpreter is being dropped.
    pub(in crate::interp) fn close(&self) {
        let workers = {
            let mut s = self.lock();

            s.dead = true;
            let mut workers: Vec<_> = s
                .threads
                .iter_mut()
                .filter_map(|thread| thread.worker.take())
                .collect();

            workers.append(&mut s.ending);
            self.cv.notify_all();
            workers
        };

        // The interpreter/program remain alive until every managed OS entry returns.
        // Never forcibly terminate foreign code or leave parked Rust stacks behind.
        for worker in workers {
            #[cfg(windows)]
            win32::join_worker(worker);

            #[cfg(not(windows))]
            if worker.join().is_err() {
                eprintln!("error: interpreter worker panicked during teardown");
                std::process::abort();
            }
        }

        let mut s = self.lock();

        while s.adopted_live() {
            s = self
                .cv
                .wait(s)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }

        #[cfg(windows)]
        for thread in &mut s.threads {
            if let Some(handle) = thread.native_handle.take() {
                win32::release_thread_handle(handle);
            }
        }
    }
}

impl native::Gate for Shared {
    fn run(&self, program: u64, f: &mut dyn FnMut(&mut native::Reenter<'_>)) -> Result<(), String> {
        const GONE: &str = "C called a procedure of an interpreter that has finished";
        let (gate, caller) = native::caller();
        let mut s = self.lock();

        if s.dead {
            return Err(GONE.into());
        }

        // On a thread inside a native call of this interpreter, the callback runs as the
        // thread that made the call; on any other thread C started, as an adopted thread.
        let nested = (gate == self.key()).then_some(caller);
        let me = match nested {
            Some(me) if s.current == Some(me) => {
                s.in_native = false;
                me
            }
            Some(me) => {
                s.threads[me].block = Block::None;
                s = self.acquire_callback(s, me).ok_or(GONE)?;
                me
            }
            None => {
                let me = s.adopt();
                let Some(acquired) = self.acquire_callback(s, me) else {
                    // A callback lease that never entered must also be released at shutdown.
                    let mut cancelled = self.lock();

                    cancelled.finish(me);
                    self.cv.notify_all();

                    return Err(GONE.into());
                };

                s = acquired;
                me
            }
        };
        let interp = s.interp as *mut Interp;

        drop(s);
        // SAFETY: this thread holds the baton, so nothing else touches the interpreter, and
        // `program` is the program the thunk was made for, alive while its interpreter is.
        let (interp, program) = unsafe { (&mut *interp, &*(program as *const Program)) };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            f(&mut |func, args: &[u64]| interp.run_callback(program, func, args));
        }));
        let mut s = self.lock();

        if nested.is_some() {
            // Back to C, using the conservative short-call policy even when the outer call
            // originally handed the baton on before entering native code.
            s.in_native = true;
            s.native_calls += 1;

            if s.urgent > 0 {
                self.cv.notify_all();
            }
        } else {
            s.finish(me);
            s.release(None);
            self.cv.notify_all();
        }

        drop(s);

        match result {
            Ok(()) => Ok(()),
            Err(cancelled) if cancelled.is::<WorkerCancelled>() => Err(GONE.into()),
            Err(other) => std::panic::resume_unwind(other),
        }
    }

    fn describe(&self, program: u64, trap: &Trap) -> String {
        // SAFETY: `program` is the program the thunk was made for, alive while its
        // interpreter is, and only read here.
        let program = unsafe { &*(program as *const Program) };
        trap.describe(&program.file_paths)
    }
}

#[cfg(test)]
mod native_handoff_tests {
    use super::*;

    #[test]
    fn a_thread_waiting_for_the_baton_raises_the_flag_the_running_thread_reads() {
        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        assert!(!shared.wanted.load(std::sync::atomic::Ordering::Acquire));

        let waiter = {
            let shared = shared.clone();

            std::thread::spawn(move || {
                let s = shared.lock();

                drop(shared.acquire_callback(s, 1));
            })
        };

        for _ in 0..10_000_000 {
            if shared.wanted.load(std::sync::atomic::Ordering::Acquire) {
                break;
            }

            std::thread::yield_now();
        }

        assert!(shared.wanted.load(std::sync::atomic::Ordering::Acquire));
        shared.stop();
        waiter.join().unwrap();
    }

    #[test]
    fn a_blocking_native_wait_hands_available_work_to_a_peer_before_calling_c() {
        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        let caller = shared.enter_native(17, true);
        let sched = shared.lock();

        assert_eq!(
            caller, 0,
            "the lease must retain the caller, not the selected peer"
        );
        assert_eq!(sched.current, Some(1));
        assert!(matches!(sched.threads[0].block, Block::Native));
        assert!(!sched.in_native);
    }

    #[test]
    fn a_short_native_call_retains_the_existing_fast_call_policy() {
        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        assert_eq!(shared.enter_native(17, false), 0);
        let sched = shared.lock();

        assert_eq!(sched.current, Some(0));
        assert!(sched.in_native);
        assert!(matches!(sched.threads[0].block, Block::None));
    }

    #[test]
    fn teardown_joins_a_detached_thread_that_is_still_leaving() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let shared = Shared::new(0, 8);
        let left = Arc::new(AtomicBool::new(false));
        let flag = left.clone();
        let (go, gone) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            gone.recv().expect("the teardown starts");
            // Code the OS thread still runs after its Jai thread ended.
            std::thread::sleep(std::time::Duration::from_millis(100));
            flag.store(true, Ordering::SeqCst);
            0
        });

        {
            let mut s = shared.lock();
            let mut thread = GThread::new(false, None);

            let worker = super::super::sched::Worker::from(worker);

            thread.worker = Some(worker);
            let id = s.add(thread);

            // Detached, then ended: its slot is free while its OS thread runs on.
            assert!(s.release_handle(id).is_none());
            s.finish(id);
        }

        go.send(()).expect("the worker waits");
        shared.close();
        assert!(
            left.load(Ordering::SeqCst),
            "close returned before the thread"
        );
    }

    #[test]
    fn cancellation_is_observed_when_a_blocking_native_call_returns() {
        let shared = Shared::new(17, 8);
        let caller = shared.enter_native(17, true);

        shared.stop();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            shared.leave_native(caller);
        }));

        assert!(result.unwrap_err().is::<WorkerCancelled>());
    }

    #[test]
    fn a_reentrant_blocking_callback_returns_to_the_existing_short_call_policy() {
        let mut interp = Box::new(Interp::native(crate::layout::DataLayout::host()));
        let pointer = std::ptr::from_mut::<Interp>(&mut interp) as usize;
        let shared = Shared::new(pointer, 8);
        let program = Program::default();
        let caller = shared.enter_native(pointer, true);

        native::calling_out((shared.key(), caller), || {
            native::Gate::run(&*shared, std::ptr::from_ref(&program) as u64, &mut |_| {
                assert_eq!(shared.lock().current, Some(caller));
                let reentrant = shared.enter_native(pointer, true);

                assert_eq!(shared.lock().current, None);
                shared.leave_native(reentrant);
            })
        })
        .unwrap();
        assert_eq!(shared.lock().current, Some(caller));
        assert!(
            shared.lock().in_native,
            "returning from the callback resumes the conservative policy"
        );
        shared.leave_native(caller);
        assert!(!shared.lock().in_native);
    }

    #[test]
    fn waiting_for_the_baton_after_a_native_call_keeps_the_errno_the_call_left() {
        use crate::interp::last_error::{get, set};

        const EPIPE: u32 = 32;

        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        let caller = shared.enter_native(17, false);

        // The call runs on long enough for the other thread to take the baton and keep it for
        // a while. Waiting to get it back is timed, and a timed wait that runs out sets `errno`
        // to ETIMEDOUT on Linux.
        let peer = {
            let shared = shared.clone();

            std::thread::spawn(move || {
                let s = shared.lock();

                drop(shared.acquire(s, 1));
                std::thread::sleep(std::time::Duration::from_millis(30));
                shared.lock().release(None);
                shared.cv.notify_all();
            })
        };
        let deadline = Instant::now() + std::time::Duration::from_secs(5);

        while shared.lock().current != Some(1) {
            assert!(Instant::now() < deadline, "the peer never took the baton");
            std::thread::yield_now();
        }

        set(EPIPE);
        shared.leave_native(caller);

        assert_eq!(get(), EPIPE);
        peer.join().unwrap();
    }

    #[test]
    fn a_blocking_call_with_no_peer_reacquires_after_return() {
        let shared = Shared::new(17, 8);
        let caller = shared.enter_native(17, true);

        assert_eq!(shared.lock().current, None);
        shared.leave_native(caller);
        let sched = shared.lock();

        assert_eq!(sched.current, Some(0));
        assert!(!sched.in_native);
        assert!(matches!(sched.threads[0].block, Block::None));
    }
}
