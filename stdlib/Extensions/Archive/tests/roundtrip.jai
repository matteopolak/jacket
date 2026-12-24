#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Archive";

roundtrip :: (t: *Test) {
    items := Archive_Item.[.{ name = "hello.txt", data = cast([] u8) "hello hello hello", method = .DEFLATE }];

    for format: Archive_Format.[.ZIP, .TAR, .TAR_GZIP] {
        bytes, error := encode_archive(items, format);

        assert(error.kind == .NONE);
        archive, failure := read_archive(bytes, format);

        assert(failure.kind == .NONE && archive.entries.count == 1, tprint("%: % % at %", format, failure.kind, failure.message, failure.offset));
        value, err := read_entry(*archive, 0);

        assert(err.kind == .NONE && cast(string) value.bytes == "hello hello hello");
        free(*value);
        free(*archive);
        free(bytes.data);
    }

    print("ok\n");
} @test

zip64_count :: (t: *Test) {
    items: [] Archive_Item = .{ 65535, alloc(65535 * size_of(Archive_Item)) };

    defer free(items.data);
    for *items it.* = .{ name = "x" };

    bytes, error := encode_archive(items, .ZIP);

    require(error.kind == .NONE);
    defer free(bytes.data);
    // The count sentinel requires both a ZIP64 end record and a locator.
    expect(bytes[bytes.count - 22 - 20] == 0x50 && bytes[bytes.count - 22 - 20 + 2] == 6);
    expect(bytes[bytes.count - 22 + 8] == 255 && bytes[bytes.count - 22 + 9] == 255);
    a, e := read_archive(bytes, .ZIP);

    require(e.kind == .NONE);
    expect(a.entries.count == items.count);
    free(*a);

    // 65535 entries still fit the classic end record, and other writers stop there: no ZIP64 records.
    classic := classic_end(bytes);

    defer array_free(classic);
    classic.count -= 56 + 20 + 22;
    end := bytes.count - 22;
    record := end - 20 - 56;

    for 0..21 array_add(*classic, bytes[end + it]);

    end = classic.count - 22;

    for 0..1 {
        classic[end + 8 + it] = 255;
        classic[end + 10 + it] = 255;
    }

    for 0..3 {
        classic[end + 12 + it] = bytes[record + 40 + it];
        classic[end + 16 + it] = bytes[record + 48 + it];
    }

    b, failure := read_archive(classic, .ZIP);

    require(failure.kind == .NONE, failure.message);
    expect(b.entries.count == items.count);
    free(*b);
} @test @timeout(60)

classic_end :: (bytes: [] u8) -> [..] u8 {
    copy: [..] u8;
    array_add(*copy, ..bytes);
    return copy;
}

// A writer that streams (`zip - -`) adds the ZIP64 records and leaves the classic fields as they are, and a
// self-extracting stub may sit in front of either.
zip64_records_without_markers :: (t: *Test) {
    items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "hello" }, .{ name = "b.txt", data = cast([] u8) "there" }];
    wide, wide_error := encode_archive(items, .ZIP, .{ zip64_from = 1 });

    require(wide_error.kind == .NONE);
    defer free(wide.data);

    for marked: bool.[false, true] for prefix : s64.[0, 100] {
        bytes: [..] u8;

        defer array_free(bytes);
        for 1..prefix array_add(*bytes, #char "#");

        array_add(*bytes, ..wide);

        if !marked {
            end := bytes.count - 22;
            record := end - 20 - 56;

            for 0..1 {
                bytes[end + 8 + it] = bytes[record + 24 + it];
                bytes[end + 10 + it] = bytes[record + 32 + it];
            }

            for 0..3 {
                bytes[end + 12 + it] = bytes[record + 40 + it];
                bytes[end + 16 + it] = bytes[record + 48 + it];
            }
        }

        a, failure := read_archive(bytes, .ZIP);

        require(failure.kind == .NONE, tprint("marked %, prefix %: %", marked, prefix, failure.message));
        defer free(*a);
        require(a.entries.count == 2);
        data, error := read_entry(*a, "b.txt");

        expect(error.kind == .NONE && cast(string) data.bytes == "there");
        free(*data);
    }
} @test

// Entry sizes and offsets past `zip64_from` take the ZIP64 records; a small cut-off exercises the
// writer's wide paths (the 4 GiB ones) with small data, and the reader must give the data back.
zip64_entries :: (t: *Test) {
    items := Archive_Item.[
        .{ name = "plain.txt", data = cast([] u8) "short" },
        .{ name = "packed.txt", data = cast([] u8) "hello hello hello hello hello", method = .DEFLATE },
        .{ name = "last.txt", data = cast([] u8) "the last entry" },
    ];

    narrow, narrow_error := encode_archive(items, .ZIP);
    wide, wide_error := encode_archive(items, .ZIP, .{ zip64_from = 8 });

    require(narrow_error.kind == .NONE && wide_error.kind == .NONE);
    defer free(narrow.data);
    defer free(wide.data);
    expect(wide.count > narrow.count);

    // The end record is preceded by the ZIP64 end record and its locator.
    expect(wide[wide.count - 22 - 20] == 0x50 && wide[wide.count - 22 - 20 + 2] == 6);

    a, e := read_archive(wide, .ZIP);

    require(e.kind == .NONE && a.entries.count == items.count, tprint("% % at %", e.kind, e.message, e.offset));
    defer free(*a);

    for items {
        entry, error := read_entry(*a, it_index);

        require(error.kind == .NONE);
        expect(cast(string) entry.bytes == cast(string) it.data, tprint("%: %", it.name, cast(string) entry.bytes));
        free(*entry);
    }

    _, low := encode_archive(items, .ZIP, .{ zip64_from = 0 });

    expect(low.kind == .LIMIT);
} @test

