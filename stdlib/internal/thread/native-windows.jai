// Sets up a mutex. It is recursive: the thread that holds it can lock it again, and has to unlock it as many times.
//
// - desired_name: a label for the mutex. Only kept in builds with `DEBUG` set.
// - desired_order: a rank for the mutex. Only kept in builds with `DEBUG` set; nothing acts on it yet. -1 for none.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (using m: *Mutex, desired_name := "", desired_order: Mutex_Order = -1) {
    initialized_ok := InitializeCriticalSectionEx(*csection, 0, 0);
    if !windows_thread_check(initialized_ok != 0, "critical section initialization failed") return;

    #if THREAD_DEBUG {
        initialized = true;
        name = desired_name;
        order = desired_order;
    }
}

// Releases the resources of a mutex. It must be unlocked.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (using m: *Mutex) {
    Windows_Api.DeleteCriticalSection(*csection);
}

// Takes the mutex, waiting until no other thread holds it. Pair every `lock` with an `unlock`.
// Sources: [@rluba/wait_group, module.jai:287], [@konnortimmons1297/code_searcher, code_search.jai:38], [@gorevojd/my-jai-name, module.jai:74]
lock :: (using m: *Mutex) {
    Windows_Api.EnterCriticalSection(*csection);
} @Locks

// Gives the mutex back. Call it from the thread that locked it.
// Sources: [@rluba/wait_group, module.jai:288], [@konnortimmons1297/code_searcher, code_search.jai:40], [@gorevojd/my-jai-name, module.jai:75]
unlock :: (using m: *Mutex) {
    Windows_Api.LeaveCriticalSection(*csection);
} @Unlocks

#scope_module
// Locks the raw operating-system critical section behind a `Mutex`. Prefer `lock`.
enter_critical_section :: (csection: *Per_OS_Critical_Section_Type) #expand {
    Windows_Api.EnterCriticalSection(csection);
}

// Unlocks a critical section locked with `enter_critical_section`.
leave_critical_section :: (csection: *Per_OS_Critical_Section_Type) #expand {
    Windows_Api.LeaveCriticalSection(csection);
}
#scope_export

// Sets up a condition variable.
//
// - desired_name: a label for the condition variable. Only kept in builds with `DEBUG` set.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (using cv: *Condition_Variable, desired_name := "") {
    Windows_Api.InitializeConditionVariable(*condition_variable);

    #if THREAD_DEBUG {
        initialized = true;
        name = desired_name;
    }
}

// Releases the resources of a condition variable. No thread may be waiting on it.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (using cv: *Condition_Variable) {
    // Win32 condition variables have no destruction API or allocated resource.
    condition_variable = .{};
}

// Waits on a raw operating-system condition variable, giving up after `wait_time_ms` (never, when negative). Prefer
// `wait`.
// Sources: [@gufnz/jaimodules-jai_parser, service/worker.jai:169]
cvariable_wait :: (condition_variable: *Per_OS_Condition_Variable_Type, csection: *Per_OS_Critical_Section_Type, wait_time_ms: s32 = -1) {
    timeout := cast,no_check(u32) wait_time_ms;
    if wait_time_ms < 0 timeout = 0xffffffff;
    ok := Windows_Api.SleepConditionVariableCS(condition_variable, csection, timeout);
    windows_thread_check(ok != 0 || Windows_Api.GetLastError() == WIN32_WAIT_TIMED_OUT, "condition variable wait failed");
}

#scope_module
// Wakes one waiter on a raw operating-system condition variable. Prefer `wake`.
cvariable_wake :: (condition_variable: *Per_OS_Condition_Variable_Type) {
    Windows_Api.WakeConditionVariable(condition_variable);
}
#scope_export

#scope_module
// Wakes every waiter on a raw operating-system condition variable. Prefer `wake_all`.
cvariable_wake_all :: (condition_variable: *Per_OS_Condition_Variable_Type) {
    Windows_Api.WakeAllConditionVariable(condition_variable);
}
#scope_export

// Waits on `c` until another thread calls `wake` or `wake_all`. It can return without either, so check the condition again afterwards.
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
// - initial_value: how many `wait_for` calls succeed before anyone calls `signal`.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:17], [@rluba/wait_group, module.jai:72], [@konnortimmons1297/code_searcher, code_search.jai:461]
init :: (s: *Semaphore, initial_value: s32 = 0) {
    if !windows_thread_check(initial_value >= 0, "semaphore count must be nonnegative") return;
    s.event = Windows_Api.CreateSemaphoreW(null, initial_value, 0x7fffffff, null);
    windows_thread_check(s.event != null, "semaphore initialization failed");
}

