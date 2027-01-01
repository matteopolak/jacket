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
#[cfg(any(unix, windows))]
use crate::interp::foreign::SyncFn;
use crate::interp::posix::PosixAbi;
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
        fun: SyncFn,
        args: &[u64],
    ) -> Res<Option<u64>> {
        use SyncFn as F;

        let arg = |i: usize| args.get(i).copied().unwrap_or(0);
        let object = arg(0);
        // The `pthread` calls return the error number; the semaphore calls set `errno`.
        let number = |code: Errno| u64::from(abi.errno(code).0);

        Ok(Some(match fun {
            F::SemInit => {
                let count = arg(2) as u32;

                self.with_sched(|s| {
                    s.objects.insert(
                        Handle(object),
                        Object::Semaphore {
                            count,
                            max: i32::MAX as u32,
                        },
                    );
                });
                0
            }
            F::SemDestroy => {
                self.with_sched(|s| s.objects.remove(Handle(object)));
                0
            }
            F::SemPost => {
                if self.release_semaphore(object) {
                    0
                } else {
                    self.sync_failed(abi, Errno::INVAL)?
                }
            }
            F::SemWait => self.take_semaphore(abi, object, u32::MAX, Errno::AGAIN)?,
            F::SemTryWait => self.take_semaphore(abi, object, 0, Errno::AGAIN)?,
            F::SemTimedWait => {
                let (seconds, nanos) = self.fetch_timespec(arg(1))?;
                let wait = until(absolute_deadline(seconds, nanos));

                self.take_semaphore(abi, object, wait, Errno::TIMEDOUT)?
            }
            F::SemGetValue => {
                let count = self.with_sched(|s| match s.objects.get(Handle(object)) {
                    Some(Object::Semaphore {
                        count, ..
                    }) => Some(*count),
                    _ => None,
                });

                match count {
                    Some(count) => {
                        self.store(Ty::I32, arg(1), u64::from(count))?;
                        0
                    }
                    None => self.sync_failed(abi, Errno::INVAL)?,
                }
            }
            // `semaphore_create(task, out, policy, value)`.
            F::MachCreate => {
                let count = arg(3) as u32;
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

                self.store(Ty::I32, arg(1), u64::from(name))?;
                0
            }
            // `semaphore_destroy(task, semaphore)`.
            F::MachDestroy => {
                self.with_sched(|s| {
                    s.objects
                        .remove(Handle(MACH_HANDLES | arg(1) as u32 as u64))
                });
                0
            }
            F::MachSignal => {
                u64::from(!self.release_semaphore(MACH_HANDLES | object as u32 as u64))
            }
            F::MachWait => {
                self.wait_objects(
                    &[Handle(MACH_HANDLES | object as u32 as u64)],
                    false,
                    u32::MAX,
                )?;
                0
            }
            // The `mach_timespec_t` is passed by value: the argument is its address.
            F::MachTimedWait => {
                let seconds = self.load(Ty::I32, arg(1))?;
                let nanos = self.load(Ty::I32, arg(1) + 4)?;
                let wait = seconds as u32 as u64 * 1000 + (nanos as u32 as u64).div_ceil(1_000_000);
                let handle = MACH_HANDLES | object as u32 as u64;
                let result = self.wait_objects(
                    &[Handle(handle)],
                    false,
                    u32::try_from(wait).unwrap_or(u32::MAX - 1),
                )?;

                if result == 0 {
                    0
                } else {
                    KERN_TIMED_OUT
                }
            }
            // The attribute objects differ in size; only their first words are used.
            F::MutexAttrInit | F::CondAttrInit => {
                self.store(Ty::I32, object, 0)?;
                0
            }
            F::MutexAttrSetType => {
                self.store(Ty::I32, object, arg(1))?;
                0
            }
            F::MutexAttrGetType => {
                let kind = self.load(Ty::I32, object)?;

                self.store(Ty::I32, arg(1), kind)?;
                0
            }
            // The detach state at 0 and the stack size at 8: every `pthread_attr_t` has room.
            F::AttrInit => {
                self.store(Ty::I64, object, 0)?;
                self.store(Ty::I64, object + 8, 0)?;
                0
            }
            F::AttrSetStackSize => {
                self.store(Ty::I64, object + 8, arg(1))?;
                0
            }
            F::AttrGetStackSize => {
                let size = self.load(Ty::I64, object + 8)?;

                self.store(Ty::I64, arg(1), size)?;
                0
            }
            F::AttrSetDetachState => {
                self.store(Ty::I32, object, arg(1))?;
                0
            }
            F::AttrGetDetachState => {
                let state = self.load(Ty::I32, object)?;

                self.store(Ty::I32, arg(1), state)?;
                0
            }
            F::Accept => 0,
            F::RwInit => {
                self.with_sched(|s| s.rwlocks.init(object));
                0
            }
            F::RwTryRead | F::RwTryWrite => {
                if self.with_sched(|s| s.rwlocks.try_lock(object, fun == F::RwTryWrite)) {
                    0
                } else {
                    number(Errno::BUSY)
                }
            }
            F::RwReadLock | F::RwWriteLock => {
                while !self.with_sched(|s| s.rwlocks.try_lock(object, fun == F::RwWriteLock)) {
                    self.block(Block::Object(Some(Instant::now() + POLL)))?;
                }

                0
            }
            F::RwUnlock => {
                self.with_sched(|s| s.rwlocks.unlock(object));
                0
            }
            F::KeyCreate => {
                let key = self.with_sched(|s| {
                    s.posix.next_key += 1;
                    s.posix.next_key
                });
                // `pthread_key_t` is an `unsigned long` on macOS and an `int` elsewhere.
                let width = if abi.darwin() {
                    Ty::I64
                } else {
                    Ty::I32
                };

                self.store(width, object, key)?;
                0
            }
            F::KeyDelete => {
                self.with_sched(|s| s.posix.values.retain(|&(key, _), _| key != object));
                0
            }
            F::SetSpecific => {
                let value = arg(1);

                self.with_sched(|s| {
                    let thread = s.current().unwrap_or(0);

                    s.posix.values.insert((object, thread), value);
                });
                0
            }
            F::GetSpecific => self.with_sched(|s| {
                let thread = s.current().unwrap_or(0);

                s.posix.values.get(&(object, thread)).copied().unwrap_or(0)
            }),
            F::Equal => u64::from(arg(0) == arg(1)),
            // `clock_nanosleep(clock, flags, request, remaining)`; flag 1 is an absolute time.
            F::ClockNanosleep => {
                let Some(now) = abi.clock_kind(arg(0)).and_then(|kind| HostClock.read(kind)) else {
                    return Ok(Some(number(Errno::INVAL)));
                };
                let Some(mut wait) = self.fetch_sleep(arg(2))? else {
                    return Ok(Some(number(Errno::INVAL)));
                };

                if arg(1) & 1 != 0 {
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
