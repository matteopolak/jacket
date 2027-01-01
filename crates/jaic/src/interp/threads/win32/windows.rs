//! The Win32 calls behind the scheduler's emulation, on a Windows host: real kernel threads and
//! events, and the calling thread's last error.
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::sync::Arc;

use windows_sys::Win32::Foundation::{
    CloseHandle, CompareObjectHandles, DUPLICATE_SAME_ACCESS, DuplicateHandle, GetLastError,
    HANDLE, HANDLE_FLAG_PROTECT_FROM_CLOSE, HWND, LPARAM, SetHandleInformation, SetLastError,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetCurrentThreadId, GetExitCodeThread, INFINITE, ResetEvent,
    SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, EnumChildWindows, EnumThreadWindows, GWLP_WNDPROC, SetWindowLongPtrW,
};

use super::super::sched::NATIVE_STACK;
use super::super::worker::{join_ended_worker, run_worker};
use super::super::{GThread, Interp, Res, Shared, Worker};
use super::Object;
use crate::interp::ir::FuncId;
use crate::interp::windows_types::{Handle, WinError};

// The C runtime's thread start, which `windows-sys` does not declare. These symbols belong to
// the same CRT that Rust std selects (crt-static or dynamic); an explicit ucrt import library
// would mix the DLL UCRT with a /MT static Rust/LLVM build.
unsafe extern "C" {
    fn _beginthreadex(
        security: *mut std::ffi::c_void,
        stack: u32,
        entry: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        argument: *mut std::ffi::c_void,
        flags: u32,
        id: *mut u32,
    ) -> usize;

    fn _get_doserrno(error: *mut u32) -> i32;
}

/// A thread handle the scheduler has made is a kernel handle, whose thread has ended only once
/// its CRT entry has returned too, after the Jai procedure woke its waiters: a wait polls it.
pub(super) const POLLS_THREAD_EXIT: bool = true;

/// The calling thread's id: each scheduler thread is a real OS thread.
pub(in crate::interp::threads) fn native_thread_id(_scheduler_id: usize) -> u32 {
    // SAFETY: GetCurrentThreadId has no preconditions.
    unsafe { GetCurrentThreadId() }
}

/// The calling thread's last error.
fn last_error() -> WinError {
    // SAFETY: GetLastError reads the calling thread's error slot.
    unsafe { WinError(GetLastError()) }
}

/// Publish errors from scheduler-emulated calls to both the OS and the native FFI's saved slot.
pub(super) fn set_last_error(code: WinError) {
    crate::interp::native::set_last_error(code.0);
}

/// Give the windows the calling thread owns to Windows' default handling.
///
/// A program that returns from `main` with a window open leaves it to Windows, which sends the
/// thread's windows their closing messages when the thread ends. Their procedures are
/// interpreted ones, and by then the interpreter is gone, so the call would fail. The program
/// is finished and its handlers cannot run any more, so the windows are handed to
/// `DefWindowProcW` (as when a native program exits without closing them).
pub(in crate::interp) fn release_own_windows() {
    unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> i32 {
        // SAFETY: `windows` is the address of the vector `release_own_windows` passes below,
        // which nothing else borrows during the enumeration.
        let windows = unsafe { &mut *(windows as *mut Vec<HWND>) };

        windows.push(window);
        1
    }

    let mut windows: Vec<HWND> = Vec::new();
    let list = (&raw mut windows) as LPARAM;

    // SAFETY: `collect` only pushes onto the vector, which outlives the enumeration.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(collect), list) };

    for top in windows.clone() {
        // SAFETY: as above; a stale handle only makes the enumeration fail.
        unsafe { EnumChildWindows(top, Some(collect), list) };
    }

    for window in windows {
        // SAFETY: a stale handle or a window of another thread only makes the call fail.
        unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, DefWindowProcW as *const () as isize) };
    }
}

struct WorkerStart {
    shared: Arc<Shared>,
    program: usize,
    id: usize,
    func: FuncId,
    argument: u64,
}

unsafe extern "system" fn worker_entry(argument: *mut std::ffi::c_void) -> u32 {
    // SAFETY: spawn_worker transfers one Box to the successful CRT entry.
    let start = unsafe { Box::from_raw(argument.cast::<WorkerStart>()) };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_worker(
            &start.shared,
            start.program,
            start.id,
            start.func,
            start.argument,
        )
    }));

    if let Ok(value) = result {
        value as u32
    } else {
        eprintln!("error: unexpected Rust panic in interpreter thread entry");
        std::process::abort();
    }
}

