//! The `pthread` calls the thread schedulers answer, and the synchronisation calls beside them,
//! each described once.
//!
//! [`Scheduler`] is what a scheduler does: `threads/ops.rs` runs each thread on an OS thread of
//! its own and blocks it, `threads_inline.rs` runs them all on one and suspends it. The table
//! below describes each call, and [`answer`] decodes it for either.
//!
//! Mutexes and conditions are named by the address of the program's object. A call that has to
//! wait returns a trap for the scheduler that waits by unwinding, so none of them is `?`-ed
//! into a number before the scheduler has seen it.
#![cfg_attr(
    not(any(unix, windows)),
    expect(dead_code, reason = "the browser answers no synchronisation call")
)]
use std::time::Duration;

use super::errno::Errno;
use super::params::{GuestAddr, calls};
use super::windows_types::Handle;
use super::{Program, Res};

calls! {
    /// A thread procedure of a POSIX C library. It returns the error number itself.
    pub(super) enum ThreadCall => ThreadRequest;
    Create(thread: GuestAddr, attributes: GuestAddr, start: GuestAddr, argument: u64) = "pthread_create",
    Join(thread: u64, result: GuestAddr) = "pthread_join",
    TryJoin(thread: u64, result: GuestAddr) = "pthread_tryjoin_np",
    Detach(thread: u64) = "pthread_detach",
    SelfId() = "pthread_self",
    SetName() = "pthread_setname_np",
    GetName() = "pthread_getname_np",
    MutexInit(mutex: GuestAddr) = "pthread_mutex_init",
    MutexDestroy(mutex: GuestAddr) = "pthread_mutex_destroy",
    MutexLock(mutex: GuestAddr) = "pthread_mutex_lock",
    MutexTryLock(mutex: GuestAddr) = "pthread_mutex_trylock",
    MutexUnlock(mutex: GuestAddr) = "pthread_mutex_unlock",
    CondInit(condition: GuestAddr) = "pthread_cond_init",
    CondDestroy(condition: GuestAddr) = "pthread_cond_destroy",
    CondSignal(condition: GuestAddr) = "pthread_cond_signal",
    CondBroadcast(condition: GuestAddr) = "pthread_cond_broadcast",
    CondWait(condition: GuestAddr, mutex: GuestAddr) = "pthread_cond_wait",
    CondTimedWait(condition: GuestAddr, mutex: GuestAddr, deadline: GuestAddr) = "pthread_cond_timedwait" | "__pthread_cond_timedwait64",
    Nanosleep(request: GuestAddr) = "nanosleep" | "__nanosleep64",
    MicroSleep(microseconds: u32) = "usleep",
    Sleep(seconds: u32) = "sleep",
    Yield() = "sched_yield" | "pthread_yield_np",
    YieldForWait() = "jai_sched_yield_for_wait",
}

/// How a synchronisation call reports that it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fails {
    /// -1, with the error number in `errno`: the semaphores of POSIX.
    Errno,
    /// The error number, or Mach's code, is the result.
    Returned,
}

