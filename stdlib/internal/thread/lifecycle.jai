#scope_module
prepare_thread :: (thread: *Thread, proc: Thread_Proc, temporary_storage_size: s32, starting_storage: *Temporary_Storage, name: string) -> bool {
    if temporary_storage_size < 0 || !proc return false;

    state := cast(*Thread_State) context.allocator.proc(.ALLOCATE, size_of(Thread_State), 0, null, context.allocator.data);
    if !state return false;

    state.* = .{};
    state.allocator = context.allocator;
    state.thread = thread;
    thread.proc = proc;
    thread.starting_context = context;
    thread.starting_context.context_info = type_info(#Context);
    thread.starting_context.stack_trace = null;
    #if OS != .WINDOWS thread.is_done = false;
    thread.index = next_thread_index();
    thread.starting_context.thread_index = cast(u32) thread.index;

    if starting_storage {
        thread.starting_temporary_storage = starting_storage.*;
        thread.allocator_used_for_temporary_storage = .{};
    } else {
        thread.starting_temporary_storage = .{};
        thread.starting_temporary_storage.size = temporary_storage_size;

        if temporary_storage_size > 0 {
            thread.starting_temporary_storage.data = cast(*u8) state.allocator.proc(.ALLOCATE, temporary_storage_size, 0, null, state.allocator.data);
            if !thread.starting_temporary_storage.data {
                state.allocator.proc(.FREE, 0, size_of(Thread_State), state, state.allocator.data);
                thread.index = 0;
                return false;
            }
        }

        thread.allocator_used_for_temporary_storage = state.allocator;
    }

    thread.starting_context.temporary_storage = *thread.starting_temporary_storage;
    push_context thread.starting_context {
        state.initial_mark = get_temporary_storage_mark();
    }

    #if SET_THREAD_NAMES && OS != .WINDOWS {
        if name.count > 0 {
            kept := kept_name_length(name);

            state.name = cast(*u8) state.allocator.proc(.ALLOCATE, kept + 1, 0, null, state.allocator.data);
            if !state.name {
                if thread.allocator_used_for_temporary_storage.proc thread.allocator_used_for_temporary_storage.proc(.FREE, 0, thread.starting_temporary_storage.size, thread.starting_temporary_storage.data, thread.allocator_used_for_temporary_storage.data);
                state.allocator.proc(.FREE, 0, size_of(Thread_State), state, state.allocator.data);
                thread.index = 0;
                return false;
            }

            memcpy(state.name, name.data, kept);
            state.name[kept] = 0;
            state.name_size = kept + 1;
        }

        #if Naming.SELF_NAMED thread.c_name = state.name;
    }

    #if OS == .WINDOWS {
        thread.windows_thread = create_windows_thread(state);
        if !thread.windows_thread {
            release_thread_state(state);
            return false;
        }
    } else {
        state.alive_initialized = initialize_semaphore(*thread.is_alive_semaphore, 0);
        if state.alive_initialized state.suspended_initialized = initialize_semaphore(*thread.suspended_semaphore, 0);

        if !state.suspended_initialized {
            if cleanup_thread_semaphores(state) release_thread_state(state);
            else retain_thread_state(state);
            return false;
        }

        attributes: Posix_Api_Types.pthread_attr_t;
        result := Posix_Api_Threads.pthread_attr_init(*attributes);

        if result == 0 {
            result = Posix_Api_Threads.pthread_attr_setstacksize(*attributes, WORKER_STACK_BYTES);
            if result == 0 result = Posix_Api_Threads.pthread_create(*thread.thread_handle, *attributes, thread_entry, state);
            Posix_Api_Threads.pthread_attr_destroy(*attributes);
        }

        if result != 0 {
            context.logger("pthread creation failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            if cleanup_thread_semaphores(state) release_thread_state(state);
            else retain_thread_state(state);
            return false;
        }
    }

    state.native_created = true;
    retain_thread_state(state);

    #if OS == .WINDOWS && SET_THREAD_NAMES {
        if name.count > 0 set_windows_thread_name(thread, name);
    }

    #if OS != .WINDOWS && SET_THREAD_NAMES && !Naming.SELF_NAMED {
        if state.name && Posix_Api_Threads.pthread_setname_np(thread.thread_handle, state.name) != 0
            context.logger("thread name could not be set\n", context.logger_data, Log_Info.{ common_flags = .WARNING });
    }

    return true;
}

