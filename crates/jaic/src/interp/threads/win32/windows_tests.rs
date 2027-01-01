use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::{DuplicateHandle, HANDLE, WAIT_FAILED};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetThreadId, THREAD_SUSPEND_RESUME,
};

use super::*;
use crate::interp::native;
use crate::interp::thread_calls::Win32Call;
use crate::interp::threads::Ty;
use crate::interp::windows_types::WinError;

#[test]
fn emulated_errors_survive_the_next_native_foreign_call() {
    let mut interp = Interp::native(crate::layout::DataLayout::host());
    let sig = crate::ir::Sig {
        params: vec![],
        returns: vec![Ty::I32],
        conv: crate::ir::Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };

    // Seed the FFI cache with an unrelated error, as an earlier successful call can leave.
    native::set_last_error(1234);
    let result = interp
        .win32_sync_foreign(Win32Call::CreateSemaphoreWide.read(&[0, 0, 0, 0]))
        .unwrap()
        .unwrap();

    assert_eq!(result, vec![0]);
    // Interpreter work can clobber the OS slot before GetLastError is reached.
    // SAFETY: SetLastError only writes this thread's error slot.
    unsafe { SetLastError(5678) };
    let result = native::call(GetLastError as *const () as u64, &[], &sig).unwrap();

    assert_eq!(
        result.first(),
        Some(&u64::from(WinError::INVALID_PARAMETER.0))
    );
}

#[test]
fn sdk_thread_entrypoints_resolve_at_runtime() {
    for symbol in ["SetThreadDescription", "GetThreadDescription"] {
        // Resolve from the documented original DLL as well as the modern SDK facade.
        // No static import of either description API is introduced by this test.
        for library in ["kernelbase", "kernel32"] {
            let module = native::Library::open(library, true, "").expect("system DLL must load");

            assert!(
                native::lookup(Some(&module), symbol).is_some(),
                "{library}!{symbol}"
            );
        }
    }
}

#[test]
fn suspend_only_aliases_are_identified_without_query_rights() {
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let worker = OwnedHandle::from(std::thread::spawn(move || {
        // Closing the channel stops this real OS worker, including assertion unwind.
        for () in wait {}
    }));
    let raw = worker.as_raw_handle();
    let mut alias: HANDLE = std::ptr::null_mut();
    // SAFETY: GetCurrentProcess has no preconditions and returns this process's pseudo handle.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: `raw` is owned by `worker` and `alias` is local; only suspend rights are asked.
    let duplicated = unsafe {
        DuplicateHandle(
            process,
            raw,
            process,
            &raw mut alias,
            THREAD_SUSPEND_RESUME,
            0,
            0,
        )
    };

    assert_ne!(duplicated, 0);
    // SAFETY: DuplicateHandle transferred one native thread handle to alias.
    let alias = unsafe { OwnedHandle::from_raw_handle(alias) };
    let mut interp = Interp::native(crate::layout::DataLayout::host());
    let stop_worker = done; // Drop before interp on a failed assertion; join cannot hang.
    let shared = interp.shared();
    let mut thread = GThread::new(false, None);

    // SAFETY: the full-rights private handle supports GetThreadId.
    thread.native_id = unsafe { GetThreadId(raw) };
    thread.worker = Some(worker);
    shared.lock().add(thread);
    let alias_raw = alias.as_raw_handle() as u64;

    // SAFETY: SetLastError/GetLastError operate on this OS thread only.
    unsafe { SetLastError(1234) };
    assert!(interp.is_unmanaged_thread_alias(alias_raw));
    // SAFETY: as above, this thread's last-error value.
    let last_error = unsafe { GetLastError() };

    assert_eq!(last_error, 1234);
    drop(alias);
    // SAFETY: as above.
    unsafe { SetLastError(5678) };
    assert!(!interp.is_unmanaged_thread_alias(alias_raw));
    // SAFETY: as above.
    let last_error = unsafe { GetLastError() };

    assert_eq!(last_error, 5678);
    drop(stop_worker);
    drop(interp);
}

#[test]
fn interpreter_teardown_closes_its_owned_thread_handle() {
    let mut interp = Interp::native(crate::layout::DataLayout::host());
    let shared = interp.shared();
    let handle = OwnedHandle::from(std::thread::spawn(|| {}));
    let raw = handle.as_raw_handle();

    shared.lock().threads[0].native_handle = Some(handle);
    // SAFETY: raw borrows the live OwnedHandle stored in shared state.
    assert_eq!(unsafe { WaitForSingleObject(raw, 5000) }, WAIT_OBJECT_0);
    let protect = HANDLE_FLAG_PROTECT_FROM_CLOSE;
    // SAFETY: the same live handle supports the standard protection flag.
    let protected = unsafe { SetHandleInformation(raw, protect, protect) };

    assert_ne!(protected, 0);
    drop(interp);
    // Keep shared alive: cleanup cannot rely on Shared::drop, because a parked
    // scheduler thread or a native callback may still own an Arc to it.
    assert!(shared.lock().threads[0].native_handle.is_none());
    // SAFETY: WaitForSingleObject accepts invalid handles and reports WAIT_FAILED.
    assert_eq!(unsafe { WaitForSingleObject(raw, 0) }, WAIT_FAILED);
}

#[test]
fn joining_an_ended_worker_handle_returns() {
    let worker = OwnedHandle::from(std::thread::spawn(|| {}));

    join_worker(worker);
}

#[test]
fn a_worker_handle_tells_whether_its_thread_has_ended() {
    let (end, ended) = std::sync::mpsc::channel::<()>();
    let worker = OwnedHandle::from(std::thread::spawn(move || {
        // Returns when the test drops its end.
        let _ = ended.recv();
    }));

    assert!(!worker_ended(&worker));
    drop(end);
    // SAFETY: the test owns the live thread handle.
    let waited = unsafe { WaitForSingleObject(worker.as_raw_handle(), INFINITE) };

    assert_eq!(waited, WAIT_OBJECT_0);
    assert!(worker_ended(&worker));
}

#[test]
fn joining_a_running_worker_handle_waits_for_it() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let done = std::sync::Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let worker = OwnedHandle::from(std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(50));
        flag.store(true, Ordering::SeqCst);
    }));

    join_worker(worker);
    assert!(
        done.load(Ordering::SeqCst),
        "join returned before the thread ended"
    );
}

#[test]
fn releasing_a_protected_thread_handle_closes_it() {
    let handle = OwnedHandle::from(std::thread::spawn(|| {}));
    let raw = handle.as_raw_handle();

    // SAFETY: raw borrows the live OwnedHandle; waiting and protecting need no other state.
    assert_eq!(unsafe { WaitForSingleObject(raw, 5000) }, WAIT_OBJECT_0);
    let protect = HANDLE_FLAG_PROTECT_FROM_CLOSE;
    // SAFETY: as above; protect-from-close would make a plain drop fail.
    let protected = unsafe { SetHandleInformation(raw, protect, protect) };

    assert_ne!(protected, 0);
    release_thread_handle(handle);
    // SAFETY: WaitForSingleObject accepts invalid handles and reports WAIT_FAILED.
    assert_eq!(unsafe { WaitForSingleObject(raw, 0) }, WAIT_FAILED);
}
