// Sets up `group` with `num_threads` worker threads that call `group_proc` for each piece of work. The workers are created
// but do not run until `start`.
//
// - enable_work_stealing: lets an idle worker take work queued for another.
// - temporary_storage_size: bytes of temporary storage for each worker. It is not reset between pieces of work; a
//   procedure that allocates there calls `reset_temporary_storage` itself.
// - group_name: used in log messages.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (group: *Thread_Group, num_threads: s32, group_proc: Thread_Group_Proc, enable_work_stealing := false, temporary_storage_size: s32 = 16384, group_name := "") {
    assert(!group.initted && num_threads > 0 && group_proc != null);
    if !group.allocator.proc group.allocator = context.allocator;

    push_allocator(group.allocator);
    group.proc = group_proc;
    group.name = group_name;
    if !group.time_proc group.time_proc = clock_seconds;

    records, base := NewArray(num_threads, Thread_Group.Worker_Info, alignment = cast(s32) max(cast(s64) CACHE_LINE_SIZE, align_of(Thread_Group.Worker_Info)));

    group.worker_info = records;
    group.worker_info_data_to_free = base;
    group.next_worker_index = 0;
    group.should_exit = false;
    group.outstanding = 0;
    init(*group.idle_mutex);
    init(*group.idle_changed);

    for *worker, i: group.worker_info {
        worker.group = group;
        worker.worker_index = cast(s32) i;
        init_work_list(*worker.available);
        init_work_list(*worker.completed);

        if enable_work_stealing && num_threads > 1 {
            indices, allocation := NewArray(num_threads - 1, s32);

            // Natural s32 alignment leaves this allocation's base unchanged.
            assert(indices.data == allocation);
            worker.work_steal_indices = indices;
            index: s64;

            for j: 0..num_threads - 1 if j != i {
                indices[index] = cast(s32) j;
                index += 1;
            }
        }

        worker.thread.worker_info = worker;
        created := prepare_thread(*worker.thread, group_worker, temporary_storage_size, null, "");

        #if OS == .WINDOWS {
            if !windows_thread_check(created, "worker thread creation failed") exit(1);
        } else if !created {
            sdk_ok(-1, "worker thread creation failed");
            // Keep running workers' storage alive until process teardown.
            c_abort();
        }

    }

    group.initted = true;
}

// Starts the workers of `group`. Work added before this waits in the queues. Calling it again does nothing.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:18], [@ivo-balbaert/the_way_to_jai, examples/31/31.3_thread_groups.jai:14], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:88]
start :: (group: *Thread_Group) {
    // Callers may start a group every round of work, or one that was never initialized (no workers).
    if !group.initted || group.started return;

    group.started = true;
    for *worker: group.worker_info thread_start(*worker.thread);
}

// Queues `work` for one of the group's workers; `group_proc` receives the same pointer. The work must stay valid until it
// comes back from `get_completed_work`. Send work to a group that has been set up and not shut down.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:22], [@ivo-balbaert/the_way_to_jai, examples/31/31.3_thread_groups.jai:16], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:112]
add_work :: (group: *Thread_Group, work: *void, logging_name := "") {
    assert(group.initted && !group.should_exit);
    _, index := compare_and_swap(*group.next_worker_index, cast(s32) 0, cast(s32) 0);

    while true {
        next := cast(s32) ((index + 1) % group.worker_info.count);
        changed, old := compare_and_swap(*group.next_worker_index, index, next);
        if changed break;
        index = old;
    }

    entry := cast(*Work_Entry) group.allocator.proc(.ALLOCATE, size_of(Work_Entry), 0, null, group.allocator.data);

    assert(entry != null);
    entry.* = .{};
    entry.work = work;
    entry.logging_name = logging_name;
    entry.issue_time = group.time_proc();
    add_outstanding(group, 1);
    selected, queued := queue_on_live_worker(group, entry, index);

    assert(queued, "no live worker remains");

    if group.logging {
        message := sprint("% queued %\n", group.name, logging_name);
        defer free(message);
        context.logger(message, context.logger_data, Log_Info.{});
    }

    if group.worker_info[0].work_steal_indices.count > 0
        for *worker, i: group.worker_info if i != selected signal(*worker.available.semaphore);
}

