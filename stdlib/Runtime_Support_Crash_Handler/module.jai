// The signal handler and exception filter that print the signal or exception, the faulting address and a native
// stack trace to standard error when the program crashes, then let the crash end the program as it would have,
// with the C types and constants they use. The runtime installs them when `ENABLE_BACKTRACE_ON_CRASH` is set.
//
// Format sources: [@spec-opengroup-posix-signal-h], [@spec-microsoft-winnt-h]
//
// ```jai,only(linux, macos, windows)
// init();
// ```

#if OS == .WINDOWS {
    #assert CPU == .X64 || CPU == .ARM64, "the Windows crash handler requires x64 or ARM64";

    #load "windows-crash-types.jai";
    #load "windows-crash-handler.jai";
} else #if OS == .ANDROID {
    // Android's own crash dumper writes the signal, the registers and the stack to the system log, so this
    // module declares nothing there.
} else {
    #assert OS == .MACOS || OS == .LINUX, "native crash diagnostics support Windows x64/arm64, Linux and macOS";

    #load "crash-types.jai";
    #load "crash-handler.jai";
}

// Installs the crash handlers in this process, as the runtime does at start-up when
// `ENABLE_BACKTRACE_ON_CRASH` is set. Calling it again leaves the handlers in place. Does nothing on Android, whose own
// crash dumper reports the crash.
// Sources: [@focus-editor/focus, modules/Runtime_Support.jai:444]
init :: () {
    #if OS != .ANDROID Crash.install_crash_report();
}

#scope_file
Crash :: #import "internal/runtime/crash-report";
