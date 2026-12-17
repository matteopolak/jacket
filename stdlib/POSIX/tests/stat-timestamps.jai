// test: only(.LINUX,.MACOS)
// The times of a `stat_t` are timestamps: `st_mtime.tv_sec` is the seconds of the modification time and
// `st_mtime` lies over the same bytes as `st_mtim` (Linux) or `st_mtimespec` (macOS).
#import "Basic";
#import "File";
#import "POSIX";

main :: () {
    name := "posix-stat-timestamps.tmp";

    assert(write_entire_file(name, "x"), "write_entire_file");
    defer file_delete(name);

    info: stat_t;

    assert(stat(temp_c_string(name), *info) == 0, "stat");

    #if OS == .MACOS then stamp := info.st_mtimespec;
    else stamp := info.st_mtim;

    assert(info.st_mtime.tv_sec == stamp.tv_sec, "seconds");
    assert(info.st_mtime.tv_nsec == stamp.tv_nsec, "nanoseconds");
    assert(info.st_mtime.tv_sec > 1000000000, "a recent time");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
