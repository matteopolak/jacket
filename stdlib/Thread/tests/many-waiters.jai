// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Ours: every thread waiting in `thread_is_done` for the same thread is woken when it finishes.
#import "Basic";
#import "Atomics";
T :: #import "Thread";

WAITERS :: 3;

woken: s32;

wait_at_gate :: (thread: *T.Thread) -> s64 {
    T.wait_for(cast(*T.Semaphore) thread.data, -1);

    return 0;
}

wait_for_target :: (thread: *T.Thread) -> s64 {
    if T.thread_is_done(cast(*T.Thread) thread.data, 5000) atomic_add(*woken, 1);

    return 0;
}

main :: () {
    gate: T.Semaphore;

    T.init(*gate);

    target: T.Thread;

    assert(T.thread_init(*target, wait_at_gate));
    target.data = *gate;
    T.thread_start(*target);

    waiters: [WAITERS] T.Thread;

    for *waiters {
        assert(T.thread_init(it, wait_for_target));
        it.data = *target;
        T.thread_start(it);
    }

    // Lets the waiters block before the target ends.
    sleep_milliseconds(100);
    T.signal(*gate);

    for *waiters {
        assert(T.thread_is_done(it, -1));
        T.thread_deinit(it);
    }

    assert(woken == WAITERS, "woke % of %", woken, WAITERS);
    assert(T.thread_is_done(*target, -1));
    T.thread_deinit(*target);
    T.destroy(*gate);
    print("ok\n");
}

//= stdout
//| ok
