//! The Win32 threading API on the baton scheduler: what `Thread` (and `Basic`'s sleep) call when
//! `OS == .WINDOWS`, plus the close relatives a program is likely to use directly.
//!
//! - `CreateThread` starts a scheduler thread, like `pthread_create`; on Windows its real kernel
//!   handle identifies the scheduler object, so native naming/query APIs work unchanged.
//!   Waiting on such a handle blocks in the
//!   scheduler (`Block::Object`); a handle the scheduler did not make (a process, a file) goes to
//!   the real call.
//! - Critical sections share the POSIX mutex emulation (recursive, keyed by address), and SRW
//!   locks the read-write locks (`RwLocks`): not recursive, so a thread that takes one it holds
//!   waits for itself.
//! - Events and semaphores made under one name are one object, within the program (`Objects`).
//! - Condition variables share the POSIX ones; a timed-out `SleepConditionVariable*` returns 0 and
//!   sets the thread's last error to `WinError::TIMEOUT`, as Windows does.
//! - Thread ids and TLS need nothing: each scheduler thread is a real OS thread, so
//!   `GetCurrentThreadId` and `TlsGetValue` already answer per thread.
#![allow(
    clippy::disallowed_methods,
    reason = "Win32 records and wide strings are little-endian on every Windows target"
)]
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::worker::join_ended_worker;
use super::{Block, GThread, Interp, Program, Res, Trap, TrapKind, Ty};
use crate::interp::errno::Errno;
use crate::interp::thread_calls::{Win32Call, Win32Request};
use crate::interp::windows_types::{Handle, WinError};

const INFINITE: u32 = u32::MAX;
const WAIT_OBJECT_0: u64 = 0;
const WAIT_TIMEOUT: u64 = 258;
const WAIT_FAILED: u64 = u32::MAX as u64;


/// `SleepConditionVariableSRW`: the caller holds the lock shared.
const CONDITION_VARIABLE_LOCKMODE_SHARED: u32 = 1;

/// `WaitForMultipleObjects` takes at most this many handles.
const MAXIMUM_WAIT_OBJECTS: u64 = 64;

/// Handles the scheduler hands out start here (4-aligned like real handles, but far from the
/// small values Windows uses), so a handle is recognized by lookup alone.
const HANDLE_BASE: u64 = 0x7a1c_0000_0000;

pub(super) enum Object {
    Thread(usize),
    Semaphore {
        count: u32,
        max: u32,
    },
    /// `real`: the kernel event behind it (0: none). A program may hand its event to a real call
    /// as an `OVERLAPPED`'s `hEvent`, which only a kernel handle satisfies, and the kernel signals
    /// it behind the scheduler's back, so the flag below is refreshed from it when waiting.
    Event {
        manual: bool,
        set: bool,
        real: u64,
    },
}

impl Object {
    /// The kernel event behind it, or 0.
    fn real(&self) -> u64 {
        match *self {
            Object::Event {
                real, ..
            } => real,
            _ => 0,
        }
    }

    /// Makes the kernel event behind a new event, where the host has them.
    fn make_real(&mut self) -> u64 {
        if let Object::Event {
            manual,
            set,
            real,
        } = self
        {
            *real = real_event_new(*manual, *set);
        }

        self.real()
    }

    fn signaled(&mut self, threads: &[GThread]) -> bool {
        match *self {
            Object::Thread(id) => thread_signaled(&threads[id]),
            Object::Semaphore {
                count, ..
            } => count > 0,
            Object::Event {
                manual,
                ref mut set,
                real,
            } => {
                if *set || real == 0 || !real_event_signaled(real) {
                    return *set;
                }

                // An auto-reset kernel event is consumed by this poll, so the flag keeps it. A
                // manual-reset one stays signaled in the kernel, which clears it itself when the
                // next overlapped operation starts, so no flag is kept.
                *set = !manual;
                true
            }
        }
    }

    /// The side effect of a successful wait.
    fn consume(&mut self) {
        match self {
            Object::Thread(_) => {}
            Object::Semaphore {
                count, ..
                // Nothing is left when one wait names the same semaphore twice.
            } => *count = count.saturating_sub(1),
            Object::Event {
                manual,
                set,
                real,
            } => {
                *set &= *manual;

                if *real != 0 && !*set {
                    real_event_call(*real, false);
                }
            }
        }
    }
}

