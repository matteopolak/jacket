// Prints the stack described by `ctx` to standard error, skipping the first `skips` frames.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:15:10], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:44:09]
backtrace :: (ctx: *CONTEXT, skips: s32) #no_context {
    native_backtrace(ctx, skips, State.own_process);
}

// The exception filter the runtime installs: prints the report, then lets the exception end the
// program.
// Sources: [@yasinkaraaslan/gaco, Gaco/backends/d3d11.jai:1540]
handle_exception :: (using pExceptionInfo: *EXCEPTION_POINTERS) -> s32 #c_call {
    return native_handle(pExceptionInfo, *State.saved_context, State.own_process);
}

#scope_file
State :: #import "internal/runtime/crash-state";

native_runtime :: #library "../internal/runtime/crash-native/platform_io_windows_crash"; @native(runtime,windows)
native_backtrace :: (ctx: *void, skips: s32, process: *void) #foreign native_runtime "platform_io_windows_crash_backtrace";
native_handle :: (info: *void, snapshot: *void, process: *void) -> s32 #foreign native_runtime "platform_io_windows_crash_handle";
