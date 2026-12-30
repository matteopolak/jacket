// test: only(.LINUX,.MACOS)
#import "Basic";
#import "Thread";
C :: #import "Process";
POSIX :: #import "POSIX";

// The write to a closed pipe below is made from this thread while the main one runs without blocking SIGPIPE, as a
// language client's writer does. The signal of that write must not reach either of them.
Attempt :: struct {
    using #as thread: Thread;
    process: *C.Process;
    wrote: bool;
    total: int;
}

write_from_thread :: (thread: *Thread) -> s64 {
    attempt := cast(*Attempt) thread;
    data: [1] u8 = .[97];

    attempt.wrote, attempt.total = C.write_to_process(attempt.process, data);

    return 0;
}

main :: () {
    process: C.Process;

    // Whatever started this may ignore SIGPIPE, as CI runners do, which would hide a signal that reaches this program.
    POSIX.signal(POSIX.SIGPIPE, xx POSIX.SIG_DFL);
    assert(C.create_process(*process, "/bin/sh", "-c", "exec 0<&-; printf ready; sleep 0.02", capture_and_return_output = true));
    bytes: [64] u8;
    errors: [64] u8;
    success, count, error_count := C.read_from_process(*process, bytes, errors, 2000);

    assert(success && count == 5 && to_string(bytes.data, count) == "ready");
    attempt: Attempt;
    attempt.process = *process;

    assert(thread_init(*attempt, write_from_thread));
    thread_start(*attempt);
    while !thread_is_done(*attempt, 0) sleep_milliseconds(1);

    thread_deinit(*attempt);
    assert(!attempt.wrote && attempt.total == 0);
    ok, result := C.get_process_result(*process, 2000);

    assert(ok && result.type == .EXITED && result.exit_code == 0);
    C.deinit(*process);
    assert(C.create_process(*process, "/bin/sh", "-c", "printf '%s' $$", capture_and_return_output = true));
    success, count, error_count = C.read_from_process(*process, bytes, errors, 2000);
    assert(success && count > 0);
    pid, parsed, tail := to_integer(to_string(bytes.data, count));

    assert(parsed && tail.count == 0 && pid == process.pid);
    ok, result = C.get_process_result(*process, 2000);
    assert(ok && result.type == .EXITED);
    C.deinit(*process);
    print("ok\n");
}

// Cites: [@breush/sloubi-chess, src/display/uci.jai:5], [@breush/sloubi-chess, src/display/uci.jai:69]
//= stdout
//| ok