#[path = "win32/objects.rs"]
mod objects;
// The calls that reach the host, one module per kind of host.
#[cfg(not(windows))]
#[path = "win32/other.rs"]
mod sys;
#[cfg(windows)]
#[path = "win32/windows.rs"]
mod sys;

// The scheduler's teardown test reads a cancelled thread's exit code from the kernel.
pub(super) use self::objects::Objects;
#[cfg(all(windows, test))]
pub(super) use self::sys::native_exit_code;
pub(super) use self::sys::native_thread_id;
#[cfg(windows)]
pub(in crate::interp) use self::sys::release_own_windows;
use self::sys::{
    POLLS_THREAD_EXIT, real_event_call, real_event_close, real_event_duplicate, real_event_new,
    real_event_signaled, thread_signaled,
};
#[cfg(windows)]
pub(super) use self::sys::{
    creation_error, join_worker, release_thread_handle, spawn_worker, worker_ended,
};

impl Interp {
    /// The Win32 counterpart of the `pthread` calls. `None`: a handle the scheduler does not
    /// own, or nothing to emulate, so the real procedure runs.
    pub(super) fn win32_foreign(
        &mut self,
        program: &Program,
        call: Win32Call,
        args: &[u64],
    ) -> Option<Res<Vec<u64>>> {
        let request = call.read(args);

        self.win32_thread_foreign(program, request)
            .or_else(|| self.win32_sync_foreign(request))
    }

