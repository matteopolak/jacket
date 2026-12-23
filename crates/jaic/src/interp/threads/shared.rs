//! Taking the baton, waiting for a turn and shutting the scheduler down.
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;

use super::pthread;
use super::sched::{
    Block, DEADLOCK_GRACE, GThread, Holder, NATIVE_SLICE, Sched, Shared, WorkerCancelled,
};
#[cfg(windows)]
use super::win32;
use crate::interp::thread_sync::Slots;
use crate::interp::{Interp, Program, Trap, native};

impl Shared {
    /// A scheduler whose only thread (0, the caller) holds the baton, for a program whose
    /// thread handles are `handle_size` bytes.
    pub(super) fn new(interp: usize, handle_size: u8) -> Arc<Shared> {
        let mut main = GThread::new(false, None);

        main.native_pthread = pthread::current();
        let mut slots = Slots::new(handle_size);

        slots.acquire();
        let holder = Arc::new(Holder::default());

        holder.set_interp(interp);
        Arc::new(Shared {
            sched: Mutex::new(Sched::new(main, slots, holder.clone())),
            cv: Condvar::new(),
            holder,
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
            self.holder.callback_waits();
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
                    self.holder.callback_goes_on();
                }

                return None;
            }

            if s.current() == Some(me) {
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

            match s.current() {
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
                Some(holder) if self.holder.is_inside() => {
                    s.expire_waits();

                    if s.runnable(me) {
                        let call = self.holder.calls();
                        let now = Instant::now();
                        let long = match watched {
                            Some((c, since)) if c == call => now - since >= NATIVE_SLICE,
                            _ => {
                                watched = Some((call, now));
                                false
                            }
                        };

                        // It may have come back since: then it is not inside C any more.
                        if (urgent || long) && self.holder.take(holder) {
                            s.threads[holder].block = Block::Native;
                            s.set_current(None);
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
            self.holder.callback_goes_on();
        }

        Some(s)
    }

    /// Enter C with this caller's identity. Known blocking waits hand available work on now;
    /// short or opaque calls keep the existing timed-steal policy. Returns the caller's id.
    ///
    /// The caller holds the baton. A short call takes no lock, neither here nor on its way back
    /// (`leave_native`), unless another thread wants the baton or took it.
    pub(in crate::interp) fn enter_native(&self, interp: usize, blocking: bool) -> usize {
        let caller = self.holder.slot();

        self.holder.set_interp(interp);

        if blocking {
            let mut s = self.lock();

            s.threads[caller].block = Block::Native;
            s.release(None);
            self.cv.notify_all();
        } else if self.holder.go_inside(caller) {
            self.wake_callbacks();
        }

        caller
    }

    /// Wakes the callbacks that wait for the baton. One counts itself under the lock before it
    /// looks at the holder, so taking the lock first keeps it from falling asleep in between.
    fn wake_callbacks(&self) {
        drop(self.lock());
        self.cv.notify_all();
    }

    /// Thread `me` is back from C: take the baton back, waiting for it if it was taken.
    pub(in crate::interp) fn leave_native(&self, me: usize) {
        if self.holder.come_back(me) {
            return;
        }

        let mut s = self.lock();

        // Handed on for a blocking call, and nobody else could use it.
        if s.current() == Some(me) {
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
            // This thread is the one inside C, and came back for the callback.
            Some(me) if self.holder.come_back(me) => me,
            Some(me) if s.current() == Some(me) => me,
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
        let interp = self.holder.interp() as *mut Interp;

        drop(s);
        // SAFETY: `program` is the program the thunk was made for, alive while its interpreter is.
        let program = unsafe { &*(program as *const Program) };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // The interpreter is borrowed for each procedure the callback runs, not for all of `f`,
            // which may reach it another way between two of them.
            // SAFETY: this thread holds the baton, so no other thread touches the interpreter.
            f(&mut |func, args: &[u64]| unsafe { (*interp).run_callback(program, func, args) });
        }));
        let mut s = self.lock();
        // A cancelled thread (`WorkerCancelled`) has lost it to another one.
        let holds = s.current() == Some(me);

        if nested.is_none() {
            s.finish(me);

            if holds {
                s.release(None);
            }

            self.cv.notify_all();
        } else if holds && self.holder.go_inside(me) {
            // Back to C, using the conservative short-call policy even when the outer call
            // originally handed the baton on before entering native code.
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
        assert_eq!(sched.current(), Some(1));
        assert!(matches!(sched.threads[0].block, Block::Native));
        assert!(!shared.holder.is_inside());
    }

    #[test]
    fn a_short_native_call_retains_the_existing_fast_call_policy() {
        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        assert_eq!(shared.enter_native(17, false), 0);
        let sched = shared.lock();

        assert_eq!(sched.current(), Some(0));
        assert!(shared.holder.is_inside());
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
                assert_eq!(shared.lock().current(), Some(caller));
                let reentrant = shared.enter_native(pointer, true);

                assert_eq!(shared.lock().current(), None);
                shared.leave_native(reentrant);
            })
        })
        .unwrap();
        assert_eq!(shared.lock().current(), Some(caller));
        assert!(
            shared.holder.is_inside(),
            "returning from the callback resumes the conservative policy"
        );
        shared.leave_native(caller);
        assert!(!shared.holder.is_inside());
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

