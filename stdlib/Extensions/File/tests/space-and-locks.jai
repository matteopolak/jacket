// test: skip_on(.WASM, reason = "disk space and file locks are not available on wasm")
// `disk_space` reports the volume a path is on, and `lock`, `try_lock` and `unlock` order programs that open the same file.
#import "Basic";
#import "String";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-space-");

    check(made);
    defer F.remove_temp_dir(*folder);

    // The numbers describe one volume: what a normal user can still use is at most what is free, which is at most the whole.
    space, failure := F.disk_space(folder.path);

    check(failure);
    assert(space.total > 0, "the volume has a size");
    assert(space.free <= space.total, "free fits in the total");
    assert(space.available <= space.free, "available fits in free");

    // A file's own path names its volume too, and a missing path is `NOT_FOUND`.
    path := F.join(folder.path, "lock.txt");

    check(F.write_text(path, "x"));

    file_space, file_failure := F.disk_space(path);

    check(file_failure);
    assert(file_space.total == space.total);

    _, missing := F.disk_space(F.join(folder.path, "missing"));

    assert(missing.error == .NOT_FOUND);

    _, empty := F.disk_space("");

    assert(empty.error == .INVALID);

    // An exclusive lock keeps every other lock out until it is released.
    first, first_failure := F.open(path, .READ_WRITE);

    check(first_failure);

    second, second_failure := F.open(path, .READ_WRITE);

    check(second_failure);

    got, lock_failure := F.try_lock(*first);

    check(lock_failure);
    assert(got, "a free file can be locked");

    got, lock_failure = F.try_lock(*second);
    check(lock_failure);
    assert(!got, "a locked file cannot be locked again");

    got, lock_failure = F.try_lock(*second, .SHARED);
    check(lock_failure);
    assert(!got, "nor shared");

    check(F.unlock(*first));

    got, lock_failure = F.try_lock(*second, .SHARED);
    check(lock_failure);
    assert(got, "an unlocked file can be locked");
    check(F.unlock(*second));

    // Shared locks go together, and a shared lock keeps an exclusive one out.
    check(F.lock(*first, .SHARED));

    got, lock_failure = F.try_lock(*second, .SHARED);
    check(lock_failure);
    assert(got, "two readers");

    check(F.unlock(*second));

    got, lock_failure = F.try_lock(*second);
    check(lock_failure);
    assert(!got, "a writer cannot join a reader");

    // Closing a stream gives up its lock.
    check(F.close(*first));

    check(F.lock(*second));
    check(F.close(*second));

    // Whoever gets the lock next sees everything written under it.
    writer, writer_failure := F.open(path, .REPLACE);

    check(writer_failure);
    check(F.lock(*writer));
    check(F.write(*writer, "written under the lock"));
    check(F.unlock(*writer));

    contents, contents_failure := F.read_text(path);

    check(contents_failure);
    assert(contents == "written under the lock", "%", contents);
    check(F.close(*writer));

    // A closed stream has nothing to lock.
    bad := F.lock(*first);

    assert(bad.error == .INVALID);
}

//= exit 0