calls! {
    /// The synchronisation calls answered (`threads/posix_sync.rs`) for a program whose C
    /// library is not the machine's. `Accept` is an attribute setting or release with nothing to
    /// do. A `semaphore` or a `lock` is the address of the program's object, or Mach's number.
    pub(super) enum SyncCall => SyncRequest, fails: Fails;
    SemInit(semaphore: u64, shared: u32, count: u32) = "sem_init" => Fails::Errno,
    SemDestroy(semaphore: u64) = "sem_destroy" => Fails::Errno,
    SemPost(semaphore: u64) = "sem_post" => Fails::Errno,
    SemWait(semaphore: u64) = "sem_wait" => Fails::Errno,
    SemTryWait(semaphore: u64) = "sem_trywait" => Fails::Errno,
    SemTimedWait(semaphore: u64, deadline: GuestAddr) = "sem_timedwait" | "__sem_timedwait64" => Fails::Errno,
    SemGetValue(semaphore: u64, value: GuestAddr) = "sem_getvalue" => Fails::Errno,
    MachCreate(task: u64, semaphore: GuestAddr, policy: u32, count: u32) = "semaphore_create" => Fails::Returned,
    MachDestroy(task: u64, semaphore: u32) = "semaphore_destroy" => Fails::Returned,
    MachSignal(semaphore: u32) = "semaphore_signal" => Fails::Returned,
    MachWait(semaphore: u32) = "semaphore_wait" => Fails::Returned,
    MachTimedWait(semaphore: u32, time: GuestAddr) = "semaphore_timedwait" => Fails::Returned,
    MutexAttrInit(attributes: GuestAddr) = "pthread_mutexattr_init" => Fails::Returned,
    MutexAttrSetType(attributes: GuestAddr, kind: u32) = "pthread_mutexattr_settype" => Fails::Returned,
    MutexAttrGetType(attributes: GuestAddr, kind: GuestAddr) = "pthread_mutexattr_gettype" => Fails::Returned,
    CondAttrInit(attributes: GuestAddr) = "pthread_condattr_init" => Fails::Returned,
    AttrInit(attributes: GuestAddr) = "pthread_attr_init" => Fails::Returned,
    AttrSetStackSize(attributes: GuestAddr, size: u64) = "pthread_attr_setstacksize" => Fails::Returned,
    AttrGetStackSize(attributes: GuestAddr, size: GuestAddr) = "pthread_attr_getstacksize" => Fails::Returned,
    AttrSetDetachState(attributes: GuestAddr, state: u32) = "pthread_attr_setdetachstate" => Fails::Returned,
    AttrGetDetachState(attributes: GuestAddr, state: GuestAddr) = "pthread_attr_getdetachstate" => Fails::Returned,
    Accept() = "pthread_attr_setguardsize" | "pthread_attr_destroy" | "pthread_mutexattr_destroy" | "pthread_condattr_destroy" | "pthread_rwlock_destroy" => Fails::Returned,
    RwInit(lock: u64) = "pthread_rwlock_init" => Fails::Returned,
    RwReadLock(lock: u64) = "pthread_rwlock_rdlock" => Fails::Returned,
    RwWriteLock(lock: u64) = "pthread_rwlock_wrlock" => Fails::Returned,
    RwTryRead(lock: u64) = "pthread_rwlock_tryrdlock" => Fails::Returned,
    RwTryWrite(lock: u64) = "pthread_rwlock_trywrlock" => Fails::Returned,
    RwUnlock(lock: u64) = "pthread_rwlock_unlock" => Fails::Returned,
    KeyCreate(key: GuestAddr) = "pthread_key_create" => Fails::Returned,
    KeyDelete(key: u64) = "pthread_key_delete" => Fails::Returned,
    SetSpecific(key: u64, value: u64) = "pthread_setspecific" => Fails::Returned,
    GetSpecific(key: u64) = "pthread_getspecific" => Fails::Returned,
    Equal(first: u64, second: u64) = "pthread_equal" => Fails::Returned,
    ClockNanosleep(clock: u64, flags: u32, request: GuestAddr) = "clock_nanosleep" | "__clock_nanosleep_time64" => Fails::Returned,
}

impl SyncCall {
    /// The call with `args`, and how it fails.
    pub(super) fn read(self, args: &[u64]) -> (SyncRequest, Fails) {
        (self.request(args), self.fails())
    }
}