    /// Thread creation, suspension, waiting and handles.
    fn win32_thread_foreign(
        &mut self,
        program: &Program,
        request: Win32Request,
    ) -> Option<Res<Vec<u64>>> {
        use Win32Request as R;

        let started = self.multi;
        let result: Res<u64> = match request {
            R::CreateThread {
                attributes,
                stack: _,
                start,
                parameter,
                flags,
                id,
            } => {
                if attributes.0 != 0 {
                    return Some(self.trap("custom thread security attributes are unsupported by the managed interpreter"));
                }

                // The stack size is a request for the native stack; the interpreter gives a managed
                // thread its own stack, as it does for `pthread_attr_setstacksize`.
                if flags & !(4 | 0x10000) != 0 {
                    return Some(self.trap("unsupported managed thread creation flags"));
                }

                self.create_thread(program, start.0, parameter, flags, id.0)
            }
            R::ExitThread {
                code,
            } => {
                let me = self.me();

                if !started || me == 0 || self.with_sched(|s| s.threads[me].adopted) {
                    return Some(self.trap(
                        "terminating the interpreter's entry thread through a native thread API is unsupported",
                    ));
                }

                return Some(Err(
                    Trap::new("managed thread exited").of_kind(Some(TrapKind::ThreadExit(code)))
                ));
            }
            R::GetThreadId {
                thread,
            } if self.owns(thread) => {
                let id = self.with_sched(|s| match s.objects.get(thread) {
                    Some(&Object::Thread(id)) => Some(s.threads[id].native_id),
                    _ => None,
                });

                if let Some(id) = id {
                    Ok(id as u64)
                } else {
                    self.set_last_error(WinError::INVALID_PARAMETER);
                    Ok(0)
                }
            }
            R::ResumeThread {
                thread,
            } if self.owns(thread) => {
                let previous = self.with_sched(|s| {
                    let &Object::Thread(id) = s.objects.get(thread)? else {
                        return None;
                    };
                    let thread = &mut s.threads[id];
                    let previous = thread.suspend_count;

                    thread.suspend_count = previous.saturating_sub(1);

                    if previous == 1 {
                        s.woke = true;
                    }

                    Some(previous)
                });

                if let Some(count) = previous {
                    Ok(count as u64)
                } else {
                    self.set_last_error(WinError::INVALID_PARAMETER);
                    Ok(u32::MAX as u64)
                }
            }
            R::SuspendThread {
                thread,
            } if self.owns(thread) => {
                let previous = self.with_sched(|s| {
                    let Some(&Object::Thread(id)) = s.objects.get(thread) else {
                        return Ok(None);
                    };

                    if s.threads[id].block == Block::Native {
                        return Err(());
                    }

                    let thread = &mut s.threads[id];

                    if thread.finished || thread.suspend_count == 127 {
                        return Ok(None);
                    }

                    let previous = thread.suspend_count;

                    thread.suspend_count += 1;
                    Ok(Some((previous, s.current() == Some(id))))
                });

                match previous {
                    Ok(Some((count, current))) => {
                        if current {
                            // The call returns only after another thread resumes it.
                            if let Err(trap) = self.block(Block::None) {
                                return Some(Err(trap));
                            }
                        }

                        Ok(count as u64)
                    }
                    Ok(None) => {
                        self.set_last_error(WinError::INVALID_PARAMETER);
                        Ok(u32::MAX as u64)
                    }
                    Err(()) => {
                        return Some(self.trap(
                            "SuspendThread cannot suspend an interpreted thread inside native code",
                        ));
                    }
                }
            }
            R::SuspendThread {
                thread,
            }
            | R::ResumeThread {
                thread,
            } => {
                return self.suspend_unowned(thread.0);
            }
            R::Wait {
                handle,
                milliseconds,
            } if self.owns(handle) || self.was_closed(handle) => {
                self.wait_objects(&[handle], false, milliseconds)
            }
            R::WaitMany {
                count,
                handles: list,
                all,
                milliseconds,
            } => {
                let count = u64::from(count);

                if count == 0 || count > MAXIMUM_WAIT_OBJECTS {
                    return None;
                }

                let handles: Res<Vec<Handle>> = (0..count)
                    .map(|i| self.fetch_u64(list.0 + i * 8).map(Handle))
                    .collect();
                let handles = match handles {
                    Ok(handles) => handles,
                    Err(trap) => return Some(Err(trap)),
                };

                if !handles.iter().all(|&h| self.owns(h) || self.was_closed(h)) {
                    return None;
                }

                self.wait_objects(&handles, all != 0, milliseconds)
            }
            R::GetExitCodeThread {
                thread,
                code,
            } if self.owns(thread) => {
                return self.thread_exit_code(thread.0, code.0);
            }
            // Closed already: fail as Windows does for an invalid handle, instead of asking the
            // host about a number it never issued.
            R::CloseHandle {
                handle,
            } if self.was_closed(handle) => {
                self.set_last_error(WinError::INVALID_HANDLE);
                Ok(0)
            }
            R::CloseHandle {
                handle,
            } if self.owns(handle) => {
                if let Some(result) = self.close_thread_handle(handle.0) {
                    return Some(result);
                }

                let (removed, worker) = self.with_sched(|s| {
                    let removed = s.objects.remove(handle);
                    // The last handle to a thread frees its slot once the thread has ended.
                    let worker = match removed {
                        Some(Object::Thread(id)) => s.release_handle(id),
                        _ => None,
                    };

                    (removed, worker)
                });

                join_ended_worker(worker);

                // A handle the scheduler did not number is a kernel event's. A named event also
                // has one no handle of the program is, closed with the last of them.
                if !self.numbered(handle) {
                    real_event_close(handle.0);
                }

                if let Some(Object::Event {
                    real, ..
                }) = removed
                    && real != 0
                    && real != handle.0
                {
                    real_event_close(real);
                }

                Ok(1)
            }

            _ => return None,
        };

        Some(result.map(|v| vec![v]))
    }

