#import "Basic";
F :: #import "File";

// A read at the end of a file gives nothing; once the file has grown, the next read gives what was added.
main :: () {
    path := "read-past-end-target";

    assert(F.write_entire_file(path, "one"));
    defer assert(F.file_delete(path));

    file, opened := F.file_open(path);

    assert(opened);
    defer F.file_close(*file);

    writer, writable := F.file_open(path, for_writing = true, keep_existing_content = true);

    assert(writable);
    defer F.file_close(*writer);

    buffer: [16] u8;
    success, count := F.file_read(file, buffer.data, buffer.count);

    assert(success && count == 3);
    success, count = F.file_read(file, buffer.data, buffer.count);
    assert(success && count == 0);

    length, measured := F.file_length(writer);

    assert(measured && F.file_set_position(writer, length));
    assert(F.file_write(*writer, "two"));
    assert(F.file_flush(writer));

    success, count = F.file_read(file, buffer.data, buffer.count);
    assert(success && count == 3 && to_string(buffer.data, count) == "two", "read % bytes of what was added", count);
    print("ok\n");
}

// Ours: reading a file that another handle adds to
//= stdout
//| ok
