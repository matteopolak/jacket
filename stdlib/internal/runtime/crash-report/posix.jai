// Installs the handlers for crash signals and gives the calling thread an alternate signal stack. Fails an `assert`
// when the system refuses.
install_crash_report :: () {
    error := native_init();
    assert(error == 0, "native crash-handler initialization failed: %", error);
}

// Gives the calling thread an alternate signal stack. Does nothing until `install_crash_report` has run.
attach_crash_stack :: () #c_call {
    native_attach();
}

#scope_file
#import "Basic";

native_runtime :: #library "../crash-native/portable_crash"; @native(embedded)
native_init :: () -> s32 #foreign native_runtime "portable_crash_init";
native_attach :: () -> s32 #foreign native_runtime "portable_crash_attach_thread";
