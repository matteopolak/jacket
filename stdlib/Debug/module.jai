// Crash and assert reporting, stack traces and debugger control.
//
// - [init] installs the crash handler and an assert handler that prints the failure and, with
//   `USE_GRAPHICS`, asks in a dialog whether to retry, ignore or abort.
// - [backtrace] returns the current stack, symbolized; free it with [free_backtrace].
// - [is_debugger_present], [attach_to_debugger], [breakpoint] and [break_once] work with a debugger.
//
// ```jai,only(linux, macos, windows) no_run
// init();
// trace := backtrace();
// defer free_backtrace(trace);
// for trace print("%\n", it);
// ```

#module_parameters(
    // Reports a failed assert in an interactive window, not only on the console.
    // Sources: [@kevinw/peel-c94c182cff8, src/host.jai:387], [@piggybankstudios/myjai, build.jai:122]
    USE_GRAPHICS := true
);

using,only(CRASH_HANDLER_USE_SEPARATE_THREAD, crash_handler, Assert_Response, Exit_Code, Minidump_State, ignored_asserts) #import,file "state.jai";

#load "debug-report-mode.jai";
#if OS == .MACOS || OS == .LINUX || OS == .WINDOWS #load "debug-native.jai";
#if OS == .MACOS || OS == .LINUX || OS == .WINDOWS #load "debug-lifecycle.jai";
#if OS == .MACOS || OS == .LINUX || OS == .WINDOWS #load "debug-assertions.jai";

#if OS == .WINDOWS && CRASH_HANDLER_USE_SEPARATE_THREAD {
    // Does nothing: the crash handler runs on the crashing thread.
    // Sources: [@jblow-stream-2021-03-25-compiler-stuff, 3:54:24]
    init_crash_handler_thread :: () {
        // The alternate declaration promises no initialization effect.
    }
}

#if OS == .ANDROID || OS == .WASM {
    // Returns false: there is no debugger to detect on this target.
    // Sources: [@rluba/cluster, examples/http_server.jai:13]
    is_debugger_present :: inline () -> bool {
        return debugger_attached();
    }
}

#scope_module

#if OS == .ANDROID || OS == .WASM {
    // Returns false: there is no debugger to detect on this target.
    debugger_attached :: () -> bool {
        return false;
    }
}
