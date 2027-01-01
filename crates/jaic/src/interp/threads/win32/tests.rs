use super::*;
use crate::interp::thread_calls::Win32Call;
use crate::interp::windows_types::Handle;

#[test]
fn waiting_on_a_closed_scheduler_handle_fails_instead_of_reaching_native() {
    let mut interp = Interp::native(crate::layout::DataLayout::host());
    let program = Program::default();
    let closed = interp.new_object(Object::Semaphore {
        count: 0,
        max: 1,
    });
    let live = interp.new_object(Object::Semaphore {
        count: 1,
        max: 1,
    });
    let result = interp.win32_foreign(&program, Win32Call::CloseHandle, &[closed.0]);

    assert_eq!(result.unwrap().unwrap(), vec![1]);

    for symbol in ["WaitForSingleObject", "WaitForSingleObjectEx"] {
        let call = Win32Call::from_name(symbol).unwrap();
        let result = interp.win32_foreign(&program, call, &[closed.0, INFINITE.into(), 0]);

        assert_eq!(
            result
                .expect("a closed scheduler handle is not a native one")
                .unwrap(),
            vec![WAIT_FAILED],
            "{symbol}"
        );
    }

    // Live handles are unaffected.
    let result = interp.win32_foreign(&program, Win32Call::Wait, &[live.0, 0]);

    assert_eq!(result.unwrap().unwrap(), vec![WAIT_OBJECT_0]);
}

#[test]
fn closing_a_closed_scheduler_handle_fails_instead_of_reaching_native() {
    let mut interp = Interp::native(crate::layout::DataLayout::host());
    let program = Program::default();
    let handle = interp.new_object(Object::Semaphore {
        count: 0,
        max: 1,
    });
    let result = interp.win32_foreign(&program, Win32Call::CloseHandle, &[handle.0]);

    assert_eq!(result.unwrap().unwrap(), vec![1]);
    let result = interp.win32_foreign(&program, Win32Call::CloseHandle, &[handle.0]);

    assert_eq!(
        result
            .expect("a closed scheduler handle is not a native one")
            .unwrap(),
        vec![0]
    );
}

#[test]
fn managed_thread_lookup_accepts_native_handle_range_without_events() {
    let mut interp = Interp::native(crate::layout::DataLayout::host());

    // Registry-only test: no OS call or ownership of this numeric fixture handle.
    interp.new_object_at(Handle(4), Object::Thread(0));
    assert!(
        interp.owns(Handle(4)),
        "real thread handles must not depend on event creation"
    );
    interp.with_sched(|s| {
        s.objects.remove(Handle(4));
    });
    assert!(!interp.owns(Handle(4)));
}
