// A rank for a mutex, kept in debug builds.
// Sources: [@jblow-stream-2021-07-02-making-thing, 2:50:47], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 1:06:18], [@jblow-stream-2021-07-02-making-thing, 2:47:54]
Mutex_Order :: s32;
// The number of a thread, as in `context.thread_index`.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:11], [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 0:15:38], [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 2:07:50]
Thread_Index :: s64;
// The procedure a thread runs. It returns the thread's exit code.
// Sources: [@new-game-2026-02-12-livecoding-jai, 1:21:48], [@creikey/fastcord, src/video/capture_nv12.jai:109], [@bhattaraiashish/pixl, source/async.jai:19]
Thread_Proc :: #type (*Thread) -> s64;
// Whether threads are POSIX threads on this system.
// Sources: [@dlandahl/theos-2, tools/ring_buffer_perf_test.jai:2]
POSIX_THREADS :: OS == .LINUX || OS == .MACOS || OS == .IOS || OS == .ANDROID;

#if OS == .WINDOWS {
    // The system lock inside a [Mutex].
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:03], [@jblow-stream-2021-07-02-making-thing, 3:22:50]
    Per_OS_Critical_Section_Type :: Windows_Api.CRITICAL_SECTION;
    // The system condition variable inside a [Condition_Variable].
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:32]
    Per_OS_Condition_Variable_Type :: Windows_Api.CONDITION_VARIABLE;
} else {
    // The system lock inside a [Mutex].
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:03], [@jblow-stream-2021-07-02-making-thing, 3:22:50]
    Per_OS_Critical_Section_Type :: Posix_Api_Types.pthread_mutex_t;
    // The system condition variable inside a [Condition_Variable].
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:32]
    Per_OS_Condition_Variable_Type :: Posix_Api_Types.pthread_cond_t;
}

// What `wait_for` returns: `.SUCCESS` when it took a count, `.TIMEOUT` when the time ran out and `.ERROR` when the wait failed.
// Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:126]
Wait_For_Result :: enum {
    SUCCESS;
    TIMEOUT;
    ERROR;
}

// A lock that lets one thread at a time into a piece of code. Set it up with `init`, take it with `lock`, give it back with
// `unlock`. It can be locked again by the thread that already holds it.
// Sources: [@jblow-stream-2021-07-02-making-thing, 3:52:21], [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:06], [@rluba/wait_group, module.jai:705]
Mutex :: struct {
    csection: Per_OS_Critical_Section_Type;
    #if THREAD_DEBUG {
        initialized := false;
        name: string;
        order: Mutex_Order;
        redundant_lock_counter: s32;
        outer_name: string;
        outer_order: Mutex_Order;
        outer_csection: *Per_OS_Critical_Section_Type;
    }
}

// Lets a thread sleep until another thread says the shared state changed. Use it with a `Mutex`: `wait` releases the mutex
// while sleeping, and `wake` or `wake_all` end the sleep.
// Sources: [@gufnz/jaimodules-jai_parser, service/coordinator.jai:418], [@corruptmemory/jai-http, modules/channel/channel.jai:14], [@blanktiger/thread_context, barrier.jai:11]
Condition_Variable :: struct {
    condition_variable: Per_OS_Condition_Variable_Type;
    #if THREAD_DEBUG {
        initialized := false;
        name: string;
        current_mutex: *Mutex;
    }
}

#if THREAD_DEBUG {
    // The current mutex order of a thread in debug builds: the order, name and lock of the mutex
    // that set it, and where.
    // Sources: [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 1:06:18], [@jblow-stream-2021-07-02-making-thing, 2:47:54]
    Mutex_Tracking :: struct {
        current_order: Mutex_Order = -1;
        current_order_set_by: Source_Code_Location;
        current_name := "";
        current_mutex_id: *Per_OS_Critical_Section_Type;
    }
}

#if OS == .WINDOWS {
    // A counter threads can wait on. `signal` adds one; `wait_for` takes one, waiting if there are none. Handy for handing work
    // between threads.
    // Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:302], [@kujukuju/jaiparallel, module.jai:202], [@tsoding/voronoi-browser, voronoi.jai:276]
    Semaphore :: struct {
        event: Windows_Api.HANDLE;
    }
} else #if OS == .MACOS || OS == .IOS {
    // A counter threads can wait on; see the Windows variant.
    // Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:302], [@kujukuju/jaiparallel, module.jai:202], [@tsoding/voronoi-browser, voronoi.jai:276]
    Semaphore :: struct {
        owner: M.task_t;
        event: M.semaphore_t = 0;
    }
} else {
    // A counter threads can wait on; see the Windows variant.
    // Sources: [@arjenwitteveen/jai-midi, platforms/linux.jai:302], [@kujukuju/jaiparallel, module.jai:202], [@tsoding/voronoi-browser, voronoi.jai:276]
    Semaphore :: struct {
        semaphore: Posix_Api_Threads.sem_t;
    }
}

#if OS == .WINDOWS {
    // The system handle and id behind a `Thread`.
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:03], [@jblow-stream-2021-07-02-making-thing, 3:02:24], [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:07:44]
    Thread_Os_Specific :: struct {
        windows_thread: Windows_Api.HANDLE;
        windows_thread_id: s32;
    }
} else {
    // The pthread behind a `Thread` and the semaphores that track whether it is running.
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:20:03], [@jblow-stream-2021-07-02-making-thing, 3:02:24], [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:07:44]
    Thread_Os_Specific :: struct {
        thread_handle: Posix_Api_Types.pthread_t;
        is_alive_semaphore: Semaphore;
        suspended_semaphore: Semaphore;
        is_done: bool;
        #if SET_THREAD_NAMES && Naming.SELF_NAMED c_name: *u8;
    }
}