calls! {
    /// The Win32 thread and synchronisation procedures the OS-thread scheduler emulates
    /// (`threads/win32.rs`). Each reports failure through its result and the last error. A call
    /// on a handle the scheduler did not make goes to the real procedure.
    pub(super) enum Win32Call => Win32Request;
    CreateThread(attributes: GuestAddr, stack: u64, start: GuestAddr, parameter: u64, flags: u32, id: GuestAddr) = "CreateThread" | "_beginthreadex",
    ExitThread(code: u32) = "ExitThread" | "_endthreadex",
    GetThreadId(thread: Handle) = "GetThreadId",
    ResumeThread(thread: Handle) = "ResumeThread",
    SuspendThread(thread: Handle) = "SuspendThread",
    GetExitCodeThread(thread: Handle, code: GuestAddr) = "GetExitCodeThread",
    CloseHandle(handle: Handle) = "CloseHandle",
    Wait(handle: Handle, milliseconds: u32) = "WaitForSingleObject" | "WaitForSingleObjectEx",
    WaitMany(count: u32, handles: GuestAddr, all: u32, milliseconds: u32) = "WaitForMultipleObjects" | "WaitForMultipleObjectsEx",
    ResetCriticalSection(section: u64) = "InitializeCriticalSection" | "InitializeCriticalSectionAndSpinCount" | "InitializeCriticalSectionEx" | "DeleteCriticalSection",
    EnterCriticalSection(section: u64) = "EnterCriticalSection",
    TryEnterCriticalSection(section: u64) = "TryEnterCriticalSection",
    LeaveCriticalSection(section: u64) = "LeaveCriticalSection",
    InitializeSrw(lock: u64) = "InitializeSRWLock",
    AcquireExclusive(lock: u64) = "AcquireSRWLockExclusive",
    AcquireShared(lock: u64) = "AcquireSRWLockShared",
    TryAcquireExclusive(lock: u64) = "TryAcquireSRWLockExclusive",
    TryAcquireShared(lock: u64) = "TryAcquireSRWLockShared",
    ReleaseSrw(lock: u64) = "ReleaseSRWLockExclusive" | "ReleaseSRWLockShared",
    InitializeCondition(condition: u64) = "InitializeConditionVariable",
    WakeCondition(condition: u64) = "WakeConditionVariable",
    WakeAllConditions(condition: u64) = "WakeAllConditionVariable",
    SleepOnSection(condition: u64, section: u64, milliseconds: u32) = "SleepConditionVariableCS",
    SleepOnSrw(condition: u64, lock: u64, milliseconds: u32, flags: u32) = "SleepConditionVariableSRW",
    CreateSemaphore(attributes: u64, initial: u32, maximum: u32, name: GuestAddr) = "CreateSemaphoreA" | "CreateSemaphoreExA",
    CreateSemaphoreWide(attributes: u64, initial: u32, maximum: u32, name: GuestAddr) = "CreateSemaphoreW" | "CreateSemaphoreExW",
    ReleaseSemaphore(semaphore: Handle, count: u32, previous: GuestAddr) = "ReleaseSemaphore",
    CreateEvent(attributes: u64, manual: u32, set: u32, name: GuestAddr) = "CreateEventA",
    CreateEventWide(attributes: u64, manual: u32, set: u32, name: GuestAddr) = "CreateEventW",
    SetEvent(event: Handle) = "SetEvent",
    ResetEvent(event: Handle) = "ResetEvent",
    Sleep(milliseconds: u32) = "Sleep" | "SleepEx",
    SwitchToThread() = "SwitchToThread",
}

impl Win32Call {
    /// The call with `args`.
    pub(super) fn read(self, args: &[u64]) -> Win32Request {
        self.request(args)
    }
}

/// A procedure the thread schedulers answer, found by its name once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Emulated {
    Posix(ThreadCall),
    Win32(Win32Call),
}

impl Emulated {
    pub(super) fn from_name(symbol: &str) -> Option<Emulated> {
        ThreadCall::from_name(symbol)
            .map(Emulated::Posix)
            .or_else(|| Win32Call::from_name(symbol).map(Emulated::Win32))
    }
}

/// The threads of one kind of scheduler.
pub(super) trait Scheduler {
    /// Whether the program has ever had a second thread.
    fn started(&self) -> bool;

    fn create(&mut self, program: &Program, out: u64, start: u64, argument: u64) -> Res<u64>;
    fn join(&mut self, thread: u64, result: u64) -> Res<u64>;
    fn try_join(&mut self, thread: u64, result: u64) -> Res<u64>;
    fn detach(&mut self, thread: u64) -> u64;
    fn self_id(&mut self) -> u64;

    /// `pthread_setname_np`, and `pthread_getname_np` without `set`, with the call's own
    /// arguments: their number differs between systems.
    fn name(&mut self, program: &Program, set: bool, args: &[u64]) -> Res<u64>;

    fn mutex_init(&mut self, mutex: u64);
    fn mutex_destroy(&mut self, mutex: u64);
    fn lock(&mut self, mutex: u64) -> Res<()>;
    fn try_lock(&mut self, mutex: u64) -> bool;

    /// `Err` with the error number when the caller does not hold the mutex.
    fn unlock(&mut self, mutex: u64) -> Result<(), u64>;

