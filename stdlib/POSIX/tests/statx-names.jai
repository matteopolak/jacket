// test: only(.LINUX)
// `statx` is the function and `statx_t` the record it fills, as `stat` and `stat_t` are.
#import "Basic";
#import "File";
P :: #import "POSIX";

main :: () {
    name := "posix-statx-names.tmp\0";
    name.count -= 1;
    assert(write_entire_file(name, "twelve bytes"), "the file is written");
    defer file_delete(name);

    info: P.statx_t;
    result := P.statx(P.AT_FDCWD, name.data, 0, P.STATX_SIZE, *info);

    assert(result == 0, "statx succeeds");
    assert(info.stx_mask & P.STATX_SIZE != 0, "the size is reported");
    assert(info.stx_size == 12, "the size is the file's");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
