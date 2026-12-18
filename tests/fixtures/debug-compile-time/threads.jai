#import "Basic";
Thread :: #import "Thread";

gate: Thread.Mutex;
progress := 0;

waiter :: (thread: *Thread.Thread) -> s64 {
    arrived = 1; Thread.lock(*gate);
    progress += 100;
    Thread.unlock(*gate);
    return 0;
}

worker :: (thread: *Thread.Thread) -> s64 {
    local := 7;
    progress += local;
    return 0;
}

run_threads :: () -> s64 {
    Thread.init(*gate);
    Thread.lock(*gate);

    a, b: Thread.Thread;

    Thread.thread_init(*a, waiter);
    Thread.thread_start(*a); for 1..5000 { if arrived break; sleep_milliseconds(1); } sleep_milliseconds(200); // the waiter is blocked on the gate before the worker runs
    Thread.thread_init(*b, worker);
    Thread.thread_start(*b);
    Thread.thread_is_done(*b, milliseconds = 5000);
    Thread.unlock(*gate);
    Thread.thread_is_done(*a, milliseconds = 5000);
    Thread.thread_deinit(*a);
    Thread.thread_deinit(*b);
    Thread.destroy(*gate);

    return progress;
}

TOTAL :: #run run_threads();

main :: () {
    print("%\n", TOTAL);
}

arrived := 0;
