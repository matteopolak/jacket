#import "Basic";
#import "Thread";

// Blocks until every piece of work added to `group` has been run by a worker, or until `timeout_milliseconds` have passed.
//
// A negative timeout waits as long as it takes. Returns `false` on a timeout. The group must be started and have a live worker, or only the timeout ends the wait. What was run is then ready for `get_completed_work`, and more work can be added afterwards.
wait_until_idle :: (group: *Thread_Group, timeout_milliseconds: s32 = -1) -> bool {
    assert(group.initted, "wait_until_idle needs a group that has been set up and not shut down");

    start := now_milliseconds();

    lock(*group.idle_mutex);
    defer unlock(*group.idle_mutex);

    while true {
        _, outstanding := compare_and_swap(*group.outstanding, cast(s64) 0, cast(s64) 0);
        if outstanding == 0 return true;

        if timeout_milliseconds < 0 {
            wait(*group.idle_changed, *group.idle_mutex);
            continue;
        }

        remaining := timeout_milliseconds - (now_milliseconds() - start);
        if remaining <= 0 return false;

        cvariable_wait(*group.idle_changed.condition_variable, *group.idle_mutex.csection, cast(s32) min(remaining, cast(s64) 0x7fffffff));
    }

    return false;
}

#scope_file

now_milliseconds :: () -> s64 {
    milliseconds := to_milliseconds(current_time_monotonic());
    return milliseconds;
}
