// Private normal-runtime shutdown; the public crash facade has no fini export.
#assert OS == .WINDOWS;

fini :: () {
    error := native_finish();
    assert(error == 0, "Windows exception-handler shutdown failed: %", error);
    State.symbols_ready = false;
}

#scope_file
#import "Basic";
State :: #import "internal/runtime/crash-state";

native_runtime :: #library "../crash-native/platform_io_windows_crash"; @native(runtime,windows)
native_finish :: () -> u32 #foreign native_runtime "platform_io_windows_crash_finish";
