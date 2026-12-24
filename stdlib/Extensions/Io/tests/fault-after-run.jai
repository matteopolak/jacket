// test: only(.LINUX, .MACOS, mode = .NATIVE)
// The handler `io_run` installs for fiber stack overflows hands any other fault back to the handler
// that was there before, also once no scheduler runs on the faulting thread.
#import "Basic";
#import "POSIX";
Io :: #import "Extensions/Io";

own_handler :: (signal: s32) #c_call {
    _exit(42);
}

// Runs in a child process: an earlier handler, an `io_run`, then a write to an unmapped address.
fault :: () {
    action: sigaction_t;
    action.sa_handler = own_handler;
    sigemptyset(*action.sa_mask);
    sigaction(SIGSEGV, *action, null);
    sigaction(SIGBUS, *action, null);

    before, after: stack_t;

    sigaltstack(null, *before);
    Io.io_run(() {});
    sigaltstack(null, *after);

    // The thread has the alternate signal stack it had, and not the one that `io_run` freed.
    if before.ss_flags != after.ss_flags _exit(2);
    if !(before.ss_flags & SS_DISABLE) && before.ss_sp != after.ss_sp _exit(3);

    address := cast(*int) cast(u64) 0x1234_5678_0000;
    address.* = 1;
}

main :: () {
    child := fork();

    assert(child >= 0, "fork");

    if child == 0 {
        fault();
        _exit(1);
    }

    status: s32;

    assert(waitpid(child, *status, 0) == child, "waitpid");
    assert(status == 42 << 8, "the earlier handler did not get the fault: wait status %", status);
    print("ok\n");
}

//= stdout
//| ok