// Releases the resources of a semaphore.
// Sources: [@gufnz/jaimodules-jai_parser, examples/service_worker_test.jai:125], [@arjenwitteveen/jai-midi, queue.jai:19], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:78]
destroy :: (s: *Semaphore) {
    closed := Windows_Api.CloseHandle(s.event);
    if !windows_thread_check(closed != 0, "semaphore destruction failed") return;
    s.event = null;
}

// Adds one count to the semaphore, waking a thread blocked in `wait_for`.
// Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:364], [@kujukuju/jaiparallel, module.jai:231], [@tsoding/voronoi-browser, voronoi.jai:377]
signal :: (s: *Semaphore) {
    released := Windows_Api.ReleaseSemaphore(s.event, 1, null);
    windows_thread_check(released != 0, "semaphore signal failed");
}

// Takes one count from the semaphore, waiting for `signal` if there is none. The result says whether it got one: `.SUCCESS`,
// `.TIMEOUT` or `.ERROR`.
//
// - milliseconds: how long to wait at most. 0 only tries; -1 waits as long as it takes.
// Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:126], [@kujukuju/jaiparallel, module.jai:216], [@tsoding/voronoi-browser, voronoi.jai:189]
wait_for :: (s: *Semaphore, milliseconds: s32 = -1) -> Wait_For_Result {
    timeout := cast,no_check(u32) milliseconds;
    if milliseconds < 0 timeout = 0xffffffff;

    status := Windows_Api.WaitForSingleObject(s.event, timeout);
    if status == 0 return .SUCCESS;
    if status == WAIT_RESULT_TIMEOUT return .TIMEOUT;

    return .ERROR;
}

#scope_module
// Native operation failures must be diagnosed even when Basic.assert is off.
// A custom assertion handler may return; callers retain ownership on failure.
windows_thread_check :: (ok: bool, message: string, loc := #caller_location) -> bool {
    if !ok assert_helper(message, loc = loc);
    return ok;
}

#assert size_of(Windows_Api.CRITICAL_SECTION) == 40;
#assert size_of(Windows_Api.CONDITION_VARIABLE) == 8;

create_windows_thread :: (state: *Thread_State) -> Windows_Api.HANDLE {
    return cast(Windows_Api.HANDLE) begin_thread(null, 0, cast(*void) windows_thread_entry, state, 4, *state.thread.windows_thread_id);
}

monotonic_milliseconds :: () -> s64, bool #no_context {
    count := GetTickCount64();
    if count > 0x7fffffffffffffff return 0, false;
    return cast(s64) count, true;
}

windows_thread_entry :: (data: *void) -> u32 #c_call {
    state := cast(*Thread_State) data;
    thread := state.thread;

    Windows_Stack.reserve();
    Crash.attach_crash_stack();

    push_context thread.starting_context {
        if state.handler_address && state.handler_address.* state.handler_address.*(thread);
        result := thread.proc(thread);
        return cast,no_check(u32) result;
    }
}

set_windows_thread_name :: (thread: *Thread, name: string) {
    wide := Text.utf16_path(name);
    defer free(wide);
    if !wide || SetThreadDescription(thread.windows_thread, wide) < 0
        context.logger("thread name could not be set\n", context.logger_data, Log_Info.{ common_flags = .WARNING });
}

#scope_file
WIN32_WAIT_TIMED_OUT :: 1460;
WAIT_RESULT_TIMEOUT :: 258;

Text :: #import "internal/files/windows-text";

kernel32 :: #system_library "kernel32"; @native(external)
libc :: #system_library "libc"; @native(external)
begin_thread :: (security: *void, stack_size: u32, entry: *void, argument: *void, flags: u32, id: *s32) -> u64 #foreign libc "_beginthreadex";
GetTickCount64 :: () -> u64 #foreign kernel32;
InitializeCriticalSectionEx :: (section: *Windows_Api.CRITICAL_SECTION, spin_count: u32, flags: u32) -> s32 #foreign kernel32;
SetThreadDescription :: (thread: Windows_Api.HANDLE, description: *u16) -> s32 #foreign kernel32;
