// test: skip_on(.WASM, reason = "memory mapping is not available on wasm")
// Memory mapping: read-only views, writable views that reach the file, empty files, and double release.
#import "Basic";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-mapping-");

    check(made);
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "m.txt");

    check(F.write_text(path, "mapped text"));

    mapping, failure := F.map(path);

    check(failure);
    assert(mapping.data.count == 11 && mapping.data[0] == #char "m" && mapping.data[10] == #char "t");
    check(F.unmap(*mapping));
    assert(mapping.data.count == 0);
    check(F.unmap(*mapping)); // a second release is harmless

    // A writable view changes the file.
    mapping, failure = F.map(path, writable = true);
    check(failure);
    mapping.data[0] = #char "M";
    check(F.flush_mapping(*mapping));
    check(F.unmap(*mapping));

    text, read_failure := F.read_text(path);

    check(read_failure);
    assert(text == "Mapped text");
    free(text);

    // An empty file maps to nothing and needs no release; a missing one fails.
    empty := F.join(folder.path, "empty");

    check(F.write_text(empty, ""));
    mapping, failure = F.map(empty);
    check(failure);
    assert(mapping.data.count == 0);
    check(F.unmap(*mapping));

    _, failure = F.map(F.join(folder.path, "nope"));
    assert(failure.error == .NOT_FOUND);
    print("ok\n");
}

//= stdout
//| ok
