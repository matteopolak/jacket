#if OS == .WINDOWS {
    // Writes a crash dump for the exception and returns its file name, allocated with
    // `context.allocator`, or an empty string when it fails.
    //
    // - large_dump: include the whole process memory, not only the stacks.
    write_minidump :: (pExceptionInfo: *Windows_Api.EXCEPTION_POINTERS, large_dump := false) -> string {
        result := dump_native(pExceptionInfo, large_dump);
        if !result return "";
        defer free_dump_native(result);
        return copy_string(<<result);
    }

    // [write_minidump] for an untyped exception pointer.
    write_minidump :: (pExceptionInfo: *void, large_dump := false) -> string {
        return write_minidump(cast(*Windows_Api.EXCEPTION_POINTERS) pExceptionInfo, large_dump);
    }

} else {
    // Writes nothing and returns an empty string: dumps are Windows only.
    write_minidump :: (pExceptionInfo: *void, large_dump := false) -> string {
        return "";
    }

}

#scope_file
#import "Basic";

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api";

    native :: #library "debug-native/developer_tools_debug"; @native(developer)
    dump_native :: (exception: *void, full: bool) -> *string #foreign native "developer_debug_dump";
    free_dump_native :: (value: *string) #foreign native "developer_debug_free_symbols"; @FreesArgument
    set_dump_native :: (state: s32) -> s32 #foreign native "developer_debug_set_dump_state";
    latest_dump_native :: () -> *string #foreign native "developer_debug_latest_dump";
}