/// Start the OS thread of Jai thread `id` through the CRT, which releases its thread-local
/// resources when the thread returns.
pub(in crate::interp::threads) fn spawn_worker(
    shared: Arc<Shared>,
    program: usize,
    id: usize,
    func: FuncId,
    argument: u64,
) -> std::io::Result<Worker> {
    const STACK_SIZE_PARAM_IS_A_RESERVATION: u32 = 0x10000;
    let scheduler = shared.clone();
    let start = Box::new(WorkerStart {
        shared,
        program,
        id,
        func,
        argument,
    });
    let argument = Box::into_raw(start).cast();
    let mut native_id = 0;
    // SAFETY: the boxed entry context outlives startup and `worker_entry` has the system ABI
    // and returns a DWORD, as `_beginthreadex` requires.
    let handle = unsafe {
        _beginthreadex(
            std::ptr::null_mut(),
            NATIVE_STACK.0 as u32,
            worker_entry,
            argument,
            STACK_SIZE_PARAM_IS_A_RESERVATION,
            &raw mut native_id,
        )
    };

    if handle == 0 {
        let mut error = 0;
        // Capture the CRT error before cleanup can change native error state.
        // SAFETY: _get_doserrno writes one unsigned long into our local.
        let status = unsafe { _get_doserrno(&raw mut error) };

        // SAFETY: the thread was not created, so its context remains solely owned here.
        drop(unsafe { Box::from_raw(argument.cast::<WorkerStart>()) });

        return Err(if status == 0 && error != 0 {
            std::io::Error::from_raw_os_error(error as i32)
        } else {
            std::io::Error::other("CRT could not create an interpreter thread")
        });
    }

    scheduler.lock().threads[id].native_id = native_id;
    scheduler.cv.notify_all();
    // SAFETY: _beginthreadex returns an owned kernel thread handle on success.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle as HANDLE) })
}

/// Report a failed thread start through the calling thread's last error.
pub(in crate::interp::threads) fn creation_error(error: &std::io::Error) {
    if let Some(error) = error.raw_os_error() {
        set_last_error(WinError(error as u32));
    }
}

/// Wait for the OS thread to end.
pub(in crate::interp::threads) fn join_worker(worker: Worker) {
    // SAFETY: the private handle cannot be closed or protected by interpreted callers.
    let result = unsafe { WaitForSingleObject(worker.as_raw_handle(), INFINITE) };

    if result != WAIT_OBJECT_0 {
        eprintln!("error: cannot join interpreter OS thread (wait result {result})");
        std::process::abort();
    }
}

/// Whether the OS thread has ended, without waiting for it.
pub(in crate::interp::threads) fn worker_ended(worker: &Worker) -> bool {
    // SAFETY: the borrow keeps the private thread handle open for the call.
    unsafe { WaitForSingleObject(worker.as_raw_handle(), 0) == WAIT_OBJECT_0 }
}

/// `GetExitCodeThread` on a kernel thread handle: the call's result and the code, or its error.
pub(in crate::interp::threads) fn native_exit_code(handle: u64) -> Result<(u64, u32), WinError> {
    let mut code = 0;
    // SAFETY: Windows validates the handle and writes to one local DWORD.
    let success = unsafe { GetExitCodeThread(handle as HANDLE, &raw mut code) };

    if success != 0 {
        Ok((success as u32 as u64, code))
    } else {
        Err(last_error())
    }
}

/// Whether the thread has ended: its Jai procedure has returned and so has its OS thread.
pub(super) fn thread_signaled(thread: &GThread) -> bool {
    thread.finished && thread.worker.as_ref().is_some_and(worker_ended)
}

/// Close the thread handle the interpreter owned, even if the program protected it.
pub(in crate::interp::threads) fn release_thread_handle(handle: OwnedHandle) {
    // Interpreter teardown ends the private ownership scope. A caller's native protection
    // flag must not leak the owned kernel reference after all interpreted code has stopped.
    // Explicit user CloseHandle instead preserves that flag and reports native failure.
    // SAFETY: handle is a live kernel thread reference exclusively owned by this slot.
    let cleared =
        unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_PROTECT_FROM_CLOSE, 0) };

    if cleared == 0 {
        eprintln!(
            "warning: could not clear interpreter-owned thread handle protection at teardown"
        );
    }

    drop(handle);
}

/// A kernel event, or 0 where none could be made.
pub(super) fn real_event_new(manual: bool, set: bool) -> u64 {
    // SAFETY: CreateEventW with no attributes or name has no preconditions.
    unsafe {
        CreateEventW(
            std::ptr::null(),
            manual.into(),
            set.into(),
            std::ptr::null(),
        ) as u64
    }
}

/// Another kernel handle to the event `handle` (0: none), or 0 when none can be made.
pub(super) fn real_event_duplicate(handle: u64) -> u64 {
    if handle == 0 {
        return 0;
    }

    let mut copy: HANDLE = std::ptr::null_mut();

    // SAFETY: the handle is an event this module made and has not closed, and `copy` receives the
    // new one, which the program owns until it closes it.
    unsafe {
        let process = GetCurrentProcess();

        DuplicateHandle(
            process,
            handle as HANDLE,
            process,
            &raw mut copy,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        );
    }

    copy as u64
}

/// Sets (`true`) or resets (`false`) the kernel event.
pub(super) fn real_event_call(handle: u64, set: bool) {
    // SAFETY: the handle is an event this module made and has not closed.
    unsafe {
        if set {
            SetEvent(handle as HANDLE);
        } else {
            ResetEvent(handle as HANDLE);
        }
    }
}

