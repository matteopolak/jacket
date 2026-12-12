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
} @test @timeout(60)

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