        while shared.lock().current() != Some(1) {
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

        assert_eq!(shared.lock().current(), None);
        shared.leave_native(caller);
        let sched = shared.lock();

        assert_eq!(sched.current(), Some(0));
        assert!(!shared.holder.is_inside());
        assert!(matches!(sched.threads[0].block, Block::None));
    }

    /// A scheduler with an interpreter behind it, and what C and the threads below do with both.
    /// `Interp::refused_calls` stands for all the interpreter's memory: only plain reads and writes touch
    /// it, so `ThreadSanitizer` reports a baton that two threads hold, or one handed on without
    /// what its last holder wrote.
    struct Handoff {
        interp: usize,
        shared: Arc<Shared>,
        program: Program,
        inside: std::sync::atomic::AtomicBool,
    }

    impl Handoff {
        fn new(interp: &mut Interp) -> Handoff {
            let interp = std::ptr::from_mut::<Interp>(interp) as usize;

            Handoff {
                interp,
                shared: Shared::new(interp, 8),
                program: Program::default(),
                inside: std::sync::atomic::AtomicBool::new(false),
            }
        }

        /// What the holder of the baton does: nobody else may be in here.
        fn compute(&self) {
            use std::sync::atomic::Ordering::Relaxed;

            assert!(!self.inside.swap(true, Relaxed), "two threads run Jai code");
            // SAFETY: the baton's holder alone uses the interpreter, which outlives the test's threads.
            unsafe { (*(self.interp as *mut Interp)).refused_calls += 1 };
            self.inside.store(false, Relaxed);
        }

        /// A call into C from the thread that holds the baton.
        fn call(&self, blocking: bool, c: impl FnOnce()) {
            let me = self.shared.enter_native(self.interp, blocking);

            native::calling_out((self.shared.key(), me), c);
            self.shared.leave_native(me);
        }

        /// What running code does between two of its steps: a callback that waits for the baton
        /// gets it, as `offer_baton` gives it one. A call into C alone does not promise that.
        fn offer(&self) {
            if !self.shared.holder.callback_waiting() {
                return;
            }

            let mut s = self.shared.lock();
            let me = s.current().expect("the caller holds the baton");

            s.set_current(None);
            s.last = me;
            s.pick();
            self.shared.cv.notify_all();
            drop(self.shared.acquire(s, me));
        }

        /// C calls a Jai procedure on this thread, which itself calls C.
        fn callback(&self) {
            let program = std::ptr::from_ref(&self.program) as u64;

            native::Gate::run(&*self.shared, program, &mut |_| {
                self.compute();
                self.call(false, || {});
                self.compute();
            })
            .expect("the interpreter lives");
        }

