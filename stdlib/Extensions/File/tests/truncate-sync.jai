// `truncate` sets a file's length and `sync` pushes it to the device; both go through the same open stream.
#import "Basic";
#import "String";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

length_of :: (path: string) -> s64 {
    info, failure := F.stat(path);

    check(failure);

    return info.size;
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-truncate-");

    check(made);
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "t.bin");

    // Shrinking drops the tail, and bytes still buffered in the stream are written before the cut.
    file, failure := F.open(path, .REPLACE);

    check(failure);
    check(F.write_string(*file, "hello world"));
    check(F.truncate(*file, 5));
    check(F.sync(*file));
    check(F.close(*file));

    text, read_failure := F.read_text(path);

    check(read_failure);
    assert(text == "hello");
    free(text);

    // Growing fills the new bytes with zeros.
    file, failure = F.open(path, .READ_WRITE);
    check(failure);
    check(F.truncate(*file, 8));
    check(F.close(*file));

    text, read_failure = F.read_text(path);
    check(read_failure);
    assert(text.count == 8 && text[5] == 0 && text[6] == 0 && text[7] == 0);
    assert(text[0] == #char "h" && text[4] == #char "o");
    free(text);

    // Every length is exactly the length asked for, from empty to past a few blocks.
    file, failure = F.open(path, .READ_WRITE);
    check(failure);

    for length: s64.[0, 1, 4095, 4096, 4097, 100000, 3, 0] {
        check(F.truncate(*file, length));
        check(F.sync(*file));
        assert(length_of(path) == length);
        assert(F.size(*file) == length);
    }

    // The write position is left where it was: writing after a cut starts there, not at the new end.
    check(F.write_string(*file, "abcdef"));
    check(F.truncate(*file, 3));
    check(F.write_string(*file, "Z"));
    check(F.close(*file));

    text, read_failure = F.read_text(path);
    check(read_failure);
    assert(text.count == 7);
    assert(slice(text, 0, 3) == "abc" && text[3] == 0 && text[4] == 0 && text[5] == 0 && text[6] == #char "Z");
    free(text);

    // Failures are reported: a closed stream, a negative length and a stream opened only for reading.
    closed: F.Stream;

    assert(F.truncate(*closed, 0).error == .INVALID);
    assert(F.sync(*closed).error == .INVALID);

    file, failure = F.open(path);
    check(failure);
    assert(F.truncate(*file, -1).error == .INVALID);
    assert(F.truncate(*file, 0).error == .INVALID);
    check(F.sync(*file));
    check(F.close(*file));
    assert(length_of(path) == 7);

    // A folder can be synced; one that is missing cannot.
    check(F.sync_directory(folder.path));
    assert(F.sync_directory(F.join(folder.path, "no-such-folder")).error == .NOT_FOUND);
    print("ok\n");
}

//= stdout
//| ok
