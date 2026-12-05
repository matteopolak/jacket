// Sets up a mutex. It is recursive: the thread that holds it can lock it again, and has to unlock it as many times.
//
// ```jai
// mutex: Mutex;
// init(*mutex);
// defer destroy(*mutex);
// lock(*mutex);
// lock(*mutex); // the same thread may lock again
// unlock(*mutex);
// unlock(*mutex);
// ```
//
// - desired_name: a label for the mutex. Only kept in builds with `DEBUG` set.
// - desired_order: a rank for the mutex. Only kept in builds with `DEBUG` set; nothing acts on it yet. -1 for none.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (using m: *Mutex, desired_name := "", desired_order: Mutex_Order = -1) {
    attr: Posix_Api.pthread_mutexattr_t;

    result := Posix_Api.pthread_mutexattr_init(*attr);

    if !sdk_ok(result, "pthread mutex attribute initialization failed") return;

    #if OS == .MACOS {
        recursive :: Posix_Api.PTHREAD_MUTEX_RECURSIVE;
    } else {
        recursive :: cast(s32) Posix_Api.PTHREAD_MUTEX.RECURSIVE;
    }

    result = Posix_Api.pthread_mutexattr_settype(*attr, recursive);
    if result != 0 {
        destroyed := Posix_Api.pthread_mutexattr_destroy(*attr);
        sdk_ok(destroyed, "pthread mutex attribute destruction failed");
        sdk_ok(result, "pthread recursive mutex configuration failed");
        return;
    }

    result = Posix_Api.pthread_mutex_init(*csection, *attr);
    destroyed := Posix_Api.pthread_mutexattr_destroy(*attr);

    sdk_ok(destroyed, "pthread mutex attribute destruction failed");
    if !sdk_ok(result, "pthread mutex initialization failed") return;

    #if THREAD_DEBUG {
        initialized = true;
        name = desired_name;
        order = desired_order;
    }
}

// Releases the resources of a mutex. It must be unlocked.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (using m: *Mutex) {
    result := Posix_Api.pthread_mutex_destroy(*csection);
    if !sdk_ok(result, "pthread mutex destruction failed") return;
    #if THREAD_DEBUG initialized = false;
}

// Takes the mutex, waiting until no other thread holds it. Pair every `lock` with an `unlock`.
//
// ```jai
// mutex: Mutex;
// init(*mutex);
// defer destroy(*mutex);
//
// lock(*mutex);
// defer unlock(*mutex);
// ```
// Sources: [@rluba/wait_group, module.jai:287], [@konnortimmons1297/code_searcher, code_search.jai:38], [@gorevojd/my-jai-name, module.jai:74]
lock :: (using m: *Mutex) {
    result := Posix_Api.pthread_mutex_lock(*csection);
    sdk_ok(result, "pthread mutex lock failed");
} @Locks

// Gives the mutex back. Call it from the thread that locked it.
// Sources: [@rluba/wait_group, module.jai:288], [@konnortimmons1297/code_searcher, code_search.jai:40], [@gorevojd/my-jai-name, module.jai:75]
unlock :: (using m: *Mutex) {
    result := Posix_Api.pthread_mutex_unlock(*csection);
    sdk_ok(result, "pthread mutex unlock failed");
} @Unlocks

// Sets up a condition variable.
//
// ```jai
// ready: Condition_Variable;
// init(*ready);
// defer destroy(*ready);
// ```
//
// - desired_name: a label for the condition variable. Only kept in builds with `DEBUG` set.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (using cv: *Condition_Variable, desired_name := "") {
    result := Posix_Api.pthread_cond_init(*condition_variable, null);
    if !sdk_ok(result, "pthread condition initialization failed") return;

    #if THREAD_DEBUG {
        initialized = true;
        name = desired_name;
    }
}

// Releases the resources of a condition variable. No thread may be waiting on it.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (using cv: *Condition_Variable) {
    result := Posix_Api.pthread_cond_destroy(*condition_variable);
    if !sdk_ok(result, "pthread condition destruction failed") return;
    #if THREAD_DEBUG initialized = false;
}

#scope_module
// Locks the raw operating-system critical section behind a `Mutex`. Prefer `lock`.
enter_critical_section :: (csection: *Per_OS_Critical_Section_Type) #expand {
    result := Posix_Api.pthread_mutex_lock(csection);
    sdk_ok(result, "pthread critical section lock failed");
}

// Unlocks a critical section locked with `enter_critical_section`.
leave_critical_section :: (csection: *Per_OS_Critical_Section_Type) #expand {
    result := Posix_Api.pthread_mutex_unlock(csection);
    sdk_ok(result, "pthread critical section unlock failed");
}
#scope_export

