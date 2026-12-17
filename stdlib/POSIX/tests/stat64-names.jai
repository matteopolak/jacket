// test: only(.LINUX)
// `stat64` is the function and `stat64_t` the record it fills, as `stat` and `stat_t` are.
#import "Basic";
#import "File";
P :: #import "POSIX";

main :: () {
    name := "posix-stat64-names.tmp\0";
    name.count -= 1;
    assert(write_entire_file(name, "twelve bytes"), "the file is written");
    defer file_delete(name);

    info: P.stat64_t;
    result := P.stat64(name.data, *info);

    assert(result == 0, "stat64 succeeds");
    assert(info.st_size == 12, "the size is the file's");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
