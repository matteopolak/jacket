// SIGINT and SIGTERM as a flag a server polls, so Ctrl-C can end a program cleanly instead of
// killing it in the middle of a response. POSIX only: Windows has no signals to catch here, and
// `interrupted` stays false.
//
// ```jai,no_run
// Io :: #import "Extensions/Io";
//
// Io.catch_interrupts();
// Io.io_run(() {
//     while !Io.interrupted() Io.sleep(100);
// });
// ```

#scope_export

// Makes SIGINT and SIGTERM set the flag [interrupted] reads, instead of ending the process. The
// handler is installed once for the whole program; calling this again does nothing. Does nothing
// on Windows.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.catch_interrupts();
// Io.catch_interrupts(); // a second call changes nothing
// assert(!Io.interrupted());
// ```
catch_interrupts :: () {
    #if OS != .WINDOWS {
        if compare_and_swap(*interrupt_installed, 0, 1) {
            action: POSIX.sigaction_t;

            #if OS == .MACOS action.__sigaction_u.__sa_sigaction = interrupt_handler;
            else #if OS == .LINUX action.__sigaction_handler.sa_sigaction = interrupt_handler;
            else action.sa_sigaction = interrupt_handler;
            action.sa_flags = FLAG_SIGINFO;
            POSIX.sigemptyset(*action.sa_mask);

            POSIX.sigaction(SIGNAL_INT, *action, null);
            POSIX.sigaction(SIGNAL_TERM, *action, null);
        }
    }
}

// True once SIGINT or SIGTERM arrived after [catch_interrupts], or [request_interrupt] ran.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.clear_interrupt();
// assert(!Io.interrupted());
// Io.request_interrupt();
// assert(Io.interrupted());
// Io.clear_interrupt();
// ```
interrupted :: () -> bool {
    return atomic_load(*interrupt_flag) != 0;
}

// Sets the flag by hand, as a signal would (tests and programs that stop themselves). See
// [interrupted] for an example.
request_interrupt :: () {
    atomic_store(*interrupt_flag, 1);
}

// Clears the flag (tests that run several servers in one process). See [interrupted].
clear_interrupt :: () {
    atomic_store(*interrupt_flag, 0);
}

#scope_module

interrupt_flag: s32;
interrupt_installed: s32;

SIGNAL_INT :: 2;
SIGNAL_TERM :: 15;

#if OS != .WINDOWS {
    interrupt_handler :: (signal: s32, info: *POSIX.siginfo_t, secret: *void) #c_call {
        // A plain store: the handler has no context, and a word-sized store is atomic enough.
        interrupt_flag = 1;
    }
}
