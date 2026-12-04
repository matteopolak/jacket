// Installs the handlers for crash signals and gives the calling thread an alternate signal
// stack. Fails an `assert` when the system refuses.
init :: () {
    error := native_init();
    assert(error == 0, "native crash-handler initialization failed: %", error);
}

// Gives the calling thread an alternate signal stack. Does nothing until `init` has run.
attach_thread :: () #c_call {
    native_attach();
}

// The signal handler [init] installs: prints the report, then re-raises `sig` with the default
// action.
// Sources: [@gmoshkin/dotfiles, jai/modules/My_Crash_Handler/macos.jai:19]
handle_signal :: (sig: s32, info: *siginfo_t, secret: *void) #c_call {
    native_handle(sig, info, secret);
}

#scope_file
#import "Basic";

native_runtime :: #library "../internal/runtime/crash-native/portable_crash"; @native(embedded)
native_init :: () -> s32 #foreign native_runtime "portable_crash_init";
native_attach :: () -> s32 #foreign native_runtime "portable_crash_attach_thread";
native_handle :: (sig: s32, info: *void, secret: *void) #foreign native_runtime "portable_crash_handle";