        fn count(&self) -> u64 {
            // SAFETY: as in `compute`; the other threads have ended.
            unsafe { (*(self.interp as *mut Interp)).refused_calls }
        }
    }

    /// Threads that C started, each of which calls back `CALLBACKS` times.
    const THREADS: u64 = 3;

    const CALLBACKS: u64 = if cfg!(debug_assertions) {
        300
    } else {
        3000
    };

    /// Runs `main` on the thread that holds the baton while the threads C started call back, and
    /// checks that no turn was lost. `main` returns how often it computed.
    ///
    /// The turns are bounded and the rest is waited for in C: a thread that takes the
    /// scheduler's lock over and over can keep the others from it for as long as it likes.
    fn while_c_calls_back(main: impl Fn(&Handoff) -> u64) {
        let mut interp = Box::new(Interp::native(crate::layout::DataLayout::host()));
        let handoff = Handoff::new(&mut interp);
        let mut turns = 0;

        std::thread::scope(|scope| {
            let threads: Vec<_> = (0..THREADS)
                .map(|_| scope.spawn(|| (0..CALLBACKS).for_each(|_| handoff.callback())))
                .collect();

            for _ in 0..CALLBACKS {
                turns += main(&handoff);
                handoff.offer();
            }

            handoff.call(true, || {
                for thread in threads {
                    thread.join().unwrap();
                }
            });
        });

        assert_eq!(handoff.count(), turns + THREADS * CALLBACKS * 2);
        assert_eq!(handoff.shared.lock().current(), Some(0));
        assert!(!handoff.shared.holder.is_inside());
    }

    #[test]
    fn callbacks_enter_while_the_main_thread_waits_in_c_for_their_threads() {
        let mut interp = Box::new(Interp::native(crate::layout::DataLayout::host()));
        let handoff = Handoff::new(&mut interp);

        std::thread::scope(|scope| {
            let threads: Vec<_> = (0..THREADS)
                .map(|_| scope.spawn(|| (0..CALLBACKS).for_each(|_| handoff.callback())))
                .collect();

            // One call for all of them, as a join in C is: it ends only if they get the baton.
            handoff.call(true, || {
                for thread in threads {
                    thread.join().unwrap();
                }
            });
            handoff.compute();
        });

        assert_eq!(handoff.count(), THREADS * CALLBACKS * 2 + 1);
    }

    #[test]
    fn callbacks_enter_when_the_main_thread_computes_and_then_calls_c() {
        while_c_calls_back(|handoff| {
            for _ in 0..50 {
                handoff.compute();
            }

            handoff.call(false, || {
                std::thread::sleep(std::time::Duration::from_micros(20));
            });
            50
        });
    }

    #[test]
    fn callbacks_enter_while_the_main_thread_is_just_leaving_c() {
        while_c_calls_back(|handoff| {
            // Calls that do nothing: the main thread is on its way in or out all the time.
            handoff.call(false, || {});
            handoff.compute();
            1
        });
    }

    #[test]
    fn a_callback_on_the_calling_thread_gets_the_baton_back_from_other_callbacks() {
        while_c_calls_back(|handoff| {
            handoff.call(false, || {
                handoff.callback();
                std::thread::yield_now();
                handoff.callback();
            });
            4
        });
    }

    #[test]
    fn a_thread_that_lost_the_baton_does_not_take_the_next_holders_mark() {
        let shared = Shared::new(17, 8);

        shared.lock().add(GThread::new(false, None));
        let caller = shared.enter_native(17, false);

        // The other thread takes the baton and is inside C itself when the first comes back.
        assert!(shared.holder.take(caller));
        shared.lock().set_current(Some(1));
        assert_eq!(shared.enter_native(17, false), 1);
        assert!(!shared.holder.come_back(caller));
        assert!(shared.holder.come_back(1));
    }
}