// The pointers of the work finished since the last call, in temporary storage. Empty when none has.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:25], [@davidcolson/photon, source/project.jai:308], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:118]
get_completed_work :: (group: *Thread_Group) -> [] *void {
    collected: [..] *void;

    defer array_free(collected);

    for *worker: group.worker_info {
        while true {
            entry := take_work(*worker.completed);
            if !entry break;
            array_add(*collected, entry.work);
            group.allocator.proc(.FREE, 0, size_of(Work_Entry), entry, group.allocator.data);
        }
    }

    if collected.count == 0 return .{};

    result: [] *void = .{ collected.count, cast(**void) talloc(collected.count * size_of(*void)) };

    assert(result.data != null);
    memcpy(result.data, collected.data, collected.count * size_of(*void));

    return result;
}

// Stops the workers after they finish what is queued and frees the group. Returns `false` if they did not all stop within
// `timeout_milliseconds` (-1 waits as long as it takes).
// Sources: [@danieltan1517/chess-jai, search.jai:11], [@ivo-balbaert/the_way_to_jai, examples/31/31.3_thread_groups.jai:20], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:132]
shutdown :: (group: *Thread_Group, timeout_milliseconds: s32 = -1) -> bool {
    if !group.initted return true;
    if !group.started start(group);

    // Setting the stop flag is idempotent; an already true value is success.
    compare_and_swap(*group.should_exit, false, true);

    for *worker: group.worker_info signal(*worker.available.semaphore);

    deadline: s64;

    if timeout_milliseconds >= 0 {
        now, ok := monotonic_milliseconds();
        if !ok return false;
        deadline = now + timeout_milliseconds;
    }

    for *worker: group.worker_info {
        wait_time := timeout_milliseconds;
        if wait_time >= 0 {
            now, ok := monotonic_milliseconds();
            if !ok return false;
            remaining := max(cast(s64) 0, deadline - now);
            wait_time = cast(s32) min(remaining, cast(s64) 0x7fffffff);
        }

        if !thread_is_done(*worker.thread, wait_time) return false;
    }

    push_allocator(group.allocator);

    for *worker: group.worker_info {
        if worker.thread.index == 0 continue;
        thread_deinit(*worker.thread);
        // A failed join retains the native thread and all storage it can access.
        if worker.thread.index != 0 return false;
    }

    for *worker: group.worker_info {
        free_work_list(*worker.available, group.allocator);
        free_work_list(*worker.completed, group.allocator);
        free(worker.work_steal_indices.data);
    }

    destroy(*group.idle_changed);
    destroy(*group.idle_mutex);
    free(group.worker_info_data_to_free);
    group.worker_info = .{};
    group.worker_info_data_to_free = null;
    group.initted = false;
    group.started = false;
    if group.logging context.logger("thread group stopped\n", context.logger_data, Log_Info.{});

    return true;
}

#scope_file
#if OS != .WINDOWS {

    #import "internal/libc";
}

clock_seconds :: () -> float64 {
    #if OS == .WINDOWS {
        counter, frequency: s64;
        counted := Windows_Api.QueryPerformanceCounter(*counter);
        timed := Windows_Api.QueryPerformanceFrequency(*frequency);

        if !windows_thread_check(counted != 0 && timed != 0 && frequency > 0, "performance clock query failed") exit(1);

        return cast(float64) counter / cast(float64) frequency;
    } else {
        value: Posix_Api_Types.timespec;
        result := Posix_Api_Time.clock_gettime(cast(Posix_Api_Time.clockid_t) Posix_Api_Time.CLOCK_MONOTONIC, *value);
        if !sdk_ok(result, "thread group clock query failed") c_abort();
        return cast(float64) value.tv_sec + cast(float64) value.tv_nsec / 1000000000.0;
    }

}

init_work_list :: (list: *Work_List) {
    init(*list.mutex);
    init(*list.semaphore, 0);
}

// Publish one entry. The caller wakes only queues with a consumer waiting for notifications.
append_work :: (list: *Work_List, entry: *Work_Entry) {
    lock(*list.mutex);
    append_locked(list, entry);
    unlock(*list.mutex);
}