// How much of a thread's name the system takes: longer ones are refused, not cut. Not through a UTF-8 character.
#if OS != .WINDOWS kept_name_length :: (name: string) -> s64 {
    LIMIT :: #ifx OS == .MACOS || OS == .IOS then 63 else 15;

    if name.count <= LIMIT return name.count;

    length: s64 = LIMIT;
    while length > 0 && name[length] & 0xC0 == 0x80 length -= 1;

    return length;
}

retain_thread_state :: (state: *Thread_State) {
    lock_registry();
    state.next = active_threads;
    active_threads = state;
    unlock_registry();
}

#scope_export
// Lets a thread set up with `thread_init` begin running its procedure.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:535], [@arjenwitteveen/jai-midi, platforms/linux.jai:123], [@kujukuju/jaiparallel, module.jai:21]
thread_start :: (thread: *Thread) {
    state := lookup_thread(thread);

    #if OS == .WINDOWS {
        if !windows_thread_check(state != null && !state.started, "thread has not been initialized or was already started") return;
        resumed := Windows_Api.ResumeThread(thread.windows_thread);
        if !windows_thread_check(resumed != -1, "thread resume failed") return;
        state.started = true;
    } else {
        if !state || !state.native_created || state.started {
            sdk_ok(-1, "thread has not been initialized or was already started");
            return;
        }

        if signal_semaphore(*thread.suspended_semaphore) state.started = true;
    }
} @StartsBorrower(0)

