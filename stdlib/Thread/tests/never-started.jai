// Ours: a thread that was set up and never started is released without running its procedure, and can be set up again.
// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
#import "Basic";
T :: #import "Thread";

runs: s64;

count :: (thread: *T.Thread) -> s64 {
    runs += 1;

    return 0;
}

main :: () {
    thread: T.Thread;

    for 1..50 {
        assert(T.thread_init(*thread, count, name = "idle"));
        T.thread_deinit(*thread);
        assert(thread.index == 0);
    }

    assert(runs == 0);

    assert(T.thread_init(*thread, count));
    T.thread_start(*thread);
    assert(T.thread_is_done(*thread, -1));
    T.thread_deinit(*thread);
    assert(runs == 1);
    print("ok\n");
}

//= stdout
//| ok
