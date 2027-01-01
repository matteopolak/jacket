//! The synchronisation calls of a program built for a POSIX OS whose C library is not the
//! host's, on the thread scheduler: semaphores (POSIX and Mach), read-write locks, thread-specific
//! values and the attribute objects, whose sizes differ between C libraries.
//!
//! Threads, mutexes and condition variables are emulated for every program (`ops.rs`). Here
//! the host's own calls would write its larger objects over the program's, or do not exist.
use std::time::{Duration, Instant};

use super::sched::Block;
use super::win32::Object;
use super::worker::absolute_deadline;
use super::{Interp, Res, Ty};
use crate::fxhash::HashMap;
use crate::interp::clock::Clock;
use crate::interp::clock::host::HostClock;
use crate::interp::errno::Errno;
use crate::interp::posix::PosixAbi;
#[cfg(any(unix, windows))]
use crate::interp::thread_calls::{Fails, SyncCall, SyncRequest};
use crate::interp::windows_types::Handle;

/// What the scheduler keeps for these calls. Thread-specific destructors are not run.
#[derive(Default)]
pub(super) struct PosixSync {
    next_key: u64,
    /// Thread-specific values by key and thread.
    values: HashMap<(u64, usize), u64>,
}

/// Mach semaphores are numbers: their objects sit under addresses no program memory has.
const MACH_HANDLES: u64 = 0xffff_fffe_0000_0000;

/// `KERN_OPERATION_TIMED_OUT`.
const KERN_TIMED_OUT: u64 = 49;

/// How often a thread waiting for a read-write lock looks again.
const POLL: Duration = Duration::from_millis(1);

/// The milliseconds from now until `deadline`, rounded up.
fn until(deadline: Instant) -> u32 {
    let left = deadline.saturating_duration_since(Instant::now());

    u32::try_from(left.as_micros().div_ceil(1000)).unwrap_or(u32::MAX - 1)
}

