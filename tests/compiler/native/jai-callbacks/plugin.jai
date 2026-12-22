// Ours: procedure values crossing between jaic-built programs, libraries and the interpreter
// The library side of host.jai, built natively.
#import "Basic";
#import "Thread";
#load "shared.jai";

#program_export "plugin_fill"
plugin_fill :: (ops: *Ops) #c_call {
    push_context {
        fill(ops);
    }
}

// `check` over the program's table, with the program's context.
#program_export "plugin_check"
plugin_check :: (ops: *Ops, caller: *#Context, out: *string) #c_call {
    push_context caller.* {
        out.* = check(ops);
    }
}

// The program's procedures, called on a thread the library starts and waits for.
#program_export "plugin_check_on_thread"
plugin_check_on_thread :: (ops: *Ops, caller: *#Context, out: *string) #c_call {
    push_context caller.* {
        thread: Thread;
        job := Job.{ ops, context, out };

        thread_init(*thread, run_job);
        thread.data = *job;
        thread_start(*thread);
        thread_is_done(*thread, -1);
        thread_deinit(*thread);
    }
}

Job :: struct {
    ops: *Ops;
    caller: #Context;
    out: *string;
}

run_job :: (thread: *Thread) -> s64 {
    job := cast(*Job) thread.data;

    push_context job.caller {
        job.out.* = check(job.ops);
    }

    return 0;
}

// Returns at once; a thread of the library's calls `done` later.
#program_export "plugin_notify_later"
plugin_notify_later :: (done: (value: s64), caller: *#Context) #c_call {
    push_context caller.* {
        later.done = done;
        later.caller = context;
        thread_init(*later_thread, (thread: *Thread) -> s64 {
            sleep_milliseconds(20);

            push_context later.caller {
                later.done(99);
            }

            return 0;
        });
        thread_start(*later_thread);
    }
}

#program_export "plugin_join"
plugin_join :: () #c_call {
    push_context {
        thread_is_done(*later_thread, -1);
        thread_deinit(*later_thread);
    }
}

// A procedure value goes through native code unchanged.
#program_export "plugin_echo"
plugin_echo :: (value: *void) -> *void #c_call {
    return value;
}

later: struct {
    done: (value: s64);
    caller: #Context;
};

later_thread: Thread;

// Calls the procedure stored at `slot`.
#program_export "plugin_call"
plugin_call :: (slot: *((x: s64) #c_call)) #c_call {
    slot.*(1);
}
