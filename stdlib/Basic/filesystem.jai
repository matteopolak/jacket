// The current working directory of the program, as an absolute path in a new string from `context.allocator` that the caller frees.
//
// Relative paths given to the file procedures are resolved against it. The path uses the system's own separators. The
// system cannot give the directory (it was deleted while the program was in it, or it cannot be searched) the result is the
// empty string, which no working directory is, and there is nothing to free.
//
// ```jai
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
    capacity: s64 = 256;

    while true {
        memory := cast(*u8) alloc(capacity);

        assert(memory != null);

        if Posix_Api_Files.getcwd(memory, cast(Posix_Api_Types.size_t) capacity) {
            result := copy_string(to_string(memory));
            free(memory);
            return result;
        }

        error := Posix_Api_Errno.errno();

        free(memory);
        if error != cast(Posix_Api_Errno.OS_Error_Code) Posix_Api_Errno.ERANGE return "";

        assert(capacity <= 0x3fffffffffffffff);
        capacity *= 2;
    }

    return "";
}

// Makes `s` the working directory of the whole program, for every thread, and returns whether it worked. A missing path, a
// file, a directory without permission to enter, an empty path and a path with a NUL byte give `false` and change nothing.
//
// ```jai
// assert(!set_working_directory("jai-doc-no-such-directory/inner"));
// ```
// Sources: [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:30:50], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:59], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:45:53]
set_working_directory :: (s: string) -> bool {
    if !Native_Path.is_valid(s) return false;
    name := to_c_string(s);
    defer free(name);
    return Posix_Api_Files.chdir(name) == 0;
}

// Ends the program now with `status` as its exit code. Deferred statements and cleanup do not run.
//
// ```jai,no_run
// exit(1);
// ```
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:18], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:40:15], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:01]
exit :: (status: s32) {
    c_exit(status);
}

// Pauses the calling thread for at least `milliseconds`.
//
// ```jai
// sleep_milliseconds(1);
// ```
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:10:53], [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 1:41:58], [@jblow-stream-2019-09-04-compiler-programming-this-going-be-stand, 2:05:39]
sleep_milliseconds :: (milliseconds: s32) {
    assert(milliseconds >= 0);
    remaining: Posix_Api_Types.timespec;
    remaining.tv_sec = milliseconds / 1000;
    remaining.tv_nsec = cast(type_of(remaining.tv_nsec)) (milliseconds % 1000) * 1000000;
    while Posix_Api_Time.nanosleep(*remaining, *remaining) != 0 {
        assert_text(Posix_Api_Errno.errno() == cast(Posix_Api_Errno.OS_Error_Code) Posix_Api_Errno.EINTR, "nanosleep failed");
    }
}

#scope_file
Posix_Api_Errno :: #import "internal/bindings/posix/errno";
Posix_Api_Files :: #import "internal/bindings/posix/files";
Posix_Api_Time :: #import "internal/bindings/posix/time";
Posix_Api_Types :: #import "internal/bindings/posix/types";
Native_Path :: #import "internal/native-path";

#import "internal/libc";
