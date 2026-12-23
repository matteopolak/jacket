// test: only(.LINUX, .MACOS) timeout(120)
// A program that one thread starts does not hold the pipes of another thread's program open.
// Ours: found by review of the module.
#import "Basic";
P :: #import "Process";
Thread :: #import "Thread";

stop: bool;

// Starts programs that stay long enough to be noticed when they hold a pipe.
start_slow_ones :: (thread: *Thread.Thread) -> s64 {
    for 1..200 {
        if stop break;

        process: P.Process;

        assert(P.create_process(*process, "/bin/sleep", "20"));
        sleep_milliseconds(3);
    }

    return 0;
}

main :: () {
    thread: Thread.Thread;

    assert(Thread.thread_init(*thread, start_slow_ones));
    Thread.thread_start(*thread);

    for 1..200 {
        result, output := P.run_command("/bin/sh", "-c", "printf done", capture_and_return_output = true, timeout_ms = 10000);

        assert(result.exit_code == 0 && output == "done", "run %: % %", it, result.exit_code, output);
    }

    stop = true;

    Thread.thread_is_done(*thread, -1);
    Thread.thread_deinit(*thread);
    print("ok\n");
}

//= stdout
//| ok
