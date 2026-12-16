// `file_truncate` sets a file's length and `file_sync` pushes it to the device; both go through the same open `File`.
#import "Basic";
#import "String";
F :: #import "File";
O :: #import "Extensions/File_Ops";
E :: #import "Extensions/Environment";

length_of :: (path: string) -> s64 {
    file, ok := F.file_open(path);

    assert(ok);
    defer F.file_close(*file);
    length, success := F.file_length(file);

    assert(success);

    return length;
}

main :: () {
    path := tprint("%/jai-file-ops-truncate.bin", E.temp_directory());

    defer F.file_delete(path);

    // Shrinking drops the tail, and bytes still buffered in the file are written before the cut.
    file, ok := F.file_open(path, for_writing = true);

    assert(ok);
    assert(F.file_write(*file, "hello world"));
    assert(O.file_truncate(file, 5));
    assert(O.file_sync(file));
    F.file_close(*file);

    text, read_ok := F.read_entire_file(path);

    assert(read_ok && text == "hello");
    free(text);

    // Growing fills the new bytes with zeros.
    file, ok = F.file_open(path, for_writing = true, keep_existing_content = true);
    assert(ok);
    assert(O.file_truncate(file, 8));
    F.file_close(*file);

    text, read_ok = F.read_entire_file(path);
    assert(read_ok && text.count == 8);
    assert(slice(text, 0, 5) == "hello" && text[5] == 0 && text[6] == 0 && text[7] == 0);
    free(text);

    // Every length is exactly the length asked for, from empty to past a few blocks.
    file, ok = F.file_open(path, for_writing = true, keep_existing_content = true);
    assert(ok);

    for length: s64.[0, 1, 4095, 4096, 4097, 100000, 3, 0] {
        assert(O.file_truncate(file, length));
        assert(O.file_sync(file));
        assert(length_of(path) == length);
    }

    // The write position is left where it was: writing after a cut starts there, not at the new end.
    assert(F.file_write(*file, "abcdef"));
    assert(O.file_truncate(file, 3));
    assert(F.file_write(*file, "Z"));
    F.file_close(*file);

    text, read_ok = F.read_entire_file(path);
    assert(read_ok && text.count == 7);
    assert(slice(text, 0, 3) == "abc" && text[3] == 0 && text[4] == 0 && text[5] == 0 && text[6] == #char "Z");
    free(text);

    // Failures are reported, not stopped on: a closed file, a negative length and a file opened only for reading.
    closed: F.File;

    assert(!O.file_truncate(closed, 0));
    assert(!O.file_sync(closed));

    file, ok = F.file_open(path);
    assert(ok);
    assert(!O.file_truncate(file, -1));
    assert(!O.file_truncate(file, 0));
    assert(O.file_sync(file));
    F.file_close(*file);
    assert(length_of(path) == 7);
    print("ok\n");
}

//= stdout
//| ok