// Whether `thread` has finished.
//
// ```jai
// count := 0;
// worker :: (thread: *Thread) -> s64 {
//     (cast(*int) thread.data).* = 7;
//     return 0;
// }
//
// thread: Thread;
// assert(thread_init(*thread, worker));
// thread.data = *count;
// thread_start(*thread);
// assert(thread_is_done(*thread, -1)); // wait for it
// thread_deinit(*thread);
// assert(count == 7);
// ```
//
// - milliseconds: how long to wait for the thread to finish. 0 only checks; -1 waits until it does.
// Sources: [@electro593/just-an-idea, server/src/modules/Json_Rpc.jai:63], [@arjenwitteveen/jai-midi, platforms/linux.jai:127], [@ivo-balbaert/the_way_to_jai, examples/31/31.1_basic_threads.jai:19]
thread_is_done :: (thread: *Thread, milliseconds: s32 = 0) -> bool {
    if milliseconds < -1 {
        context.logger("invalid thread timeout\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    #if OS == .WINDOWS {
        status := Windows_Api.WaitForSingleObject(thread.windows_thread, cast,no_check(u32) milliseconds);
        if status == 0 return true;
        if status == Windows_Api_Errors.WAIT_TIMEOUT return false;

        context.logger("thread completion wait failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

        return false;
    } else {
        if read_done(thread) return true;

        status := wait_for(*thread.is_alive_semaphore, milliseconds);
        // The thread posts once. Passing the post on wakes the next waiter.
        if status == .SUCCESS signal(*thread.is_alive_semaphore);
        if status == .ERROR context.logger("thread completion wait failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

        return status == .SUCCESS && read_done(thread);
    }
} @CompletesBorrower(0)

// Cleans up after a thread that has finished, or one that was never started, whose procedure then never runs. Wait for a
// started thread first with `thread_is_done(*thread, -1)`; after this the `Thread` can be reused or dropped.
// Sources: [@electro593/just-an-idea, server/src/modules/Json_Rpc.jai:64], [@arjenwitteveen/jai-midi, platforms/linux.jai:151], [@ivo-balbaert/the_way_to_jai, examples/31/31.1_basic_threads.jai:14]
thread_deinit :: (thread: *Thread) {
    // What is reported when the thread is still running or was never set up.
    UNFINISHED :: "thread_deinit needs a thread that has finished: wait for it first with thread_is_done(*thread, -1), which blocks until it ends";

    state := lookup_thread(thread);

    // The system thread exists from `thread_init` on and waits to be started, so it is let go to end by itself.
    if state && state.native_created && !state.started {
        state.dropped = true;
        thread_start(thread);

        if state.started thread_is_done(thread, -1);
    }

    #if OS == .WINDOWS {
        if !windows_thread_check(state != null && read_done(thread), UNFINISHED) return;

        closed := Windows_Api.CloseHandle(thread.windows_thread);
        if !windows_thread_check(closed != 0, "thread handle cleanup failed") return;

        thread.windows_thread = null;
        thread.windows_thread_id = 0;
    } else {
        if !state || (state.native_created && !read_done(thread)) {
            sdk_ok(-1, UNFINISHED);
            return;
        }

        result: *void;

        if state.native_created && !state.joined {
            joined := Posix_Api_Threads.pthread_join(thread.thread_handle, *result);
            if !sdk_ok(joined, "pthread join failed") return;
            state.joined = true;
        }

        if !cleanup_thread_semaphores(state) return;
    }

    lock_registry();
    previous: *Thread_State;
    cursor := active_threads;

    while cursor && cursor != state {
        previous = cursor;
        cursor = cursor.next;
    }

    assert(cursor != null);
    if previous previous.next = state.next;
    else active_threads = state.next;

    unlock_registry();
    release_thread_state(state);
    thread.index = 0;
    #if SET_THREAD_NAMES && Naming.SELF_NAMED thread.c_name = null;
} @EndsBorrower(0)

#scope_module
read_done :: (thread: *Thread) -> bool {
    #if OS == .WINDOWS return Windows_Api.WaitForSingleObject(thread.windows_thread, 0) == 0;
    else {
        _, value := compare_and_swap(*thread.is_done, false, false);
        return value;
    }
}

#scope_module
Thread_State :: struct {
    next: *Thread_State;
    thread: *Thread;
    allocator: Allocator;
    initial_mark: Temporary_Storage_State;
    started: bool;
    // Released by `thread_deinit` without ever being started: it ends without running its procedure.
    dropped: bool;
    native_created: bool;
    joined: bool;
    alive_initialized: bool;
    suspended_initialized: bool;
    name: *u8;
    name_size: s64;
}

active_threads: *Thread_State;
registry_lock: s32;
thread_counter: s64 = 1;

lock_registry :: () {
    acquired, old := compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
    while !acquired acquired, old = compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
}

unlock_registry :: () {
    changed := compare_and_swap(*registry_lock, cast(s32) 1, cast(s32) 0);
    assert(changed);
}

lookup_thread :: (thread: *Thread) -> *Thread_State {
    lock_registry();
    defer unlock_registry();
    cursor := active_threads;
    while cursor {
        if cursor.thread == thread return cursor;
        cursor = cursor.next;
    }

    return null;
}

next_thread_index :: () -> s64 {
    _, value := compare_and_swap(*thread_counter, cast(s64) 0, cast(s64) 0);

    while true {
        assert(value < 0xffffffff, "thread index exhausted");
        changed, old := compare_and_swap(*thread_counter, value, value + 1);
        if changed return value;
        value = old;
    }

    return 0;
}

release_thread_state :: (state: *Thread_State) {
    thread := state.thread;

    push_context thread.starting_context {
        set_temporary_storage_mark(state.initial_mark);
    }

    if thread.allocator_used_for_temporary_storage.proc {
        allocator := thread.allocator_used_for_temporary_storage;
        allocator.proc(.FREE, 0, thread.starting_temporary_storage.size, thread.starting_temporary_storage.data, allocator.data);
        thread.allocator_used_for_temporary_storage = .{};
        thread.starting_temporary_storage = .{};
    }

    allocator := state.allocator;
    if state.name allocator.proc(.FREE, 0, state.name_size, state.name, allocator.data);

    allocator.proc(.FREE, 0, size_of(Thread_State), state, allocator.data);
    thread.index = 0;
}

#if OS != .WINDOWS cleanup_thread_semaphores :: (state: *Thread_State) -> bool {
    if state.alive_initialized {
        if !destroy_semaphore(*state.thread.is_alive_semaphore) return false;
        state.alive_initialized = false;
    }

    if state.suspended_initialized {
        if !destroy_semaphore(*state.thread.suspended_semaphore) return false;
        state.suspended_initialized = false;
    }

    return true;
}

#if OS != .WINDOWS thread_entry :: (data: *void) -> *void #c_call {
    state := cast(*Thread_State) data;
    thread := state.thread;

    Crash.attach_crash_stack();

    push_context thread.starting_context {
        status := wait_for(*thread.suspended_semaphore, -1);
        if status == .SUCCESS {
            #if SET_THREAD_NAMES && Naming.SELF_NAMED {
                if state.name && Posix_Api_Threads.pthread_setname_np(state.name) != 0
                    context.logger("thread name could not be set\n", context.logger_data, Log_Info.{ common_flags = .WARNING });
            }

            result: s64;

            if !state.dropped result = thread.proc(thread);

            completed := compare_and_swap(*thread.is_done, false, true);

            assert(completed, "thread completion was already recorded");

            signal(*thread.is_alive_semaphore);

            return cast(*void) result;
        }

        context.logger("thread start wait failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        completed := compare_and_swap(*thread.is_done, false, true);

        assert(completed, "thread completion was already recorded");

        signal(*thread.is_alive_semaphore);
    }

    return null;
}