    /// Locks, condition variables, semaphores, events and sleeping.
    fn win32_sync_foreign(&mut self, request: Win32Request) -> Option<Res<Vec<u64>>> {
        use Win32Request as R;

        let started = self.multi;
        let result: Res<u64> = match request {
            // Critical sections and SRW locks. Initialization also runs the real procedure, so
            // the memory holds a valid lock should C code ever take it directly.
            R::ResetCriticalSection {
                section,
            } => {
                self.with_sched(|s| s.mutexes.destroy(section));
                return None;
            }
            R::InitializeSrw {
                lock,
            } => {
                self.with_sched(|s| s.rwlocks.init(lock));
                return None;
            }
            R::EnterCriticalSection {
                section,
            } => self.lock_mutex(section, 1).map(|()| 0),
            R::TryEnterCriticalSection {
                section,
            } => Ok(u64::from(self.try_lock_mutex(section))),
            R::LeaveCriticalSection {
                section,
            } => {
                let _ = self.unlock_mutex(section);
                Ok(0)
            }
            R::AcquireExclusive {
                lock,
            } => self.lock_srw(lock, true).map(|()| 0),
            R::AcquireShared {
                lock,
            } => self.lock_srw(lock, false).map(|()| 0),
            R::TryAcquireExclusive {
                lock,
            } => Ok(u64::from(
                self.with_sched(|s| s.rwlocks.try_lock(lock, true)),
            )),
            R::TryAcquireShared {
                lock,
            } => Ok(u64::from(
                self.with_sched(|s| s.rwlocks.try_lock(lock, false)),
            )),
            R::ReleaseSrw {
                lock,
            } => {
                self.unlock_srw(lock);
                Ok(0)
            }

            // Condition variables.
            R::InitializeCondition {
                condition,
            } => {
                self.with_sched(|s| s.cond_waiters.clear(condition));
                Ok(0)
            }
            R::WakeCondition {
                condition,
            } => {
                self.wake_cond(condition, false);
                Ok(0)
            }
            R::WakeAllConditions {
                condition,
            } => {
                self.wake_cond(condition, true);
                Ok(0)
            }
            R::SleepOnSection {
                condition,
                section,
                milliseconds,
            } => {
                let waited = self.cond_wait(condition, section, deadline_after(milliseconds));

                self.timed_sleep_result(waited)
            }
            R::SleepOnSrw {
                condition,
                lock,
                milliseconds,
                flags,
            } => {
                let deadline = deadline_after(milliseconds);
                let write = flags & CONDITION_VARIABLE_LOCKMODE_SHARED == 0;

                self.unlock_srw(lock);
                let waited = self
                    .queue_on_cond(condition, deadline)
                    .and_then(|code| self.lock_srw(lock, write).map(|()| code));

                self.timed_sleep_result(waited)
            }

            // Semaphores and events: (attributes, initial, maximum, name) and
            // (attributes, manual reset, initially set, name).
            R::CreateSemaphore {
                attributes: _,
                initial,
                maximum,
                name,
            } => self.create_semaphore(initial, maximum, name.0, false),
            R::CreateSemaphoreWide {
                attributes: _,
                initial,
                maximum,
                name,
            } => self.create_semaphore(initial, maximum, name.0, true),
            R::ReleaseSemaphore {
                semaphore,
                count: release,
                previous: out,
            } if self.owns(semaphore) => {
                let release = release as i32;
                let released = self.with_sched(|s| {
                    let Some(Object::Semaphore {
                        count,
                        max,
                    }) = s.objects.get_mut(semaphore)
                    else {
                        return Err(WinError::INVALID_PARAMETER);
                    };
                    let previous = *count;

                    if release <= 0 || (*max - previous) < release as u32 {
                        return Err(WinError::TOO_MANY_POSTS);
                    }

                    *count += release as u32;
                    s.wake_object_waiters();
                    Ok(previous)
                });
                let previous = match released {
                    Ok(previous) => previous,
                    Err(code) => {
                        self.set_last_error(code);
                        return Some(Ok(vec![0]));
                    }
                };

                if out.0 != 0
                    && let Err(trap) = self.put(out.0, &previous.to_le_bytes())
                {
                    return Some(Err(trap));
                }

                Ok(1)
            }
            R::CreateEvent {
                attributes: _,
                manual,
                set,
                name,
            } => self.create_event(manual != 0, set != 0, name.0, false),
            R::CreateEventWide {
                attributes: _,
                manual,
                set,
                name,
            } => self.create_event(manual != 0, set != 0, name.0, true),
            R::SetEvent {
                event,
            }
            | R::ResetEvent {
                event,
            } if self.owns(event) => {
                let now_set = matches!(request, R::SetEvent { .. });
                let found = self.with_sched(|s| {
                    let Some(Object::Event {
                        set,
                        real,
                        ..
                    }) = s.objects.get_mut(event)
                    else {
                        return false;
                    };

                    *set = now_set;

                    if *real != 0 {
                        real_event_call(*real, now_set);
                    }

                    if now_set {
                        s.wake_object_waiters();
                    }

                    true
                });

                if !found {
                    self.set_last_error(WinError::INVALID_PARAMETER);
                    return Some(Ok(vec![0]));
                }

                Ok(1)
            }

            // Sleeping and yielding only matter once another thread exists.
            R::Sleep {
                milliseconds,
            } if started => match milliseconds {
                0 => self.yield_now(),
                ms => self.sleep_for(Duration::from_millis(ms as u64)).map(|_| ()),
            }
            .map(|()| 0),
            R::SwitchToThread {} if started => self.yield_now().map(|()| 1),
            _ => return None,
        };

        Some(result.map(|v| vec![v]))
    }

