// Installs the crash report of the running program and gives each thread the stack it reports from. The runtime
// calls both when `ENABLE_BACKTRACE_ON_CRASH` is set. Compile-time code gets neither: the compiler reports its
// crashes, and the handler of a program built for another system cannot run in the compiler.

#if OS == .WINDOWS {
    #load "windows.jai";
} else #if OS == .ANDROID {
    // Android's own crash dumper writes the signal, the registers and the stack to the system log, so nothing is
    // installed and a thread gets no alternate stack from here.
    install_crash_report :: () {}

    attach_crash_stack :: () #c_call {}
} else {
    #load "posix.jai";
}

#scope_module
// Whether `install_crash_report` has run. An interpreted program never installs a handler: the compiler reports its
// crashes, and has no handler for a program of another system.
installed: bool;
