// test: skip_on(.WASM, reason = "starts threads")
// Saves share folders. Deleting one does not take the folder away from a save that is being written
// beside it, and a folder that holds nothing gives way to a save of its name.
#import "Basic";
#import "Thread";
Files :: #import "Extensions/File";
Storage :: #import "Extensions/Storage"(NAME = "storage-test-shared-folders");

ROUNDS :: 1_000;

stop: bool;

churn :: (thread: *Thread) -> s64 {
    while !stop {
        assert(Storage.save("d/other", cast([] u8) "x") == .NONE, "the other thread's save failed");
        Storage.delete("d/other");
        reset_temporary_storage();
    }

    return 0;
}

main :: () {
    thread: Thread;

    assert(thread_init(*thread, churn));
    thread_start(*thread);

    for 1..ROUNDS {
        error := Storage.save("d/mine", cast([] u8) "precious");
        assert(error == .NONE, "round %: %", it, error);
        assert(Storage.delete("d/mine") == .NONE);
        reset_temporary_storage();
    }

    stop = true;
    while !thread_is_done(*thread, -1) {}

    thread_deinit(*thread);

    folder := Files.join(Files.config_directory(), "storage-test-shared-folders");

    // A delete leaves the folders, whatever the timing above: another save may be on its way into them.
    assert(Storage.save("deep/er/one", cast([] u8) "1") == .NONE);
    assert(Storage.delete("deep/er/one") == .NONE);
    assert(Files.is_directory(Files.join(folder, "deep/er")), "a delete removed a folder");

    // Nothing is left under `d` or `deep`, so each name is free for a save.

    for string.["wide/first/one", "wide/second/two", "wide/third/three"] {
        assert(Storage.save(it, cast([] u8) "1") == .NONE);
        assert(Storage.delete(it) == .NONE);
    }

    for string.["d", "deep", "wide"] {
        assert(Storage.save(it, cast([] u8) "file") == .NONE, "% did not give way", it);
        assert(Storage.save(tprint("%/under", it), .[]) == .BAD_NAME);
        assert(Storage.delete(it) == .NONE);
    }

    // A save that was killed leaves its temporary file behind. That is not a save either.
    assert(Storage.save("killed/deeper/slot", cast([] u8) "1") == .NONE);
    assert(Storage.delete("killed/deeper/slot") == .NONE);
    assert(!Files.failed(Files.write_all(Files.join(folder, "killed/deeper/slot.part0123456789ab"), cast([] u8) "half")));
    assert(Storage.save("killed", cast([] u8) "file") == .NONE, "the folder of a killed save did not give way");
    assert(Storage.delete("killed") == .NONE);

    // A folder with a save in it does not.
    assert(Storage.save("d/kept", cast([] u8) "1") == .NONE);
    assert(Storage.save("d", .[]) == .BAD_NAME);
    assert(Storage.delete("d/kept") == .NONE);
    print("ok\n");
}

//= stdout
//| ok
