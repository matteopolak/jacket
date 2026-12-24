// Whether the Windows crash handler runs on its own thread. It is always `false`: the handler runs on the crashing thread.
// Sources: [@jblow-stream-2021-03-25-compiler-stuff, 3:54:24]
CRASH_HANDLER_USE_SEPARATE_THREAD :: false;

// The procedure `init` and `enable_signal_handler` call when the program crashes. `trace` holds one line, the address
// of the faulting instruction in hexadecimal, not a symbolized stack. While it is `null` the handler prints that line to
// standard error.
// Sources: [@jblow-stream-2021-10-05-compiler-go-brrrrrrrr, 2:20:00], [@jblow-stream-2019-10-01-csi-compiler-source-improvement, 1:55:31], [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 1:41:50]
crash_handler: (trace: [] string);

// What to do after a failed assert: `Ignore` it from now on, `Debug` to stop in the debugger, or `Abort`.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:33], [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:20:14], [@jblow-stream-2020-01-08-morning-movement-debugging, 1:30:26]
Assert_Response :: enum {
    Ignore :: 0;
    Debug :: 1;
    Abort :: 2;
}

// The exit codes the runtime reports: `Abort` is what [abort] uses by default, and `Assert` follows an aborted assert.
// Sources: [@jblow-stream-2021-03-24-winning-weissman-trophy, 0:28:53], [@jblow-stream-2020-12-04-fix-game-improve-compiler-libraries, 2:20:14], [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 2:25:31]
Exit_Code :: enum s32 {
    Success :: 0;
    Failure :: 1;
    Abort :: 2;
    Assert :: 3;
    Exception :: 4;
}

// What the crash handler writes when the program crashes: nothing, a small dump or a full one.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:09:32]
Minidump_State :: enum {
    None;
    Mini;
    Full;
}

#load "assert-storage.jai";
