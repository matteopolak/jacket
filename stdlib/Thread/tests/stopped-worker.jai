// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Ours: work queued to a worker that returns `.STOP` is run by a worker that is still going, also during `shutdown`.
#import "Basic";
#import "Atomics";
T :: #import "Thread";

JOBS :: 10;

run_count: s64;
gate: T.Semaphore;
entered: T.Semaphore;

stop_on_first :: (group: *T.Thread_Group, thread: *T.Thread, work: *void) -> T.Thread_Continue_Status {
    atomic_increment(*run_count);
    if (cast(*int) work).* != 0 return .CONTINUE;

    return .STOP;
}

gated_stop :: (group: *T.Thread_Group, thread: *T.Thread, work: *void) -> T.Thread_Continue_Status {
    atomic_increment(*run_count);
    if (cast(*int) work).* != 0 return .CONTINUE;

    T.signal(*entered);
    T.wait_for(*gate, -1);

    return .STOP;
}

main :: () {
    items: [JOBS] int;

    for *items it.* = it_index;

    group: T.Thread_Group;
    group.logging = false;
    T.init(*group, 2, stop_on_first);
    for *items T.add_work(*group, it);

    T.start(*group);
    completed := 0;

    for 0..499 {
        completed += T.get_completed_work(*group).count;
        if completed == JOBS break;
        sleep_milliseconds(10);
    }

    assert(completed == JOBS, "completed % of %", completed, JOBS);
    assert(T.shutdown(*group, 5000));

    // The other worker is told to shut down while the one that will stop still holds its queue.
    T.init(*gate);
    T.init(*entered);
    run_count = 0;

    second: T.Thread_Group;
    second.logging = false;
    T.init(*second, 2, gated_stop);
    for *items T.add_work(*second, it);

    T.start(*second);
    assert(T.wait_for(*entered, 5000) == .SUCCESS);
    assert(!T.shutdown(*second, 100));
    T.signal(*gate);
    assert(T.shutdown(*second, 5000));
    assert(run_count == JOBS, "ran % of %", run_count, JOBS);

    T.destroy(*gate);
    T.destroy(*entered);
    print("ok\n");
}

//= stdout
//| ok