// The host modules (`foreign/answers`) give this `set_program_errno`.
#[cfg(any(unix, windows))]
impl Interp {
    /// Answer `fun` for a program of `abi`. `None`: these arguments ask for
    /// something not answered.
    pub(in crate::interp) fn posix_sync(
        &mut self,
        abi: PosixAbi,
        call: SyncCall,
        args: &[u64],
    ) -> Res<Option<u64>> {
        use SyncRequest as R;

        let (request, fails) = call.read(args);
        // A call's failure, as its row reports it.
        let fail = |interp: &mut Self, code: Errno| match fails {
            Fails::Errno => interp.sync_failed(abi, code),
            Fails::Returned => Ok(u64::from(abi.errno(code).0)),
        };
        let mach = |semaphore: u32| MACH_HANDLES | u64::from(semaphore);

        Ok(Some(match request {
            R::SemInit {
                semaphore,
                shared: _,
                count,
            } => {
                self.with_sched(|s| {
                    s.objects.insert(
                        Handle(semaphore),
                        Object::Semaphore {
                            count,
                            max: i32::MAX as u32,
                        },
                    );
                });
                0
            }
            R::SemDestroy {
                semaphore,
            } => {
                self.with_sched(|s| s.objects.remove(Handle(semaphore)));
                0
            }
            R::SemPost {
                semaphore,
            } => {
                if self.release_semaphore(semaphore) {
                    0
                } else {
                    fail(self, Errno::INVAL)?
                }
            }
            R::SemWait {
                semaphore,
            } => self.take_semaphore(abi, semaphore, u32::MAX, Errno::AGAIN)?,
            R::SemTryWait {
                semaphore,
            } => self.take_semaphore(abi, semaphore, 0, Errno::AGAIN)?,
            R::SemTimedWait {
                semaphore,
                deadline,
            } => {
                let (seconds, nanos) = self.fetch_timespec(deadline.0)?;
                let wait = until(absolute_deadline(seconds, nanos));

                self.take_semaphore(abi, semaphore, wait, Errno::TIMEDOUT)?
            }
            R::SemGetValue {
                semaphore,
                value,
            } => {
                let count = self.with_sched(|s| match s.objects.get(Handle(semaphore)) {
                    Some(Object::Semaphore {
                        count, ..
                    }) => Some(*count),
                    _ => None,
                });

                match count {
                    Some(count) => {
                        self.store(Ty::I32, value.0, u64::from(count))?;
                        0
                    }
                    None => fail(self, Errno::INVAL)?,
                }
            }
            R::MachCreate {
                task: _,
                semaphore,
                policy: _,
                count,
            } => {
                let name = self.with_sched(|s| {
                    s.next_object += 1;
                    let name = s.next_object;

                    s.objects.insert(
                        Handle(MACH_HANDLES | name),
                        Object::Semaphore {
                            count,
                            max: i32::MAX as u32,
                        },
                    );
                    name as u32
                });

                self.store(Ty::I32, semaphore.0, u64::from(name))?;
                0
            }
            R::MachDestroy {
                task: _,
                semaphore,
            } => {
                self.with_sched(|s| s.objects.remove(Handle(mach(semaphore))));
                0
            }
            R::MachSignal {
                semaphore,
            } => u64::from(!self.release_semaphore(mach(semaphore))),
            R::MachWait {
                semaphore,
            } => {
                self.wait_objects(&[Handle(mach(semaphore))], false, u32::MAX)?;
                0
            }
            // The `mach_timespec_t` is passed by value: the argument is its address.
            R::MachTimedWait {
                semaphore,
                time,
            } => {
                let seconds = self.load(Ty::I32, time.0)?;
                let nanos = self.load(Ty::I32, time.0 + 4)?;
                let wait = seconds as u32 as u64 * 1000 + (nanos as u32 as u64).div_ceil(1_000_000);
                let result = self.wait_objects(
                    &[Handle(mach(semaphore))],
                    false,
                    u32::try_from(wait).unwrap_or(u32::MAX - 1),
                )?;

                if result == 0 {
                    0
                } else {
                    KERN_TIMED_OUT
                }
            }
            request @ (R::MutexAttrInit {
                ..
            }
            | R::CondAttrInit {
                ..
            }
            | R::MutexAttrSetType {
                ..
            }
            | R::MutexAttrGetType {
                ..
            }
            | R::AttrInit {
                ..
            }
            | R::AttrSetStackSize {
                ..
            }
            | R::AttrGetStackSize {
                ..
            }
            | R::AttrSetDetachState {
                ..
            }
            | R::AttrGetDetachState {
                ..
            }) => self.sync_attributes(request)?,
            R::Accept {} => 0,
            R::RwInit {
                lock,
            } => {
                self.with_sched(|s| s.rwlocks.init(lock));
                0
            }
            R::RwTryRead {
                lock,
            }
            | R::RwTryWrite {
                lock,
            } => {
                let write = call == SyncCall::RwTryWrite;

                if self.with_sched(|s| s.rwlocks.try_lock(lock, write)) {
                    0
                } else {
                    fail(self, Errno::BUSY)?
                }
            }
            R::RwReadLock {
                lock,
            }
            | R::RwWriteLock {
                lock,
            } => {
                let write = call == SyncCall::RwWriteLock;

                while !self.with_sched(|s| s.rwlocks.try_lock(lock, write)) {
                    self.block(Block::Object(Some(Instant::now() + POLL)))?;
                }

                0
            }
            R::RwUnlock {
                lock,
            } => {
                self.with_sched(|s| s.rwlocks.unlock(lock));
                0
            }
            request @ (R::KeyCreate {
                ..
            }
            | R::KeyDelete {
                ..
            }
            | R::SetSpecific {
                ..
            }
            | R::GetSpecific {
                ..
            }) => self.sync_keys(abi, request)?,
            R::Equal {
                first,
                second,
            } => u64::from(first == second),
            // Flag 1 is an absolute time.
            R::ClockNanosleep {
                clock,
                flags,
                request,
            } => {
                let Some(now) = abi.clock_kind(clock).and_then(|kind| HostClock.read(kind)) else {
                    return Ok(Some(fail(self, Errno::INVAL)?));
                };
                let Some(mut wait) = self.fetch_sleep(request.0)? else {
                    return Ok(Some(fail(self, Errno::INVAL)?));
                };

                if flags & 1 != 0 {
                    wait = wait.saturating_sub(now);
                }

                if self.multi {
                    self.sleep_for(wait)?;
                } else {
                    std::thread::sleep(wait);
                }

                0
            }
        }))
    }

