// Two names that a file system may read as one save: what each platform does with them.
// test: skip_on(.WASM, reason = "without a web page there is nowhere to save")
#import "Basic";
Storage :: #import "Extensions/Storage"(NAME = "storage-test-same-names");

main :: () {
    // Windows and macOS compare names without regard to case.
    check_pair("Case.txt", "case.txt", #ifx OS == .WINDOWS || OS == .MACOS then 1 else 2);
    // macOS also reads a composed letter and the letter followed by a combining mark as one.
    check_pair("caf\u00e9", "cafe\u0301", #ifx OS == .MACOS then 1 else 2);
    print("ok\n");
}

// Saves under both names and checks how many saves that made.
check_pair :: (first: string, second: string, saves: int) {
    Storage.delete(first);
    Storage.delete(second);

    saved := Storage.save(first, cast([] u8) "first");

    assert(saved == .NONE, "saving %: %", first, saved);
    saved = Storage.save(second, cast([] u8) "second");
    assert(saved == .NONE, "saving %: %", second, saved);

    names, listed := Storage.list();

    defer Storage.free_names(names);
    assert(listed == .NONE && names.count == saves, "% and % are % saves here: % %", first, second, saves, listed, names);

    bytes, loaded := Storage.load(first);

    defer array_free(bytes);
    assert(loaded == .NONE && cast(string) bytes == ifx saves == 1 then "second" else "first", "% holds %", first, cast(string) bytes);

    for names {
        deleted := Storage.delete(it);

        assert(deleted == .NONE, "deleting %: %", it, deleted);
    }
}

//= stdout
//| ok
