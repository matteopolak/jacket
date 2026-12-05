// Installs the crash report of the running program and gives each thread the stack it reports from. The runtime
// calls both when `ENABLE_BACKTRACE_ON_CRASH` is set.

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
