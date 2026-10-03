// The signal handler the runtime installs: prints the report, then re-raises `sig` with the default
// action.
// Sources: [@gmoshkin/dotfiles, jai/modules/My_Crash_Handler/macos.jai:19]
handle_signal :: (sig: s32, info: *siginfo_t, secret: *void) #c_call {
    native_handle(sig, info, secret);
}

#scope_file

native_runtime :: #library "../internal/runtime/crash-native/portable_crash"; @native(embedded)
native_handle :: (sig: s32, info: *void, secret: *void) #foreign native_runtime "portable_crash_handle";
