// test: skip_on(.WASM, reason = "wasm has no processes or file locks")
// test: skip_on(.WINDOWS, reason = "the program starts sleep")
// A program started while a file is open does not keep it open: closing the file here gives up its lock.
#import "Basic";
#import "Process";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-inherit-");

    check(made);
    defer F.remove_temp_dir(*folder);

    for mode: F.Open_Mode.[.CREATE_NEW, .READ_WRITE, .APPEND, .REPLACE] {
        file, failure := F.open(F.join(folder.path, "lock.txt"), mode);

        check(failure);
        check(F.lock(*file));

        child: Process;

        assert(create_process(*child, "sleep", "60"));

        defer {
            kill_process(*child);
            deinit(*child);
        }

        check(F.close(*file));

        again, again_failure := F.open(F.join(folder.path, "lock.txt"), .READ_WRITE);

        check(again_failure);

        got, lock_failure := F.try_lock(*again);

        check(lock_failure);
        assert(got, "% is still open in the child", mode);
        check(F.close(*again));
    }
}

//= exit 0