    /// What `SleepConditionVariable*` returns for how its wait ended.
    fn timed_sleep_result(&mut self, waited: Res<u64>) -> Res<u64> {
        match waited {
            Ok(code) if code == Errno::TIMEDOUT.returned() => {
                self.set_last_error(WinError::TIMEOUT);
                Ok(0)
            }
            other => other.map(|_| 1),
        }
    }

    fn create_semaphore(&mut self, initial: u32, maximum: u32, name: u64, wide: bool) -> Res<u64> {
        let (initial, max) = (initial as i32, maximum as i32);

        if max <= 0 || initial < 0 || initial > max {
            self.set_last_error(WinError::INVALID_PARAMETER);
            return Ok(0);
        }

        let object = Object::Semaphore {
            count: initial as u32,
            max: max as u32,
        };

        self.create_object(object, name, wide)
    }

    fn create_event(&mut self, manual: bool, set: bool, name: u64, wide: bool) -> Res<u64> {
        let object = Object::Event {
            manual,
            set,
            real: 0,
        };

        self.create_object(object, name, wide)
    }

    fn owns(&self, handle: Handle) -> bool {
        // Both kernel-backed events and threads occupy the native handle range. Look only
        // in an existing scheduler; an unrelated native call must not create one.
        handle.0 != 0
            && self
                .native
                .shared
                .as_ref()
                .is_some_and(|s| s.lock().objects.contains_key(handle))
    }

    /// A handle the scheduler made and has since closed. It names nothing, so a wait on it
    /// fails (`WAIT_FAILED`) instead of going to a native call that cannot know it. Kernel
    /// handles (Windows threads, events) are not tracked: the kernel reports those itself.
    fn was_closed(&self, handle: Handle) -> bool {
        self.numbered(handle) && !self.owns(handle)
    }

    /// Whether `handle` is one the scheduler numbered itself, open or closed.
    fn numbered(&self, handle: Handle) -> bool {
        self.native.shared.as_ref().is_some_and(|shared| {
            let issued = HANDLE_BASE..HANDLE_BASE + shared.lock().next_object * 4;

            issued.contains(&handle.0) && handle.0.is_multiple_of(4)
        })
    }

    /// `CreateEvent` and `CreateSemaphore`: a handle to the object called what is at `name`, or to
    /// `object` when there is none (or no name).
    fn create_object(&mut self, mut object: Object, name: u64, wide: bool) -> Res<u64> {
        let name: Arc<str> = match name {
            0 => "".into(),
            _ if wide => self.wide_string(name)?.into(),
            _ => self.c_string(name)?.into(),
        };

        if name.is_empty() {
            let real = object.make_real();

            self.set_last_error(WinError::NONE);

            return Ok(self.new_object_at(Handle(real), object).0);
        }

        let kind = std::mem::discriminant(&object);
        let existing = self.with_sched(|s| {
            s.objects
                .of_name(&name)
                .map(|named| (std::mem::discriminant(named), named.real()))
        });
        let real = match existing {
            Some((other, _)) if other != kind => {
                self.set_last_error(WinError::INVALID_HANDLE);
                return Ok(0);
            }
            Some((_, real)) => real,
            None => object.make_real(),
        };
        let duplicate = real_event_duplicate(real);
        let handle = if duplicate == 0 {
            self.next_handle()
        } else {
            Handle(duplicate)
        };

        self.with_sched(|s| s.objects.insert_named(handle, &name, object));
        self.set_last_error(if existing.is_some() {
            WinError::ALREADY_EXISTS
        } else {
            WinError::NONE
        });
        Ok(handle.0)
    }

    /// Take the SRW lock at `lock`, alone (`write`) or among readers.
    fn lock_srw(&mut self, lock: u64, write: bool) -> Res<()> {
        while !self.with_sched(|s| s.rwlocks.try_lock(lock, write)) {
            self.block(Block::Mutex(lock))?;
        }

        Ok(())
    }

    fn unlock_srw(&mut self, lock: u64) {
        self.with_sched(|s| {
            s.rwlocks.unlock(lock);
            s.wake(Block::Mutex(lock));
        });
    }