pub(super) fn real_event_close(handle: u64) {
    // SAFETY: the handle is an event this module made; the program has just closed it.
    unsafe { CloseHandle(handle as HANDLE) };
}

/// Whether the kernel event is signaled (an auto-reset one is consumed).
pub(super) fn real_event_signaled(handle: u64) -> bool {
    // SAFETY: the handle is an event this module made and has not closed.
    unsafe { WaitForSingleObject(handle as HANDLE, 0) == WAIT_OBJECT_0 }
}

impl Interp {
    /// What the program's `GetLastError` answers next.
    #[expect(
        clippy::unused_self,
        reason = "the same method as on the other hosts, where the interpreter keeps the code"
    )]
    pub(super) fn set_last_error(&mut self, code: WinError) {
        set_last_error(code);
    }

    /// `SuspendThread` and `ResumeThread` on a handle the scheduler does not own: a duplicate of
    /// one of its threads' handles would act on the OS thread behind the scheduler's back.
    pub(super) fn suspend_unowned(&self, handle: u64) -> Option<Res<Vec<u64>>> {
        self.is_unmanaged_thread_alias(handle).then(|| {
            self.trap("suspending or resuming an unmanaged duplicate of an interpreted thread handle is unsupported; use its scheduler-managed handle")
        })
    }

    /// `GetExitCodeThread(handle, code out)` on a handle the scheduler owns: the kernel knows
    /// the code (the CRT entry returns the Jai procedure's result).
    pub(super) fn thread_exit_code(&mut self, handle: u64, out: u64) -> Option<Res<Vec<u64>>> {
        let is_thread =
            self.with_sched(|s| matches!(s.objects.get(Handle(handle)), Some(Object::Thread(_))));

        if !is_thread {
            return None;
        }

        match native_exit_code(handle) {
            Ok((success, code)) => {
                if let Err(trap) = self.put(out, &code.to_le_bytes()) {
                    return Some(Err(trap));
                }

                Some(Ok(vec![success]))
            }
            Err(error) => {
                set_last_error(error);
                Some(Ok(vec![0]))
            }
        }
    }

    /// `CloseHandle` on a thread handle the scheduler owns, which is the kernel handle of the
    /// thread: closed for real, so a failure (a protected handle) is the kernel's. `None`: not a
    /// thread.
    pub(super) fn close_thread_handle(&mut self, handle: u64) -> Option<Res<Vec<u64>>> {
        let id = self.with_sched(|s| match s.objects.get(Handle(handle)) {
            Some(&Object::Thread(id)) => Some(id),
            _ => None,
        })?;
        let owned = self
            .with_sched(|s| s.threads[id].native_handle.take())
            .expect("registered kernel thread owns its handle");
        let raw = owned.into_raw_handle();
        // SAFETY: raw was just transferred from the owned kernel thread handle.
        let success = unsafe { CloseHandle(raw) };

        if success == 0 {
            // Capture the error before locking.
            let error = last_error();
            // A native protect-from-close flag can make closing fail. Preserve
            // ownership, scheduler identity and the OS error in that case.
            // SAFETY: failed CloseHandle leaves raw live and solely owned here.
            let owned = unsafe { OwnedHandle::from_raw_handle(raw) };

            self.with_sched(|s| s.threads[id].native_handle = Some(owned));
            set_last_error(error);
        } else {
            let worker = self.with_sched(|s| {
                s.objects.remove(Handle(handle));
                s.release_handle(id)
            });

            join_ended_worker(worker);
        }

        Some(Ok(vec![success as u64]))
    }

    /// The handle a new thread is known by: its kernel handle, so native naming and query
    /// calls work on it unchanged.
    pub(super) fn thread_object(&mut self, id: usize) -> u64 {
        let handle = self.with_sched(|s| {
            s.threads[id]
                .native_handle
                .as_ref()
                .expect("successful OS spawn owns its handle")
                .as_raw_handle() as u64
        });

        self.new_object_at(Handle(handle), Object::Thread(id)).0
    }

    /// Whether `handle` is another handle to one of the scheduler's running threads.
    fn is_unmanaged_thread_alias(&self, handle: u64) -> bool {
        let Some(shared) = &self.native.shared else {
            return false;
        };
        let scheduler = shared.lock();
        // Preserve the foreign caller's error across the comparisons.
        let saved_error = last_error();
        let result = scheduler
            .threads
            .iter()
            .filter(|thread| !thread_signaled(thread))
            .filter_map(|thread| thread.worker.as_ref())
            .any(|worker| {
                // SAFETY: Windows validates `handle`; the mutex keeps the private handle live.
                // No query rights are required, including for suspend-only duplicates.
                unsafe { CompareObjectHandles(handle as HANDLE, worker.as_raw_handle()) != 0 }
            });

        // SAFETY: SetLastError writes the calling thread's error slot.
        unsafe { SetLastError(saved_error.0) };
        result
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