// Waits on a raw operating-system condition variable, giving up after `wait_time_ms` (never, when negative). Prefer
// `wait`.
// Sources: [@gufnz/jaimodules-jai_parser, service/worker.jai:169]
cvariable_wait :: (condition_variable: *Per_OS_Condition_Variable_Type, csection: *Per_OS_Critical_Section_Type, wait_time_ms: s32 = -1) {
    result: s32;
    if wait_time_ms < 0 result = Posix_Api.pthread_cond_wait(condition_variable, csection);
    else {
        deadline, ok := absolute_timeout(wait_time_ms);
        if !sdk_ok(cast(s32) ifx ok then 0 else -1, "clock query failed") return;
        result = Posix_Api.pthread_cond_timedwait(condition_variable, csection, *deadline);
    }

    if result != Posix_Api.ETIMEDOUT sdk_ok(result, "pthread condition wait failed");
}

#scope_module
// Wakes one waiter on a raw operating-system condition variable. Prefer `wake`.
cvariable_wake :: (condition_variable: *Per_OS_Condition_Variable_Type) {
    result := Posix_Api.pthread_cond_signal(condition_variable);
    sdk_ok(result, "pthread condition signal failed");
}
#scope_export

#scope_module
// Wakes every waiter on a raw operating-system condition variable. Prefer `wake_all`.
cvariable_wake_all :: (condition_variable: *Per_OS_Condition_Variable_Type) {
    result := Posix_Api.pthread_cond_broadcast(condition_variable);
    sdk_ok(result, "pthread condition broadcast failed");
}
#scope_export

// Waits on `c` until another thread calls `wake` or `wake_all`. It can return without either, so check the condition again afterwards.
//
// ```jai
// Box :: struct {
//     mutex: Mutex;
//     changed: Condition_Variable;
//     done: bool;
// }
//
// finish :: (thread: *Thread) -> s64 {
//     box := cast(*Box) thread.data;
//     lock(*box.mutex);
//     box.done = true;
//     unlock(*box.mutex);
//     wake(*box.changed);
//     return 0;
// }
//
// box: Box;
// init(*box.mutex);
// init(*box.changed);
// thread: Thread;
// assert(thread_init(*thread, finish));
// thread.data = *box;
// thread_start(*thread);
//
// lock(*box.mutex);
// while !box.done wait(*box.changed, *box.mutex);
// unlock(*box.mutex);
//
// assert(thread_is_done(*thread, -1));
// thread_deinit(*thread);
// ```
//
// - m: the mutex the caller holds. It is released while waiting and held again when `wait` returns.
// Sources: [@lucasmeijer/once-campfire-jai, src/framework/db/database.jai:545], [@corruptmemory/jai-http, modules/channel/channel.jai:51], [@blanktiger/thread_context, barrier.jai:76]
wait :: (c: *Condition_Variable, m: *Mutex) {
    cvariable_wait(*c.condition_variable, *m.csection);
}

// Wakes one thread waiting on `c`, if any. Change the shared state under the mutex first; see `wait` for an example.
// Sources: [@lucasmeijer/once-campfire-jai, src/app/campfire/jobs.jai:77], [@valignatev/hitboxer, modules/Looger/module.jai:119], [@corruptmemory/jai-http, modules/channel/channel.jai:46]
wake :: (c: *Condition_Variable) {
    cvariable_wake(*c.condition_variable);
}

// Wakes every thread waiting on `c`.
// Sources: [@gufnz/jaimodules-jai_parser, service/coordinator.jai:733], [@corruptmemory/jai-http, modules/channel/channel.jai:40], [@blanktiger/thread_context, barrier.jai:73]
wake_all :: (c: *Condition_Variable) {
    cvariable_wake_all(*c.condition_variable);
}

// Sets up a semaphore.
//
// ```jai
// semaphore: Semaphore;
// init(*semaphore, 1);
// defer destroy(*semaphore);
// assert(wait_for(*semaphore, 0) == .SUCCESS);
// assert(wait_for(*semaphore, 0) == .TIMEOUT);
// ```
//
// - initial_value: how many `wait_for` calls succeed before anyone calls `signal`.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (s: *Semaphore, initial_value: s32 = 0) {
    initialize_semaphore(s, initial_value);
}

// Releases the resources of a semaphore.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (s: *Semaphore) {
    destroy_semaphore(s);
}

// Adds one count to the semaphore, waking a thread blocked in `wait_for`.
//
// ```jai
// semaphore: Semaphore;
// init(*semaphore);
// defer destroy(*semaphore);
// signal(*semaphore);
// assert(wait_for(*semaphore, 0) == .SUCCESS);
// ```
// Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:364], [@kujukuju/jaiparallel, module.jai:231], [@tsoding/voronoi-browser, voronoi.jai:377]
signal :: (s: *Semaphore) {
    signal_semaphore(s);
}

#scope_module
signal_semaphore :: (s: *Semaphore) -> bool {
    #if OS == .MACOS result := M.semaphore_signal(s.event);
    else result := Posix_Api.sem_post(*s.semaphore);
    return sdk_ok(result, "semaphore signal failed");
}

