// test: only(.IOS) check_only
// The modules an app uses besides UIKit compile for iOS: the C library's POSIX declarations, threads, time, files, the
// file helpers and the allocator. A program that reads a file, starts a thread and asks the time is the check.
#import "Basic";
#import "POSIX";
#import "Thread";
#import "File";
#import "File_Utilities";

worker :: (thread: *Thread) -> s64 {
    return 1;
}

main :: () {
    thread: Thread;

    thread_init(*thread, worker);
    thread_start(*thread);
    thread_is_done(*thread, -1);
    thread_deinit(*thread);

    started := current_time_monotonic();
    _, found := read_entire_file("/no/such/file");

    assert(!found);
    assert(errno() == ENOENT);
    assert(to_float64_seconds(current_time_monotonic() - started) >= 0);

    information: stat_t;

    assert(stat("/", *information) == 0);
    assert(file_exists("/"));
}

//= exit 0
