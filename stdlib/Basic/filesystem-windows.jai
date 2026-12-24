// The current working directory of the program, as an absolute path in a new string from `context.allocator` that the caller frees.
//
// Relative paths given to the file procedures are resolved against it. The path uses the system's own separators. The
// system cannot give the directory the result is the empty string, which no working directory is, and there is nothing to
// free. Not available on wasm.
//
// ```jai,skip_on(wasm)
// original := get_working_directory();
// defer free(original);
// assert(original.count > 0);
//
// assert(set_working_directory("."));
// same := get_working_directory();
// assert(same == original);
// free(same);
// ```
// Sources: [@valigo-2026-06-16-power-simplicity-jai, 0:01:06], [@jblow-stream-2025-07-14-compiler-game-programming, 0:35:19], [@jblow-stream-2023-06-13-compiler-de-buge, 0:26:00]
get_working_directory :: () -> result: string {
    capacity: u32 = 256;

    while true {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        assert(buffer != null);
        count := Windows_Api.GetCurrentDirectoryW(capacity, buffer);
        if count == 0 {
            free(buffer);
            return "";
        }

        if count < capacity {
            result, ok := Text.from_utf16(buffer, cast(s32) count);
            free(buffer);
            if !ok return "";
            return result;
        }

        free(buffer);
        assert(count <= 0x7fffffff);
        capacity = count;
    }

    return "";
}

// Makes `s` the working directory of the whole program, for every thread, and returns whether it worked. A missing path, a
// file, a directory without permission to enter, an empty path and a path with a NUL byte give `false` and change nothing.
//
// ```jai,skip_on(wasm)
// assert(!set_working_directory("jai-doc-no-such-directory/inner"));
// ```
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:30:50], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:59], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:45:53]
set_working_directory :: (s: string) -> bool {
    name := Text.to_utf16(s);
    if !name return false;
    defer free(name);
    return Windows_Api.SetCurrentDirectoryW(name) != 0;
}

// Ends the program now with `status` as its exit code. Deferred statements and cleanup do not run.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:18], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:40:15], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:01]
exit :: (status: s32) {
    if End_Restore.on_end End_Restore.on_end();

    Windows_Api.ExitProcess(cast,no_check(u32) status);
}

// Pauses the calling thread for at least `milliseconds`.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:10:53], [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 1:41:58], [@jblow-stream-2019-09-04-compiler-programming-this-going-be-stand, 2:05:39]
sleep_milliseconds :: (milliseconds: s32) {
    assert(milliseconds >= 0);
    Windows_Api.Sleep(cast(u32) milliseconds);
}

#scope_file
End_Restore :: #import "internal/end-restore";
Windows_Api :: #import "internal/bindings/windows-api/kernel";
Text :: #import "internal/files/windows-text";