Resize_Count :: struct {
    backing: Allocator;
    resizes: s64;
}

count_resizes :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    count := cast(*Resize_Count) data;

    if mode == .RESIZE count.resizes += 1;

    return count.backing.proc(mode, size, old_size, old_memory, count.backing.data);
}

// The output buffer grows geometrically: appending many small records must not reallocate per record.
encode_grows_geometrically :: (t: *Test) {
    items: [] Archive_Item = .{ 20000, alloc(20000 * size_of(Archive_Item)) };

    defer free(items.data);
    for *items it.* = .{ name = "x" };

    count := Resize_Count.{ backing = context.allocator };
    outer := context.allocator;

    context.allocator = .{ count_resizes, *count };
    bytes, error := encode_archive(items, .ZIP);

    context.allocator = outer;

    require(error.kind == .NONE);
    free(bytes.data);
    expect(count.resizes < 200, tprint("% reallocations", count.resizes));
} @test

collect_bytes :: (data: *void, bytes: [] u8) -> bool {
    out := cast(*[..] u8) data;
    for bytes array_add(out, it);
    return true;
}

// A caller's own sink works on every target, wasm included.
custom_sink :: (t: *Test) {
    items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "streamed", method = .DEFLATE }];

    for format: Archive_Format.[.ZIP, .TAR, .TAR_GZIP] {
        out: [..] u8;
        error := write_archive(Archive_Writer.{ data = *out, write_proc = collect_bytes }, items, format);

        require(error.kind == .NONE);
        archive, failure := read_archive(.{ out.count, out.data }, format);

        require(failure.kind == .NONE);
        copied: [..] u8;

        error = copy_entry(*archive, 0, Archive_Writer.{ data = *copied, write_proc = collect_bytes });

        expect(error.kind == .NONE && cast(string) (cast([] u8) copied) == "streamed");
        free(*archive);
        array_free(copied);
        array_free(out);
    }
} @test

by_name :: (t: *Test) {
    items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "one" }, .{ name = "b.txt", data = cast([] u8) "two" }];
    bytes, error := encode_archive(items, .TAR);

    assert(error.kind == .NONE);
    defer free(bytes.data);

    archive, failure := read_archive(bytes, .TAR);

    assert(failure.kind == .NONE);
    defer free(*archive);

    assert(find_entry(*archive, "b.txt") == 1 && find_entry(*archive, "missing") == -1);

    value, read_error := read_entry(*archive, "b.txt");

    assert(read_error.kind == .NONE && cast(string) value.bytes == "two");
    free(*value);

    _, missing := read_entry(*archive, "missing");

    assert(missing.kind == .INVALID && missing.entry == "missing" && error_text(missing) == "missing: no entry with that name");
    print("ok\n");
} @test

detect_and_iterate :: (t: *Test) {
    items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "one" }, .{ name = "b.txt", data = cast([] u8) "three" }];

    for format: Archive_Format.[.ZIP, .TAR, .TAR_GZIP] {
        bytes, error := encode_archive(items, format);

        assert(error.kind == .NONE);
        defer free(bytes.data);

        archive, failure := read_archive(bytes);

        assert(failure.kind == .NONE && archive.format == format, tprint("%", format));
        defer free(*archive);

        total: s64;
        last: s64;

        for entry, index: archive {
            total += entry.size;
            last = index;
        }

        assert(total == 8 && last == 1);
        for *entry: archive entry.size = 0;

        assert(archive.entries[0].size == 0);
    }

    _, unknown := read_archive(cast([] u8) "short");

    assert(unknown.kind != .NONE);
    print("ok\n");
} @test

// `producer | zip out.zip -` records the pipe's mode (a FIFO) for the entry that holds what was read.
zip_entry_read_from_a_pipe :: (t: *Test) {
    bytes, error := encode_archive(Archive_Item.[.{ name = "-", data = cast([] u8) "piped" }], .ZIP);

    require(error.kind == .NONE);
    defer free(bytes.data);

    for 0..bytes.count - 46 {
        if memcmp(bytes.data + it, "PK\x01\x02".data, 4) == 0 {
            bytes[it + 40] = 0x80;
            bytes[it + 41] = 0x11;
        }
    }

    a, failure := read_archive(bytes, .ZIP);

    require(failure.kind == .NONE);
    defer free(*a);
    expect(a.entries[0].kind == .FILE);
} @test

// A folder written without permission bits must still be one its files can be reached through.
tar_folder_default_mode :: (t: *Test) {
    bytes, error := encode_archive(Archive_Item.[.{ name = "d/", kind = .DIRECTORY }, .{ name = "d/f" }], .TAR);

    require(error.kind == .NONE);
    defer free(bytes.data);
    a, failure := read_archive(bytes, .TAR);

    require(failure.kind == .NONE);
    defer free(*a);
    expect(a.entries[0].mode == 0x1ED);
    expect(a.entries[1].mode == 0x1A4);
} @test

// A reader that streams cannot find the end of a stored entry from a data descriptor (Java's `ZipInputStream` refuses
// one), so the local header holds the CRC and sizes.
zip_local_headers_hold_the_sizes :: (t: *Test) {
    bytes, error := encode_archive(Archive_Item.[.{ name = "a", data = cast([] u8) "stored" }], .ZIP);

    require(error.kind == .NONE);
    defer free(bytes.data);
    expect(bytes[6] == 0 && bytes[7] == 8, "UTF-8 names and no data descriptor");

    for 14..17 expect(bytes[it] == bytes[30 + 1 + 6 + 16 + it - 14], "the CRC of the central header");

    expect(bytes[18] == 6 && bytes[22] == 6);
} @test