// An operating-system thread. Set it up with `thread_init`, fill in `data` if the procedure needs it, run it with
// `thread_start`, wait with `thread_is_done` and clean up with `thread_deinit`. The `Thread` must stay where it is until
// `thread_deinit`. The procedure gets a pointer to it, with `data`, the thread's `index` and its own temporary storage.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:9], [@konnortimmons1297/code_searcher, code_search.jai:277], [@arjenwitteveen/jai-midi, platforms/linux.jai:122]
Thread :: struct {
    index: Thread_Index;
    proc: Thread_Proc;
    data: *void;
    workspace: Workspace;
    starting_context: #Context;
    starting_temporary_storage: Temporary_Storage;
    allocator_used_for_temporary_storage: Allocator;
    #if LOAD_THREAD_GROUP worker_info: *Thread_Group.Worker_Info;
    #if #exists(_STACK_TRACE) {
        #if _STACK_TRACE stack_trace_sentinel: Stack_Trace_Node;
    }
    using specific: Thread_Os_Specific;
}

// What a `Thread_Group` procedure returns after one piece of work: `.CONTINUE` for more, `.STOP` to end that worker.
// Work queued to a worker that stops goes to the others.
// Sources: [@mimhufford/adventofcode, 2017/14.jai:9], [@ivo-balbaert/the_way_to_jai, examples/31/31.3_thread_groups.jai:4], [@neichler-digital/1brc-ai-results, projects/jai/performance-aware/main.jai:194]
Thread_Continue_Status :: enum {
    STOP :: 0;
    CONTINUE :: 1;
}

#if LOAD_THREAD_GROUP {
    // The procedure a thread group runs for each piece of work. It says whether the thread should
    // go on.
    // Sources: [@blanktiger/thread_context, threads.jai:45]
    Thread_Group_Proc :: #type (group: *Thread_Group, thread: *Thread, work: *void) -> Thread_Continue_Status;

    // A pool of worker threads that run one procedure over pieces of work. Set it up with `init`, queue work with `add_work`,
    // `start` the workers and collect results with `get_completed_work`. `shutdown` stops the workers.
    //
    // ```jai
    // Work :: struct {
    //     input: int;
    //     result: int;
    // }
    //
    // square :: (group: *Thread_Group, thread: *Thread, work: *void) -> Thread_Continue_Status {
    //     item := cast(*Work) work;
    //     item.result = item.input * item.input;
    //     return .CONTINUE;
    // }
    //
    // group: Thread_Group;
    // group.logging = false;
    // init(*group, 2, square);
    // items: [4] Work;
    // for *item, i: items {
    //     item.input = i + 1;
    //     add_work(*group, item);
    // }
    // start(*group);
    //
    // finished := 0;
    // while finished < items.count {
    //     finished += get_completed_work(*group).count;
    //     sleep_milliseconds(1);
    // }
    //
    // assert(shutdown(*group));
    // assert(items[3].result == 16);
    // ```
    // Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 3:08:55], [@mimhufford/adventofcode, 2017/14.jai:9], [@ivo-balbaert/the_way_to_jai, examples/31/31.3_thread_groups.jai:4]
    Thread_Group :: struct {
        data: *void;
        proc: Thread_Group_Proc;
        name: string;
        logging := true;
        time_proc: () -> float64;
        // Set before `start` to run something on each worker thread, once, before its first piece of work. `worker_index` is the
        // worker's place in the group, 0 up to the number of threads minus one. A good place to build state the worker keeps.
        worker_start: (group: *Thread_Group, thread: *Thread, worker_index: s32);
        allocator: Allocator;
        worker_info: [] Worker_Info;
        worker_info_data_to_free: *void;
        next_worker_index: s32;
        // Work added and not yet finished, and what the group wakes when it runs out.
        outstanding: s64 #align 8;
        idle_mutex: Mutex;
        idle_changed: Condition_Variable;
        Worker_Info :: struct {
            using info: Unpadded_Worker_Info;
            INFO_SIZE :: size_of(type_of(info));
            PADDING_SIZE :: #run align_forward(INFO_SIZE, CACHE_LINE_SIZE) - INFO_SIZE;
            padding: [PADDING_SIZE] u8;
            work_steal_indices: [] s32;
        }
        Unpadded_Worker_Info :: struct {
            thread: Thread;
            available: Work_List;
            completed: Work_List;
            group: *Thread_Group;
            worker_index: s32;
            // Set once the worker takes no more work. Guarded by `available.mutex`.
            stopped: bool;
        }
        // A thread group's queue of work. Internal to `Thread_Group`.
        Work_List :: struct {
            semaphore: Semaphore;
            mutex: Mutex;
            first: *Work_Entry;
            last: *Work_Entry;
            count: s32;
        }
        // One queued piece of work in a `Work_List`.
        Work_Entry :: struct {
            next: *Work_Entry;
            work: *void;
            thread_index: Thread_Index;
            logging_name: string;
            issue_time: float64;
            work_list_index: s32;
        }
        initted := false;
        started := false;
        should_exit := false;
    }

    // A [Thread_Group]'s queue of work.
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:23:41]
    Work_List :: Thread_Group.Work_List;
    // One queued piece of work in a [Work_List].
    // Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:23:07], [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:28:53], [@jblow-stream-2021-03-29-compiler-thread-stuff, 3:29:30]
    Work_Entry :: Thread_Group.Work_Entry;
}