#scope_export
// Takes one count from the semaphore, waiting for `signal` if there is none. The result says whether it got one: `.SUCCESS`,
// `.TIMEOUT` or `.ERROR`.
//
// ```jai
// semaphore: Semaphore;
// init(*semaphore);
// defer destroy(*semaphore);
// assert(wait_for(*semaphore, 10) == .TIMEOUT);
// ```
//
// - milliseconds: how long to wait at most. 0 only tries; -1 waits as long as it takes.
// Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:126], [@kujukuju/jaiparallel, module.jai:216], [@tsoding/voronoi-browser, voronoi.jai:189]
wait_for :: (s: *Semaphore, milliseconds: s32 = -1) -> Wait_For_Result #no_context {
    #if OS == .MACOS {
        deadline: s64;

        if milliseconds >= 0 {
            now, ok := monotonic_milliseconds();
            if !ok return .ERROR;
            deadline = now + milliseconds;
        }

        while true {
            result: M.kern_return_t;
            if milliseconds < 0 result = M.semaphore_wait(s.event);
            else {
                now, ok := monotonic_milliseconds();
                if !ok return .ERROR;

                remaining := deadline - now;
                if remaining < 0 remaining = 0;

                interval: M.mach_timespec_t;
                interval.tv_sec = cast(u32) (remaining / 1000);
                interval.tv_nsec = cast(s32) ((remaining % 1000) * 1000000);
                result = M.semaphore_timedwait(s.event, interval);
            }

            if result == 0 return .SUCCESS;
            if result == M.KERN_OPERATION_TIMED_OUT return .TIMEOUT;
            if result != M.KERN_ABORTED return .ERROR;
        }
    } else {
        deadline: Posix_Api.timespec;

        if milliseconds > 0 {
            value, ok := absolute_timeout(milliseconds);
            if !ok return .ERROR;
            deadline = value;
        }

        while true {
            result: s32;
            if milliseconds < 0 result = Posix_Api.sem_wait(*s.semaphore);
            else if milliseconds == 0 result = Posix_Api.sem_trywait(*s.semaphore);
            else result = Posix_Api.sem_timedwait(*s.semaphore, *deadline);
            if result == 0 return .SUCCESS;

            code := Posix_Api.errno();
            if code == Posix_Api.EAGAIN || code == Posix_Api.ETIMEDOUT return .TIMEOUT;
            if code != Posix_Api.EINTR return .ERROR;
        }
    }

    return .ERROR;
}

#scope_module
// The result is evaluated by the caller before optional assertion expansion.
// Void public APIs log failures even when assertions are disabled.
sdk_ok :: (result: s32, message: string) -> bool {
    if result == 0 return true;
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
    return false;
}

initialize_semaphore :: (s: *Semaphore, initial_value: s32) -> bool {
    if initial_value < 0 return sdk_ok(-1, "semaphore initial count is negative");

    #if OS == .MACOS {
        owner := mach_task_self_;
        event: M.semaphore_t;
        result := M.semaphore_create(owner, *event, M.SYNC_POLICY_FIFO, initial_value);

        if !sdk_ok(result, "Mach semaphore initialization failed") return false;

        s.owner = owner;
        s.event = event;
    } else {
        result := Posix_Api.sem_init(*s.semaphore, 0, cast(u32) initial_value);
        if !sdk_ok(result, "semaphore initialization failed") return false;
    }

    return true;
}

destroy_semaphore :: (s: *Semaphore) -> bool {
    #if OS == .MACOS {
        result := M.semaphore_destroy(s.owner, s.event);
        if !sdk_ok(result, "Mach semaphore destruction failed") return false;
        s.event = 0;
    } else {
        result := Posix_Api.sem_destroy(*s.semaphore);
        if !sdk_ok(result, "semaphore destruction failed") return false;
    }

    return true;
}

absolute_timeout :: (milliseconds: s32) -> Posix_Api.timespec, bool #no_context {
    value: Posix_Api.timespec;
    if Posix_Api.clock_gettime(cast(Posix_Api.clockid_t) Posix_Api.CLOCK_REALTIME, *value) != 0 return value, false;

    value.tv_sec += milliseconds / 1000;
    value.tv_nsec += (milliseconds % 1000) * 1000000;
    if value.tv_nsec >= 1000000000 {
        value.tv_nsec -= 1000000000;
        value.tv_sec += 1;
    }

    return value, true;
}

monotonic_milliseconds :: () -> s64, bool #no_context {
    value: Posix_Api.timespec;
    if Posix_Api.clock_gettime(cast(Posix_Api.clockid_t) Posix_Api.CLOCK_MONOTONIC, *value) != 0 return 0, false;
    return value.tv_sec * 1000 + value.tv_nsec / 1000000, true;
}

#scope_file
#if OS == .MACOS {
    libc :: #system_library "libc"; @native(external)
    mach_task_self_: M.task_t #elsewhere libc;
}
