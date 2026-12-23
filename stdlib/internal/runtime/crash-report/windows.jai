// Loads the symbols for stack traces and installs the exception filter. Fails an `assert` when setup fails.
install_crash_report :: () {
    if #compile_time return;

    error := native_prepare(State.own_process);

    assert(error == 0, "Windows exception-handler initialization failed: %", error);
    State.symbols_ready = true;
    native_install(cast(*void) Crash.handle_exception);
    installed = true;
}

// Reserves stack for the handler on the calling thread. Does nothing until `install_crash_report` has run.
attach_crash_stack :: () #c_call {
    if installed native_attach();
}

#scope_file
#import "Basic";
Crash :: #import "Runtime_Support_Crash_Handler";
State :: #import "internal/runtime/crash-state";

Crash_Windows :: #import "internal/bindings/crash-windows";

// The static runtime calls DbgHelp; a program that links with /NODEFAULTLIB must name it.
dbghelp :: #system_library,link_always "dbghelp"; @native(external)
native_prepare :: Crash_Windows.platform_io_windows_crash_prepare;
native_install :: Crash_Windows.platform_io_windows_crash_install;
native_attach :: Crash_Windows.platform_io_windows_crash_attach_thread;
