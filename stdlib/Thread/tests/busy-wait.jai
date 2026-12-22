// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Ours: preemption of native threads under `jaic -interp`
// Threads that wait in loops without a call still let each other run.
#import "Basic";
#import "Thread";

turn: s64;

other :: (thread: *Thread) -> s64 {
    for 1..3 {
        while atomic_read(*turn) != it * 2 - 1 {}
        atomic_swap(*turn, it * 2);
    }

    return 0;
}

main :: () {
    thread: Thread;

    assert(thread_init(*thread, other));
    thread_start(*thread);

    for 1..3 {
        atomic_swap(*turn, it * 2 - 1);
        while atomic_read(*turn) != it * 2 {}
    }

    while !thread_is_done(*thread) {}

    thread_deinit(*thread);
    print("ok\n");
}

//= stdout
//| ok
