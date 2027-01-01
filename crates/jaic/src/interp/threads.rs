//! Threads for interpreted programs under native `jaic -interp`.
//!
//! Every Jai thread is an OS thread, but only the one holding the baton runs interpreted code,
//! so `Interp` is never touched by two threads at once. The baton moves when its holder blocks
//! (join, mutex, condition variable, semaphore, sleep), yields, has run for a while
//! (`preemption_due`), or stays inside one native call for longer than `NATIVE_SLICE`: a thread
//! calling C keeps the baton but lets others take it (`enter_native`), and waits for it again
//! when C returns (`leave_native`). Short C calls therefore cost no switch, and long ones
//! (`read`, `accept`, a sleep in C) no longer stop the other threads.
//!
//! Mutexes and condition variables are emulated here instead of calling libc, because a
//! thread blocked inside libc on a lock another Jai thread holds could never get it.
//!
//! A thread C started itself that calls a `#c_call` procedure (an audio render thread) is
//! adopted for the length of that call: it becomes a scheduler thread, takes the baton like any
//! other, and may block and be woken. A callback on a thread already inside a native call of
//! this interpreter (C -> Jai -> C -> Jai) runs as that thread.
//!
//! The scheduler (`Sched`) sits behind one mutex shared by all of these threads (`Shared`,
//! also the gate thunks enter through). Each thread carries its own interpreter state
//! (`ExecState`) and puts it into `Interp` while it holds the baton.
//!
//! A thread's slot number is its id, and Jai code holds it (`pthread_t`, a Win32 handle). A slot
//! is free for the next thread once the thread has finished and its handle is gone
//! (`pthread_join` or `pthread_detach`, `CloseHandle`; an adopted thread's slot is free when its
//! callback returns), so a long `#run` that starts many short threads does not grow the
//! scheduler. Handles carry the slot's generation in their high half, so one kept after its
//! slot was reused is invalid instead of naming the new thread (`Slots` in `thread_sync.rs`,
//! shared with the inline scheduler). Scans visit only `Sched::live`, the unfinished slots.
//!
//! The Win32 equivalents (`CreateThread`, critical sections, SRW locks, condition variables,
//! semaphores and events, waits on their handles) map onto the same scheduler; see `win32.rs`.
#![allow(unsafe_code)]

#[cfg(not(panic = "unwind"))]
compile_error!("native interpreter worker cancellation requires Rust panic=unwind");

mod ops;
mod posix_sync;
mod pthread;
mod rwlocks;
mod sched;
mod shared;
#[cfg(test)]
pub(super) mod slot_tests;
mod win32;
mod worker;

pub use self::sched::DEADLOCK_GRACE;
pub(super) use self::sched::Shared;
use self::sched::{Block, GThread, Worker};
pub(super) use self::win32::handles as win32_handles;
#[cfg(windows)]
pub(super) use self::win32::release_own_windows;
use super::{Interp, Program, Res, Trap, TrapKind, Ty};

#[cfg(test)]
mod pthread_name_tests {
    use super::*;
    use crate::interp::thread_calls::ThreadCall;

    #[test]
    fn invalid_pthread_name_handles_never_fall_through_to_native() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        for (symbol, args) in [
            ("pthread_setname_np", vec![0, 0]),
            ("pthread_getname_np", vec![0, 0, 16]),
            ("pthread_getname_np", vec![u64::MAX, 0, 16]),
        ] {
            let result = interp
                .thread_foreign(
                    &Program::default(),
                    symbol,
                    ThreadCall::from_name(symbol),
                    &args,
                )
                .expect("scheduler-owned pthread naming must be intercepted");

            assert!(result.is_err(), "invalid identity must not report success");
        }
    }

    #[test]
    fn inline_pthread_names_report_unsupported_without_native_fallback() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        for (symbol, args) in [
            ("pthread_setname_np", vec![1, 0]),
            ("pthread_setname_np", vec![0]),
            ("pthread_getname_np", vec![1, 0, 16]),
        ] {
            let error = interp
                .inline_thread_foreign(
                    &Program::default(),
                    ThreadCall::from_name(symbol).unwrap(),
                    &args,
                )
                .expect("inline scheduler must own naming dispatch")
                .expect_err("no OS pthread exists in the inline scheduler");

            assert!(error.message.contains("unsupported"), "{error:?}");
        }
    }

    #[test]
    fn wrong_signature_and_cross_target_names_are_explicit_errors() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        for symbol in ["pthread_setname_np", "pthread_getname_np"] {
            assert!(
                interp
                    .thread_foreign(
                        &Program::default(),
                        symbol,
                        ThreadCall::from_name(symbol),
                        &[]
                    )
                    .unwrap()
                    .is_err()
            );
            let program = Program {
                cross_target: true,
                ..Program::default()
            };
            let error = interp
                .thread_foreign(&program, symbol, ThreadCall::from_name(symbol), &[1, 0, 16])
                .unwrap()
                .unwrap_err();

            assert!(error.message.contains("cross-target"));
        }
    }

    #[test]
    fn finished_or_identityless_slots_cannot_be_named() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());
        let shared = interp.shared();
        let mut thread = GThread::new(false, None);

        thread.finished = true;
        shared.lock().add(thread);
        shared.lock().add(GThread::new(false, None));

        for handle in [2, 3] {
            assert!(
                interp
                    .thread_foreign(
                        &Program::default(),
                        "pthread_getname_np",
                        ThreadCall::from_name("pthread_getname_np"),
                        &[handle, 0, 64]
                    )
                    .unwrap()
                    .is_err()
            );
        }
    }

    #[test]
    fn unrelated_foreigns_keep_their_existing_route() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());

        assert!(
            interp
                .thread_foreign(
                    &Program::default(),
                    "unrelated_symbol",
                    ThreadCall::from_name("unrelated_symbol"),
                    &[]
                )
                .is_none()
        );
        assert!(ThreadCall::from_name("unrelated_symbol").is_none());
    }
}

