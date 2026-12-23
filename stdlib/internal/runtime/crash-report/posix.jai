// Installs the handlers for crash signals and gives the calling thread an alternate signal stack. Fails an `assert`
// when the system refuses.
install_crash_report :: () {
    if #compile_time return;

    error := native_init();
    assert(error == 0, "native crash-handler initialization failed: %", error);
    installed = true;
}

// Gives the calling thread an alternate signal stack. Does nothing until `install_crash_report` has run.
attach_crash_stack :: () #c_call {
    if installed native_attach();
}

#scope_file
#import "Basic";

Crash_Posix :: #import "internal/bindings/crash-posix";

native_init :: Crash_Posix.portable_crash_init;
native_attach :: Crash_Posix.portable_crash_attach_thread;
