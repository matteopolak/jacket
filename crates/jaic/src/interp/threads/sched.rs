//! Scheduler state: thread slots, blocking reasons and the shared baton.
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::rwlocks::RwLocks;
use super::{pthread, win32};
use crate::interp::ExecState;
use crate::interp::thread_sync::{CondQueues, Mutexes, Slots};

/// Interpreter value stack of a thread other than the first.
pub(super) const THREAD_STACK: usize = 8 << 20;

/// Native stack reserved for each OS thread that runs interpreted code.
pub(super) const NATIVE_STACK: usize = 256 << 20;

/// Block transitions between preemption checks.
pub(super) const PREEMPT_TICKS: u64 = 20_000;

/// How long a thread may stay in one native call before a runnable thread takes the baton.
/// Runnable threads also check this often whether the holder has entered such a call.
pub(super) const NATIVE_SLICE: Duration = Duration::from_millis(1);

/// Once C may hold thunks (`Sched::callbacks`), a thread C started may call one and wake the
/// blocked threads: every thread must stay blocked this long before that counts as a deadlock.
pub const DEADLOCK_GRACE: Duration = Duration::from_secs(1);

pub(super) use crate::interp::errno::{EBUSY, EINVAL, ETIMEDOUT_LINUX as ETIMEDOUT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Block {
    /// Runnable (or running).
    None,
    Join(usize),
    Mutex(u64),
    Cond(u64, Option<Instant>),
    Sleep(Instant),
    /// A Win32 wait on handles, rechecked whenever one of them may have become signaled.
    Object(Option<Instant>),
    /// Inside a native call, without the baton: not runnable, but it will come back.
    Native,
}

impl Block {
    pub(super) fn deadline(self) -> Option<Instant> {
        match self {
            Block::Sleep(d) | Block::Cond(_, Some(d)) | Block::Object(Some(d)) => Some(d),
            _ => None,
        }
    }
}

#[cfg(windows)]
pub(super) type Worker = std::os::windows::io::OwnedHandle;

#[cfg(not(windows))]
pub(super) type Worker = std::thread::JoinHandle<u64>;

#[cfg(windows)]
use super::win32::worker_ended;

/// Whether the OS thread has ended, without waiting for it.
#[cfg(not(windows))]
fn worker_ended(worker: &Worker) -> bool {
    worker.is_finished()
}

/// Private unwind signal: never escapes a native callback or OS thread entry.
pub(super) struct WorkerCancelled;

pub(super) const CANCELLED_EXIT_CODE: u32 = 1223; // ERROR_CANCELLED; interpreter teardown, not Jai success.

pub(super) struct GThread {
    pub(super) finished: bool,
    pub(super) cancelled: bool,
    /// Private join ownership survives closing every public thread handle.
    pub(super) worker: Option<Worker>,
    /// Win32 suspension gates scheduling independently of waits/deadlines.
    pub(super) suspend_count: u32,
    /// Actual Windows OS id, recorded before the thread waits for its baton.
    pub(super) native_id: u32,
    /// Main/adopted OS pthread identity. Managed workers retain theirs in `worker`.
    pub(super) native_pthread: Option<u64>,
    /// Own the actual kernel thread handle until `CloseHandle` or interpreter teardown.
    /// Scheduler state remains alive independently when the user closes a running thread.
    #[cfg(windows)]
    pub(super) native_handle: Option<std::os::windows::io::OwnedHandle>,
    pub(super) block: Block,
    /// A timed condition wait ended because its deadline passed.
    pub(super) timed_out: bool,
    /// The scheduler found every thread blocked and woke this one to report it.
    pub(super) deadlocked: bool,
    pub(super) result: u64,
    /// A thread C started, running one callback; its slot is reused once that returns.
    pub(super) adopted: bool,
    /// The interpreter state a new Jai thread starts with.
    pub(super) start: Option<ExecState>,
}

impl GThread {
    pub(super) fn new(adopted: bool, start: Option<ExecState>) -> Self {
        GThread {
            finished: false,
            cancelled: false,
            worker: None,
            suspend_count: 0,
            native_id: 0,
            native_pthread: adopted.then(pthread::current).flatten(),
            #[cfg(windows)]
            native_handle: None,
            block: Block::None,
            timed_out: false,
            deadlocked: false,
            result: 0,
            adopted,
            start,
        }
    }
}

/// What the holder of the baton says about itself without the scheduler's lock: it calls C more
/// often than anything else here happens.
#[derive(Default)]
pub(super) struct Holder {
    /// The holder's slot (0 while there is none), which only the holder reads.
    slot: AtomicUsize,
    /// One more than the holder's slot while it is inside a native call that others may take the
    /// baton from; 0 otherwise. Whoever changes it from a slot's value to 0 has the baton: the
    /// holder on its way back (`come_back`), or another thread (`take`).
    inside: AtomicUsize,
    /// Native calls entered by holders so far: tells a waiter whether the holder is still in
    /// the call it saw last time.
    calls: AtomicU64,
    /// The interpreter (`*mut Interp`), for threads that start running it.
    interp: AtomicUsize,
    /// Callbacks waiting for the baton: a holder entering C wakes them at once.
    urgent: AtomicUsize,
}

impl Holder {
    pub(super) fn slot(&self) -> usize {
        self.slot.load(Ordering::Relaxed)
    }

    /// The interpreter: read with the baton or the lock, after the thread that set it gave one up.
    pub(super) fn interp(&self) -> usize {
        self.interp.load(Ordering::Relaxed)
    }

    /// Called by the holder.
    pub(super) fn set_interp(&self, interp: usize) {
        self.interp.store(interp, Ordering::Relaxed);
    }

    pub(super) fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    /// Whether the holder is inside a native call, for a thread that decides nothing by it alone:
    /// the holder may come back at any moment, lock or no lock.
    pub(super) fn is_inside(&self) -> bool {
        self.inside.load(Ordering::Relaxed) != 0
    }

    /// The holder `slot` enters C. Returns whether a callback waits for the baton.
    ///
    /// Release: whoever takes the baton (`take`, Acquire) sees everything the holder wrote to the
    /// interpreter before this, also on a processor that reorders stores, such as ARM.
    ///
    /// Nothing orders this store before the load of `urgent`, nor a waiter's `urgent` before its
    /// look at `inside`: each may miss the other. The waiter is runnable then, so it waits at
    /// most `NATIVE_SLICE` before it looks again. A stronger order would cost every call into C
    /// to spare a rare callback that time.
    pub(super) fn go_inside(&self, slot: usize) -> bool {
        // Only the holder writes it.
        self.calls.store(self.calls() + 1, Ordering::Relaxed);
        self.inside.store(slot + 1, Ordering::Release);
        self.urgent.load(Ordering::Relaxed) > 0
    }

    /// Thread `slot` is back from C. True: nobody took the baton, and it goes on as if it had never
    /// left. The value names the thread, so one that lost the baton does not take the mark of the
    /// next holder, which may be inside C by now, for its own.
    ///
    /// Acquire: what follows in the interpreter happens after this, and so after any `take` that
    /// failed because of it.
    pub(super) fn come_back(&self, slot: usize) -> bool {
        self.inside
            .compare_exchange(slot + 1, 0, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
    }

    /// Takes the baton from the holder `slot` for the thread that has the lock. False: it is not
    /// inside C any more. See `go_inside` for the order.
    pub(super) fn take(&self, slot: usize) -> bool {
        self.come_back(slot)
    }

    pub(super) fn callback_waits(&self) {
        self.urgent.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn callback_goes_on(&self) {
        self.urgent.fetch_sub(1, Ordering::Relaxed);
    }

    pub(super) fn callback_waiting(&self) -> bool {
        self.urgent.load(Ordering::Relaxed) > 0
    }
}

pub(in crate::interp) struct Sched {
    /// Every slot in use or free; a slot number is the thread id, so slots never move. Add
    /// through `add` and end through `finish`, which keep `live` in step.
    pub(super) threads: Vec<GThread>,
    /// The slots of threads that have not finished: the only ones a scan visits.
    pub(super) live: BTreeSet<usize>,
    /// The thread holding the baton (`None`: free, nothing runnable yet).
    current: Option<usize>,
    pub(super) holder: Arc<Holder>,
    /// The last thread given the baton: the round robin starts after it.
    pub(super) last: usize,
    /// A foreign call ran after a thunk was made that does not start a Jai thread, so C may
    /// hold it and threads the scheduler does not know yet may call back
    /// (`Interp::hand_thunks_to_c`).
    pub(super) callbacks: bool,
    /// A blocked thread became runnable: its OS thread must be woken to wait for its turn
    /// (`with_sched`).
    pub(super) woke: bool,
    pub(super) mutexes: Mutexes,
    /// The read-write locks of a foreign POSIX program, and Win32 SRW locks.
    pub(super) rwlocks: RwLocks,
    /// Thread-specific values of a foreign POSIX program.
    pub(super) posix: super::posix_sync::PosixSync,
    pub(super) cond_waiters: CondQueues<usize>,
    /// Win32 handles the scheduler made (threads, semaphores, events).
    pub(super) objects: win32::Objects,
    pub(super) next_object: u64,
    /// Which slots are free and what handles name: nothing can refer to a free slot any
    /// more, and `add` fills those first.
    pub(super) slots: Slots,
    /// OS threads of detached Jai threads that have ended but may not have returned yet:
    /// no handle names them, and teardown joins them.
    pub(super) ending: Vec<Worker>,
    /// The interpreter is gone; callbacks into it fail.
    pub(super) dead: bool,
}

impl Sched {
    /// A scheduler whose only thread, `main` in slot 0, holds the baton.
    pub(super) fn new(main: GThread, slots: Slots, holder: Arc<Holder>) -> Sched {
        Sched {
            threads: vec![main],
            live: BTreeSet::from([0]),
            current: Some(0),
            holder,
            last: 0,
            callbacks: false,
            woke: false,
            mutexes: Mutexes::default(),
            rwlocks: RwLocks::default(),
            posix: super::posix_sync::PosixSync::default(),
            cond_waiters: CondQueues::default(),
            objects: win32::Objects::default(),
            next_object: 0,
            slots,
            ending: Vec::new(),
            dead: false,
        }
    }

    pub(super) fn current(&self) -> Option<usize> {
        self.current
    }

    /// Gives the baton to `thread`. Whoever held it is not inside C, or lost it (`Holder::take`).
    pub(super) fn set_current(&mut self, thread: Option<usize>) {
        debug_assert!(!self.holder.is_inside());
        self.current = thread;
        self.holder
            .slot
            .store(thread.unwrap_or(0), Ordering::Relaxed);
    }

    /// Put a thread in a free slot, or in a new one, and return its number.
    pub(super) fn add(&mut self, thread: GThread) -> usize {
        let id = self.slots.acquire();

        if id == self.threads.len() {
            self.threads.push(thread);
        } else {
            self.threads[id] = thread;
        }

        if !self.threads[id].finished {
            self.live.insert(id);
        }

        id
    }

    /// Mark thread `t` finished and stop scanning its slot. The slot is free at once when
    /// nothing can ask for its result: an adopted thread's (nobody joins one), or one whose
    /// handle is already gone.
    pub(super) fn finish(&mut self, t: usize) {
        self.threads[t].finished = true;
        self.live.remove(&t);

        if self.threads[t].adopted || self.slots.is_released(t) {
            // Nothing will join this worker through a handle, and it may be the caller, so it
            // waits for teardown.
            if let Some(worker) = self.recycle(t) {
                self.ending.retain(|earlier| !worker_ended(earlier));
                self.ending.push(worker);
            }
        }
    }

    /// The handle of thread `t` is gone (joined, detached or closed). Frees the slot when
    /// the thread has finished, and returns its OS worker to join; otherwise the slot is
    /// freed by `finish`.
    pub(super) fn release_handle(&mut self, t: usize) -> Option<Worker> {
        if !self.slots.release(t, self.threads[t].finished) {
            return None;
        }

        self.recycle(t)
    }

    /// Free the finished slot `t` for `add`, and end every handle to it.
    fn recycle(&mut self, t: usize) -> Option<Worker> {
        let thread = &mut self.threads[t];

        debug_assert!(thread.finished);
        thread.start = None;
        let worker = thread.worker.take();

        // The thread's locks stay held, as they would for a thread that exited holding them,
        // but no thread that takes the slot can own them.
        self.mutexes.orphan(t);
        self.slots.free(t);
        worker
    }

    /// The number Jai code sees for thread `t` (`pthread_t`).
    pub(super) fn handle_of(&self, t: usize) -> u64 {
        self.slots.handle_of(t)
    }

    /// The slot a handle names, if its thread (or its result) is still there.
    pub(super) fn resolve(&self, handle: u64) -> Option<usize> {
        self.slots.resolve(handle)
    }

    /// The slot a `pthread_join` or `pthread_detach` handle names: a thread Jai code started
    /// whose handle has not been joined or detached yet.
    pub(super) fn resolve_joinable(&self, handle: u64) -> Option<usize> {
        self.resolve(handle)
            .filter(|&id| !self.threads[id].adopted && !self.slots.is_released(id))
    }

    /// The slots of unfinished threads, in order.
    pub(super) fn live_slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.live.iter().copied()
    }

    /// No thread but the first is still running.
    pub(super) fn only_first_live(&self) -> bool {
        self.live.iter().all(|&t| t == 0)
    }

    /// An adopted thread is still inside its callback.
    pub(super) fn adopted_live(&self) -> bool {
        self.live_slots().any(|t| self.threads[t].adopted)
    }

    pub(super) fn runnable(&self, t: usize) -> bool {
        !self.threads[t].finished
            && self.threads[t].suspend_count == 0
            && self.threads[t].block == Block::None
    }

    /// Make runnable every thread whose sleep or timed wait is over.
    pub(super) fn expire_waits(&mut self) {
        let now = Instant::now();

        for &t in &self.live {
            match self.threads[t].block {
                Block::Sleep(d) | Block::Object(Some(d)) if d <= now => {
                    self.threads[t].block = Block::None;
                }
                Block::Cond(c, Some(d)) if d <= now => {
                    self.threads[t].block = Block::None;
                    self.threads[t].timed_out = true;
                    self.cond_waiters.remove(c, t);
                }
                _ => {}
            }
        }
    }

    /// Make runnable every thread blocked for `reason`.
    pub(super) fn wake(&mut self, reason: Block) {
        for &t in &self.live {
            let thread = &mut self.threads[t];

            if thread.block == reason {
                thread.block = Block::None;
                self.woke = true;
            }
        }
    }

    /// Let every thread waiting on Win32 handles check them again.
    pub(super) fn wake_object_waiters(&mut self) {
        for &t in &self.live {
            let thread = &mut self.threads[t];

            if matches!(thread.block, Block::Object(_)) {
                thread.block = Block::None;
                self.woke = true;
            }
        }
    }

    /// Give the free baton to the next runnable thread after the last holder.
    pub(super) fn pick(&mut self) -> bool {
        self.expire_waits();
        let next = self
            .live
            .range(self.last + 1..)
            .chain(self.live.range(..=self.last))
            .copied()
            .find(|&t| self.runnable(t));

        if let Some(t) = next {
            self.set_current(Some(t));
            self.last = t;
        }

        next.is_some()
    }

    /// No thread can ever run again: none is runnable, waiting for a deadline or in native code
    /// (which may come back and wake the others).
    pub(super) fn stuck(&self) -> bool {
        self.live_slots().map(|t| &self.threads[t]).all(|t| {
            t.suspend_count != 0
                || (t.block != Block::None
                    && t.block != Block::Native
                    && t.block.deadline().is_none())
        })
    }

    /// The holder gives the baton up: hand it to the next runnable thread. When nothing can
    /// run again, wake `report` (or the first unfinished thread) to report a deadlock; with
    /// thunks in C's hands, the blocked threads do that after `DEADLOCK_GRACE` (`acquire`).
    pub(super) fn release(&mut self, report: Option<usize>) {
        self.set_current(None);

        if self.pick() || !self.stuck() || self.callbacks {
            return;
        }

        self.report_deadlock(report);
    }

    pub(super) fn report_deadlock(&mut self, report: Option<usize>) {
        let first = self
            .live_slots()
            .find(|&t| self.threads[t].suspend_count == 0);

        if let Some(t) = report.or(first) {
            self.threads[t].block = Block::None;
            self.threads[t].deadlocked = true;
            self.set_current(Some(t));
            self.last = t;
        }
    }

    /// The process is a copy a `fork` made, where only the calling thread, which has the baton,
    /// exists. What the others hold stays held, as it does in a native program.
    pub(super) fn keep_only_current(&mut self) {
        for t in std::mem::take(&mut self.live) {
            if Some(t) == self.current {
                self.live.insert(t);
                continue;
            }

            if let Block::Cond(condition, _) = self.threads[t].block {
                self.cond_waiters.remove(condition, t);
            }

            self.threads[t].finished = true;
            // There is no thread to join or detach.
            std::mem::forget(self.threads[t].worker.take());
        }

        std::mem::forget(std::mem::take(&mut self.ending));
        self.holder.urgent.store(0, Ordering::Relaxed);
    }

    /// A slot for a thread C started that is calling back.
    pub(super) fn adopt(&mut self) -> usize {
        self.add(GThread::new(true, None))
    }
}

/// The scheduler shared by every thread running the interpreter, and the gate thunks enter
/// it through.
pub(in crate::interp) struct Shared {
    pub(super) sched: Mutex<Sched>,
    pub(super) cv: Condvar,
    pub(super) holder: Arc<Holder>,
    /// Raised while a thread waits for the baton (`Interp::baton_wanted`).
    pub(super) wanted: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn sched_with(count: usize) -> Arc<Shared> {
        let shared = Shared::new(0, 8);

        for _ in 1..count {
            shared.lock().add(GThread::new(false, None));
        }

        shared
    }

    #[test]
    fn finished_slots_leave_the_scan_and_the_round_robin_skips_them() {
        let shared = sched_with(4);
        let mut s = shared.lock();

        s.finish(2);
        assert_eq!(s.live_slots().collect::<Vec<_>>(), [0, 1, 3]);
        s.last = 1;
        assert!(s.pick());
        assert_eq!(s.current, Some(3));
        assert!(s.pick());
        assert_eq!(s.current, Some(0), "the scan wraps past the finished slot");
        assert_eq!(
            s.threads.len(),
            4,
            "slot numbers are thread ids and stay put"
        );
    }

    #[test]
    fn idle_and_adopted_queries_look_only_at_unfinished_slots() {
        let shared = sched_with(3);
        let mut s = shared.lock();

        assert!(!s.only_first_live());
        s.finish(1);
        s.finish(2);
        assert!(s.only_first_live());
        assert!(!s.adopted_live());
        let slot = s.adopt();

        assert!(!s.only_first_live());
        assert!(s.adopted_live());
        s.finish(slot);
        assert!(s.only_first_live());
        assert!(!s.adopted_live());
    }

    #[test]
    fn a_reused_adopted_slot_is_scanned_again() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let slot = s.adopt();

        s.finish(slot);
        assert_eq!(s.live_slots().collect::<Vec<_>>(), [0]);
        assert_eq!(s.adopt(), slot);
        assert_eq!(s.live_slots().collect::<Vec<_>>(), [0, slot]);
    }

    #[test]
    fn a_thread_added_already_finished_is_not_scanned() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let mut done = GThread::new(false, None);

        done.finished = true;
        assert_eq!(s.add(done), 1);
        assert_eq!(s.live_slots().collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn a_finished_thread_keeps_its_slot_until_its_handle_is_released() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let slot = s.add(GThread::new(false, None));
        let handle = s.handle_of(slot);

        s.finish(slot);
        assert_eq!(s.resolve(handle), Some(slot), "a joiner can still read it");
        assert!(s.slots.spare().is_empty());
        s.release_handle(slot);
        assert_eq!(s.resolve(handle), None, "the old handle is dead");
        assert_eq!(s.slots.spare(), [slot]);
    }

    #[test]
    fn releasing_a_handle_before_the_thread_ends_frees_the_slot_at_the_end() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let slot = s.add(GThread::new(false, None));
        let handle = s.handle_of(slot);

        s.release_handle(slot);
        assert!(s.slots.spare().is_empty(), "still running");
        assert_eq!(s.resolve(handle), Some(slot));
        s.finish(slot);
        assert_eq!(s.slots.spare(), [slot]);
        assert_eq!(s.resolve(handle), None);
    }

    #[test]
    fn releasing_twice_frees_the_slot_once() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let slot = s.add(GThread::new(false, None));

        s.finish(slot);
        s.release_handle(slot);
        s.release_handle(slot);
        assert_eq!(s.slots.spare(), [slot]);
    }

    #[test]
    fn a_reused_slot_gets_a_new_handle_and_the_old_one_never_aliases_it() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let first = s.add(GThread::new(false, None));
        let old = s.handle_of(first);

        s.finish(first);
        s.release_handle(first);
        let second = s.add(GThread::new(false, None));

        assert_eq!(second, first, "the slot is reused");
        let new = s.handle_of(second);

        assert_ne!(old, new);
        assert_eq!(s.resolve(old), None);
        assert_eq!(s.resolve(new), Some(second));
        assert_eq!(s.threads.len(), 2);
        assert_eq!(s.live_slots().collect::<Vec<_>>(), [0, second]);
    }

    #[test]
    fn the_first_generation_keeps_the_plain_slot_plus_one_handle() {
        let shared = sched_with(3);
        let s = shared.lock();

        assert_eq!(s.handle_of(2), 3);
        assert_eq!(s.resolve(3), Some(2));
        assert_eq!(s.resolve(0), None);
        assert_eq!(s.resolve(4), None, "no such slot");
    }

    #[test]
    fn adopted_and_started_threads_share_the_free_slots() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let started = s.add(GThread::new(false, None));

        s.finish(started);
        s.release_handle(started);
        let adopted = s.adopt();

        assert_eq!(adopted, started);
        let handle = s.handle_of(adopted);

        s.finish(adopted);
        assert_eq!(
            s.resolve(handle),
            None,
            "an adopted thread's id dies with its call"
        );
        let again = s.add(GThread::new(false, None));

        assert_eq!(again, started);
        assert!(!s.threads[again].adopted);
        assert_eq!(s.threads.len(), 2);
    }

    #[test]
    fn a_mutex_held_by_a_finished_thread_stays_locked_for_a_thread_in_its_slot() {
        let shared = sched_with(1);
        let mut s = shared.lock();
        let first = s.add(GThread::new(false, None));

        assert!(s.mutexes.try_lock(0x10, first, 1));
        s.finish(first);
        s.release_handle(first);
        let second = s.add(GThread::new(false, None));

        assert_eq!(second, first);
        assert!(!s.mutexes.try_lock(0x10, second, 1));
        assert!(s.mutexes.unlock(0x10, second).is_err());
    }
}