    /// Forget what waits on the condition.
    fn cond_clear(&mut self, condition: u64);

    fn wake(&mut self, condition: u64, all: bool);

    /// Wait on the condition, until the `timespec` at `deadline` when there is one. Returns 0 or
    /// the program's `ETIMEDOUT`.
    fn wait(
        &mut self,
        program: &Program,
        condition: u64,
        mutex: u64,
        deadline: Option<u64>,
    ) -> Res<u64>;

    /// The `nanosleep` request at `at`; `None` for one without a valid time.
    fn sleep_request(&mut self, at: u64) -> Res<Option<Duration>>;

    fn sleep(&mut self, time: Duration) -> Res<u64>;
    fn yield_now(&mut self) -> Res<()>;

    /// `jai_sched_yield_for_wait`; `None` for a scheduler that has no page to wait for.
    fn yield_for_wait(&mut self) -> Option<Res<u64>>;
}

/// Performs `call` on `scheduler`. `None`: what answers the call without threads does.
#[inline]
pub(super) fn answer<S: Scheduler>(
    scheduler: &mut S,
    program: &Program,
    call: ThreadCall,
    args: &[u64],
) -> Option<Res<u64>> {
    use ThreadRequest as R;

    let done = || Ok(0);
    // Sleeping and yielding only matter once another thread may exist.
    let started = scheduler.started();

    Some(match call.request(args) {
        R::Create {
            thread,
            attributes: _,
            start,
            argument,
        } => scheduler.create(program, thread.0, start.0, argument),
        R::Join {
            thread,
            result,
        } => scheduler.join(thread, result.0),
        R::TryJoin {
            thread,
            result,
        } => scheduler.try_join(thread, result.0),
        R::Detach {
            thread,
        } => Ok(scheduler.detach(thread)),
        R::SelfId {} => Ok(scheduler.self_id()),
        R::SetName {} => scheduler.name(program, true, args),
        R::GetName {} => scheduler.name(program, false, args),
        R::MutexInit {
            mutex,
        } => {
            scheduler.mutex_init(mutex.0);
            done()
        }
        R::MutexDestroy {
            mutex,
        } => {
            scheduler.mutex_destroy(mutex.0);
            done()
        }
        R::MutexLock {
            mutex,
        } => scheduler.lock(mutex.0).map(|()| 0),
        R::MutexTryLock {
            mutex,
        } => Ok(if scheduler.try_lock(mutex.0) {
            0
        } else {
            Errno::BUSY.returned()
        }),
        R::MutexUnlock {
            mutex,
        } => Ok(scheduler.unlock(mutex.0).err().unwrap_or(0)),
        R::CondInit {
            condition,
        }
        | R::CondDestroy {
            condition,
        } => {
            scheduler.cond_clear(condition.0);
            done()
        }
        R::CondSignal {
            condition,
        } => {
            scheduler.wake(condition.0, false);
            done()
        }
        R::CondBroadcast {
            condition,
        } => {
            scheduler.wake(condition.0, true);
            done()
        }
        R::CondWait {
            condition,
            mutex,
        } => scheduler.wait(program, condition.0, mutex.0, None),
        R::CondTimedWait {
            condition,
            mutex,
            deadline,
        } => scheduler.wait(program, condition.0, mutex.0, Some(deadline.0)),
        R::Nanosleep {
            request,
        } if started => match scheduler.sleep_request(request.0) {
            Ok(Some(time)) => scheduler.sleep(time),
            // What answers the call without threads refuses it, with `errno`.
            Ok(None) => return None,
            Err(trap) => Err(trap),
        },
        R::MicroSleep {
            microseconds,
        } if started => scheduler.sleep(Duration::from_micros(microseconds.into())),
        R::Sleep {
            seconds,
        } if started => scheduler.sleep(Duration::from_secs(seconds.into())),
        R::Yield {} if started => scheduler.yield_now().map(|()| 0),
        R::YieldForWait {} => scheduler.yield_for_wait()?,
        R::Nanosleep {
            ..
        }
        | R::MicroSleep {
            ..
        }
        | R::Sleep {
            ..
        }
        | R::Yield {} => return None,
    })
}