#[cfg(test)]
mod worker_lifetime_tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    #[cfg(windows)]
    use super::sched::CANCELLED_EXIT_CODE;
    use super::*;
    use crate::interp::{Host, ir, native};
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    #[test]
    fn compiler_keeps_its_owned_state_alive_through_interpreter_teardown() {
        struct LifetimeHost {
            source: std::sync::Weak<str>,
            alive: Arc<AtomicBool>,
        }

        impl Host for LifetimeHost {
            fn write(&mut self, _: &[u8], _: bool) {
                panic!("teardown-only observer must not execute");
            }

            fn stand_in(&mut self, _: &str) -> Option<crate::interp::StandIn> {
                None
            }

            fn foreign(
                &mut self,
                _: crate::interp::ForeignCall<'_>,
                _: &[u64],
                _: &ir::Sig,
            ) -> Option<Result<Vec<u64>, String>> {
                panic!("teardown-only observer must not execute");
            }

            fn native_linking(&self) -> bool {
                panic!("teardown-only observer must not execute");
            }
        }

        impl Drop for LifetimeHost {
            fn drop(&mut self) {
                self.alive
                    .store(self.source.upgrade().is_some(), Ordering::Relaxed);
            }
        }

        let mut compiler = Compiler::new(Options::host(), Arc::new(VirtualFs::default()));
        let source: Arc<str> = "main :: () {}".into();
        let weak = Arc::downgrade(&source);

        compiler.src.sources.add("lifetime-order.jai", source);
        let alive = Arc::new(AtomicBool::new(false));

        compiler.ct.interp.set_host(Box::new(LifetimeHost {
            source: weak,
            alive: alive.clone(),
        }));
        drop(compiler);
        assert!(
            alive.load(Ordering::Relaxed),
            "compiler state must outlive interpreter shutdown and worker joins"
        );
    }

    fn cancelled_worker_is_reaped(suspended: bool) {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));
        let source = format!(
            r"
CreateThread :: (security:*void, stack:u64, entry:*void, argument:*void, flags:u32, id:*u32)->u64 #foreign;
Sleep :: (milliseconds:u32) #foreign;
worker :: (argument:*void)->u32 #c_call {{ Sleep(0xffff_ffff); return 17; }}
#run {{ CreateThread(null,0,cast(*void)worker,null,{},null); Sleep(5); }}
",
            if suspended {
                4
            } else {
                0
            }
        );

        compiler
            .compile_sources(&[ProgramSource::String(source)])
            .unwrap();
        let shared = compiler.ct.interp.native.shared.as_ref().unwrap().clone();

        assert!(
            Arc::strong_count(&shared) > 1,
            "worker must exist before teardown"
        );
        #[cfg(windows)]
        let alias = shared.lock().threads[1]
            .native_handle
            .as_ref()
            .unwrap()
            .try_clone()
            .unwrap();

        drop(compiler);
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            assert_eq!(
                win32::native_exit_code(alias.as_raw_handle() as u64)
                    .unwrap()
                    .1,
                CANCELLED_EXIT_CODE
            );
        }
        assert_eq!(
            Arc::strong_count(&shared),
            1,
            "teardown must join workers, not park them with their shared state"
        );
    }

    #[test]
    fn shutdown_releases_a_callback_lease_waiting_for_the_baton() {
        // No interpreter dereference occurs: root slot retains the baton throughout.
        let shared = Shared::new(0, 8);
        let callback_shared = shared.clone();
        let join = std::thread::spawn(move || {
            native::Gate::run(&*callback_shared, 0, &mut |_| {
                panic!("cancelled callback must not execute")
            })
        });
        let deadline = Instant::now() + Duration::from_secs(2);

        while !shared.lock().threads.iter().any(|thread| thread.adopted) {
            if Instant::now() >= deadline {
                shared.close();
                assert!(join.join().expect("callback must stop normally").is_err());
                panic!("callback must request its lease");
            }

            std::thread::yield_now();
        }

        shared.close();
        assert!(join.join().unwrap().is_err());
        assert!(
            shared
                .lock()
                .threads
                .iter()
                .filter(|thread| thread.adopted)
                .all(|thread| thread.finished)
        );
        assert_eq!(Arc::strong_count(&shared), 1);
    }

    #[test]
    fn teardown_reaps_a_worker_returning_from_a_finite_native_call() {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));
        let (foreign, call) = if cfg!(windows) {
            (
                "pause :: (milliseconds:u32,alertable:s32)->u32 #foreign \"SleepEx\";",
                "pause(50,0);",
            )
        } else {
            (
                "pause :: (fds:*void,count:u64,timeout:s32)->s32 #foreign \"poll\";",
                "pause(null,0,50);",
            )
        };
        let source = format!(
            r"
CreateThread :: (security:*void, stack:u64, entry:*void, argument:*void, flags:u32, id:*u32)->u64 #foreign;
Sleep :: (milliseconds:u32) #foreign;
{foreign}
worker :: (argument:*void)->u32 #c_call {{ {call} return 17; }}
#run {{ CreateThread(null,0,cast(*void)worker,null,0,null); Sleep(5); }}
"
        );

        compiler
            .compile_sources(&[ProgramSource::String(source)])
            .unwrap();
        let shared = compiler.ct.interp.native.shared.as_ref().unwrap().clone();

        drop(compiler);
        assert_eq!(
            Arc::strong_count(&shared),
            1,
            "native call must return, cancel safely and join"
        );
    }

    #[test]
    fn teardown_reaps_a_never_started_suspended_worker() {
        cancelled_worker_is_reaped(true);
    }

    #[test]
    fn teardown_reaps_a_worker_blocked_in_interpreted_sleep() {
        cancelled_worker_is_reaped(false);
    }

    #[cfg(unix)]
    fn compile_run(body: &str) -> Compiler {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));
        let source = format!(
            r"
pthread_mutex_init :: (mutex: *void, attr: *void) -> s32 #foreign;
pthread_mutex_lock :: (mutex: *void) -> s32 #foreign;
pthread_create :: (thread: *u64, attr: *void, start: *void, argument: *void) -> s32 #foreign;
pthread_join :: (thread: u64, result: *void) -> s32 #foreign;
getpid :: () -> s32 #foreign;
worker :: (argument: *void) -> *void #c_call {{ return null; }}
#run {{ {body} }}
"
        );

        compiler
            .compile_sources(&[ProgramSource::String(source)])
            .unwrap();
        compiler
    }

    #[cfg(unix)]
    #[test]
    fn a_lock_and_a_thunk_handed_to_c_keep_the_loop_that_does_not_watch_blocks() {
        let compiler = compile_run(
            "callback := cast(*void) worker; mutex: [64] u8; pthread_mutex_init(*mutex, null); pthread_mutex_lock(*mutex); getpid();",
        );

        assert!(
            compiler.ct.interp.native.shared.is_some(),
            "the lock made the scheduler"
        );
        assert!(!compiler.ct.interp.multi);
    }

    #[cfg(unix)]
    #[test]
    fn making_a_thread_watches_blocks() {
        let compiler = compile_run(
            "thread: u64; pthread_create(*thread, null, cast(*void) worker, null); pthread_join(thread, null);",
        );

        assert!(compiler.ct.interp.multi);
    }

    #[test]
    fn the_interpreter_reads_the_flag_its_scheduler_raises() {
        let mut interp = Interp::native(crate::layout::DataLayout::host());
        let shared = interp.shared();

        assert!(Arc::ptr_eq(&interp.baton_wanted, &shared.wanted));
    }
}