// `append_work` for a caller that holds the list's mutex.
append_locked :: (list: *Work_List, entry: *Work_Entry) {
    entry.next = null;
    if list.last list.last.next = entry;
    else list.first = entry;

    list.last = entry;
    list.count += 1;
}

// Queues `entry` on the first worker from `first` on that has not stopped, and returns its index. Returns false when all have.
queue_on_live_worker :: (group: *Thread_Group, entry: *Work_Entry, first: s32) -> s32, bool {
    for 0..group.worker_info.count - 1 {
        index := cast(s32) ((first + it) % group.worker_info.count);
        worker := *group.worker_info[index];

        lock(*worker.available.mutex);
        live := !worker.stopped;

        if live {
            entry.work_list_index = index;
            append_locked(*worker.available, entry);
        }

        unlock(*worker.available.mutex);

        if live {
            signal(*worker.available.semaphore);
            return index, true;
        }
    }

    return first, false;
}

// Closes the queue of a worker that is ending and moves what is in it to workers that are not. With none left it
// stays queued, to be freed by `shutdown`.
hand_over_queue :: (worker: *Thread_Group.Worker_Info) {
    group := worker.group;

    lock(*worker.available.mutex);
    worker.stopped = true;
    unlock(*worker.available.mutex);

    while true {
        entry := take_work(*worker.available);
        if !entry break;

        _, queued := queue_on_live_worker(group, entry, worker.worker_index);

        if !queued {
            append_work(*worker.available, entry);
            break;
        }
    }
}

take_work :: (list: *Work_List) -> *Work_Entry {
    lock(*list.mutex);
    defer unlock(*list.mutex);
    entry := list.first;
    if !entry return null;

    list.first = entry.next;
    if !list.first list.last = null;

    list.count -= 1;

    return entry;
}

free_work_list :: (list: *Work_List, allocator: Allocator) {
    entry := list.first;
    while entry {
        next := entry.next;
        allocator.proc(.FREE, 0, size_of(Work_Entry), entry, allocator.data);
        entry = next;
    }

    list.first = null;
    list.last = null;
    list.count = 0;
    destroy(*list.semaphore);
    destroy(*list.mutex);
}

// Adds `delta` to the group's count of unfinished work and returns the new count.
add_outstanding :: (group: *Thread_Group, delta: s64) -> s64 {
    _, value := compare_and_swap(*group.outstanding, cast(s64) 0, cast(s64) 0);

    while true {
        changed, old := compare_and_swap(*group.outstanding, value, value + delta);
        if changed return value + delta;
        value = old;
    }

    return 0;
}

group_worker :: (thread: *Thread) -> s64 {
    worker := thread.worker_info;
    group := worker.group;

    if group.worker_start group.worker_start(group, thread, worker.worker_index);

    while true {
        // Read before looking for work: whatever was queued before `shutdown` set the flag is then found.
        _, exiting := compare_and_swap(*group.should_exit, false, false);

        entry := take_work(*worker.available);

        if !entry for index: worker.work_steal_indices {
            entry = take_work(*group.worker_info[index].available);
            if entry break;
        }

        if entry {
            entry.thread_index = thread.index;
            status := group.proc(group, thread, entry.work);

            append_work(*worker.completed, entry);

            if add_outstanding(group, -1) == 0 {
                // Taking the mutex orders this wake after a waiter has either seen zero or gone to sleep.
                lock(*group.idle_mutex);
                wake_all(*group.idle_changed);
                unlock(*group.idle_mutex);

                // Workers being shut down wait for the last piece of work before they end.
                _, ending := compare_and_swap(*group.should_exit, false, false);
                if ending for *other: group.worker_info signal(*other.available.semaphore);
            }

            if status == .STOP break;

            continue;
        }

        // While work is left, a worker that stops may still hand it over, so stay for it.
        if exiting && add_outstanding(group, 0) == 0 break;

        status := wait_for(*worker.available.semaphore, -1);
        if status == .ERROR {
            context.logger("worker semaphore wait failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            break;
        }
    }

    hand_over_queue(worker);

    return 0;
}
