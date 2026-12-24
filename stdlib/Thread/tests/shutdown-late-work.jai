// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Ours: work queued just before `shutdown` is run, even when a worker had already looked at its queue.
#import "Basic";
T :: #import "Thread";

run_count: s64;

count_job :: (group: *T.Thread_Group, thread: *T.Thread, work: *void) -> T.Thread_Continue_Status {
    run_count += 1;

    return .CONTINUE;
}

main :: () {
    group: T.Thread_Group;
    group.logging = false;
    T.init(*group, 2, count_job, enable_work_stealing = true);

    // Only worker 0 steals, and holding worker 1's queue stops it between its own queue and the end of its scan.
    steals := group.worker_info[1].work_steal_indices.count;

    group.worker_info[1].work_steal_indices.count = 0;
    T.lock(*group.worker_info[1].available.mutex);

    T.start(*group);
    sleep_milliseconds(100);

    item: int;

    T.add_work(*group, *item);
    assert(!T.shutdown(*group, 0));

    T.unlock(*group.worker_info[1].available.mutex);
    assert(T.shutdown(*group));
    assert(run_count == 1, "ran % of 1", run_count);
    assert(steals == 1);
    print("ok\n");
}

//= stdout
//| ok