    /// Like `new_object`, but the object is known by `handle` when that is not 0 (a kernel
    /// handle).
    fn new_object_at(&mut self, handle: Handle, object: Object) -> Handle {
        if handle.0 == 0 {
            return self.new_object(object);
        }

        self.with_sched(|s| s.objects.insert(handle, object));
        handle
    }

    fn new_object(&mut self, object: Object) -> Handle {
        let handle = self.next_handle();

        self.with_sched(|s| s.objects.insert(handle, object));
        handle
    }

    fn next_handle(&mut self) -> Handle {
        self.with_sched(|s| {
            s.next_object += 1;
            Handle(HANDLE_BASE + (s.next_object - 1) * 4)
        })
    }

    /// `CreateThread(attributes, stack size, start, parameter, flags, id out)`: the handle, or
    /// null when no thread could be started.
    fn create_thread(
        &mut self,
        program: &Program,
        start: u64,
        parameter: u64,
        flags: u32,
        id_out: u64,
    ) -> Res<u64> {
        const CREATE_SUSPENDED: u32 = 4;
        let valid_entry = self.thread_entry_abi(program, start, Ty::I32);

        if !valid_entry {
            return self.trap("Win32 thread entry ABI requires one pointer argument and one 32-bit result with C convention");
        }

        let Some(id) =
            self.spawn_gated_thread(program, start, parameter, flags & CREATE_SUSPENDED != 0)?
        else {
            return Ok(0);
        };
        let shared = self.shared();
        let native_id = {
            let mut s = shared.lock();

            while s.threads[id].native_id == 0 {
                s = shared
                    .cv
                    .wait(s)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }

            s.threads[id].native_id
        };

        if id_out != 0 {
            self.put(id_out, &native_id.to_le_bytes())?;
        }

        Ok(self.thread_object(id))
    }

    /// `WaitForSingleObject` / `WaitForMultipleObjects` on handles the scheduler owns.
    pub(super) fn wait_objects(
        &mut self,
        handles: &[Handle],
        all: bool,
        milliseconds: u32,
    ) -> Res<u64> {
        let deadline = deadline_after(milliseconds);

        loop {
            let done = self.with_sched(|s| {
                let mut ready = Vec::new();

                for (i, h) in handles.iter().enumerate() {
                    let object = s.objects.get_mut(*h)?;

                    if object.signaled(&s.threads) {
                        ready.push(i);
                    }
                }

                let done = if all {
                    ready.len() == handles.len()
                } else {
                    !ready.is_empty()
                };

                if !done {
                    return Some(None);
                }

                let taken = if all {
                    &ready[..]
                } else {
                    &ready[..1]
                };

                for &i in taken {
                    if let Some(object) = s.objects.get_mut(handles[i]) {
                        object.consume();
                    }
                }

                Some(Some(if all {
                    WAIT_OBJECT_0
                } else {
                    WAIT_OBJECT_0 + ready[0] as u64
                }))
            });

            match done {
                None => {
                    self.set_last_error(WinError::INVALID_PARAMETER);
                    return Ok(WAIT_FAILED);
                }
                Some(Some(result)) => return Ok(result),
                Some(None) => {}
            }

            if milliseconds == 0 || deadline.is_some_and(|d| d <= Instant::now()) {
                return Ok(WAIT_TIMEOUT);
            }

            // Kernel events and actual OS thread termination need a native poll.
            // A Jai return wakes waiters just before its CRT/OS entry has returned.
            let poll = self.with_sched(|s| {
                handles.iter().any(|h| match s.objects.get(*h) {
                    // Jai completion already wakes waiters; poll only the final CRT/OS exit.
                    Some(Object::Thread(id)) => POLLS_THREAD_EXIT && s.threads[*id].finished,
                    Some(Object::Event {
                        real, ..
                    }) => *real != 0,
                    _ => false,
                })
            });
            let wake = if poll {
                let soon = Instant::now() + Duration::from_millis(1);
                Some(deadline.map_or(soon, |d| d.min(soon)))
            } else {
                deadline
            };

            self.block(Block::Object(wake))?;
        }
    }
}

/// When a Win32 timeout in milliseconds ends (`INFINITE`: never).
fn deadline_after(milliseconds: u32) -> Option<Instant> {
    (milliseconds != INFINITE).then(|| Instant::now() + Duration::from_millis(milliseconds as u64))
}

#[cfg(test)]
mod tests;
