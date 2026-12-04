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
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:515], [@sogocze/jails, build.jai:70], [@ivo-balbaert/the_way_to_jai, examples/27/27.4_del_dirs.jai:19]
get_working_directory :: () -> result: string {
    capacity: s64 = 256;

    while true {
        memory := cast(*u8) alloc(capacity);

        assert(memory != null);

        if Posix_Api.getcwd(memory, cast(Posix_Api.size_t) capacity) {
            result := copy_string(to_string(memory));
            free(memory);
            return result;
        }

        error := Posix_Api.errno();

        free(memory);
        if error != cast(Posix_Api.OS_Error_Code) Posix_Api.ERANGE return "";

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
// Sources: [@corruptmemory/jai-wayland, first.jai:12], [@kujukuju/kodajai, input_poll_tests.jai:22], [@orangelightning219/jai-modules, assimp/generate.jai:22]
set_working_directory :: (s: string) -> bool {
    if !Native_Path.is_valid(s) return false;
    name := to_c_string(s);
    defer free(name);
    return Posix_Api.chdir(name) == 0;
}

// Ends the program now with `status` as its exit code. Deferred statements and cleanup do not run.
//
// ```jai,no_run
// exit(1);
// ```
// Sources: [@corruptmemory/jai-wayland, first.jai:116], [@dinkelspiel/lavender, tests/run.jai:36], [@demonkingswarn/dix, example.jai:7]
exit :: (status: s32) {
    c_exit(status);
}

// Pauses the calling thread for at least `milliseconds`.
//
// ```jai
// sleep_milliseconds(1);
// ```
// Sources: [@mimhufford/adventofcode, 2022/2022.jai:30], [@konnortimmons1297/code_searcher, code_search.jai:323], [@gorevojd/my-jai-name, module.jai:203]
sleep_milliseconds :: (milliseconds: s32) {
    assert(milliseconds >= 0);
    remaining: Posix_Api.timespec;
    remaining.tv_sec = milliseconds / 1000;
    remaining.tv_nsec = cast(type_of(remaining.tv_nsec)) (milliseconds % 1000) * 1000000;
    while Posix_Api.nanosleep(*remaining, *remaining) != 0 {
        assert(Posix_Api.errno() == cast(Posix_Api.OS_Error_Code) Posix_Api.EINTR, "nanosleep failed");
    }
}

#scope_file
Posix_Api :: #import "internal/bindings/posix-api";
Native_Path :: #import "internal/native-path";

#import "internal/libc";