    /// The attribute calls. The objects differ in size between libraries; only their first
    /// words are used.
    fn sync_attributes(&mut self, request: SyncRequest) -> Res<u64> {
        use SyncRequest as R;

        match request {
            R::MutexAttrInit {
                attributes,
            }
            | R::CondAttrInit {
                attributes,
            } => {
                self.store(Ty::I32, attributes.0, 0)?;
            }
            R::MutexAttrSetType {
                attributes,
                kind,
            } => {
                self.store(Ty::I32, attributes.0, u64::from(kind))?;
            }
            R::MutexAttrGetType {
                attributes,
                kind,
            } => {
                let stored = self.load(Ty::I32, attributes.0)?;

                self.store(Ty::I32, kind.0, stored)?;
            }
            // The detach state at 0 and the stack size at 8: every `pthread_attr_t` has room.
            R::AttrInit {
                attributes,
            } => {
                self.store(Ty::I64, attributes.0, 0)?;
                self.store(Ty::I64, attributes.0 + 8, 0)?;
            }
            R::AttrSetStackSize {
                attributes,
                size,
            } => {
                self.store(Ty::I64, attributes.0 + 8, size)?;
            }
            R::AttrGetStackSize {
                attributes,
                size,
            } => {
                let stored = self.load(Ty::I64, attributes.0 + 8)?;

                self.store(Ty::I64, size.0, stored)?;
            }
            R::AttrSetDetachState {
                attributes,
                state,
            } => {
                self.store(Ty::I32, attributes.0, u64::from(state))?;
            }
            R::AttrGetDetachState {
                attributes,
                state,
            } => {
                let stored = self.load(Ty::I32, attributes.0)?;

                self.store(Ty::I32, state.0, stored)?;
            }
            _ => {}
        }

        Ok(0)
    }

    /// The thread-specific keys and values: the value got, 0 for the other calls.
    fn sync_keys(&mut self, abi: PosixAbi, request: SyncRequest) -> Res<u64> {
        use SyncRequest as R;

        Ok(match request {
            R::KeyCreate {
                key,
            } => {
                let made = self.with_sched(|s| {
                    s.posix.next_key += 1;
                    s.posix.next_key
                });
                // `pthread_key_t` is an `unsigned long` on macOS and an `int` elsewhere.
                let width = if abi.darwin() {
                    Ty::I64
                } else {
                    Ty::I32
                };

                self.store(width, key.0, made)?;
                0
            }
            R::KeyDelete {
                key,
            } => {
                self.with_sched(|s| s.posix.values.retain(|&(k, _), _| k != key));
                0
            }
            R::SetSpecific {
                key,
                value,
            } => {
                self.with_sched(|s| {
                    let thread = s.current().unwrap_or(0);

                    s.posix.values.insert((key, thread), value);
                });
                0
            }
            R::GetSpecific {
                key,
            } => self.with_sched(|s| {
                let thread = s.current().unwrap_or(0);

                s.posix.values.get(&(key, thread)).copied().unwrap_or(0)
            }),
            _ => 0,
        })
    }

    /// Fail a call that reports through `errno` with Linux's error `code`; returns -1.
    fn sync_failed(&mut self, abi: PosixAbi, code: Errno) -> Res<u64> {
        self.set_program_errno(abi, code);
        Ok(u64::MAX)
    }

    /// Add one count to the semaphore `handle`; `false` when there is none.
    fn release_semaphore(&mut self, handle: u64) -> bool {
        self.with_sched(|s| {
            let Some(Object::Semaphore {
                count, ..
            }) = s.objects.get_mut(Handle(handle))
            else {
                return false;
            };

            *count = count.saturating_add(1);
            s.wake_object_waiters();
            true
        })
    }

    /// `sem_wait` and its kin: take a count within `milliseconds`, else fail with `late`.
    fn take_semaphore(
        &mut self,
        abi: PosixAbi,
        handle: u64,
        milliseconds: u32,
        late: Errno,
    ) -> Res<u64> {
        if !self.with_sched(|s| s.objects.contains_key(Handle(handle))) {
            return self.sync_failed(abi, Errno::INVAL);
        }

        match self.wait_objects(&[Handle(handle)], false, milliseconds)? {
            0 => Ok(0),
            _ => self.sync_failed(abi, late),
        }
    }
}
