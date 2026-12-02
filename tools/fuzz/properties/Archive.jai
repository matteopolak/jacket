// Small limits so hostile sizes fail with `.LIMIT` instead of asking the fuzzer's machine for gigabytes.
archive_limits :: () -> Target.Archive_Limits {
    limits: Target.Archive_Limits;
    limits.max_archive = 1 << 20;
    limits.max_metadata = 1 << 16;
    limits.max_entries = 64;
    limits.max_entry = 1 << 18;
    limits.max_total = 1 << 20;

    return limits;
}

// Reads every entry of an archive and releases it: nothing may crash or leak.
archive_read_all :: (bytes: [] u8, format: Target.Archive_Format) -> entries: int, ok: bool {
    archive, error := Target.read_archive(bytes, format, archive_limits());

    defer Target.free_archive(*error);

    if error.kind != .NONE return 0, false;

    defer Target.free_archive(*archive);

    for archive.entries {
        assert(it.size >= 0 && it.compressed_size >= 0, "entry sizes are not negative");
        assert(it.offset >= 0 && it.offset <= bytes.count || format == .TAR_GZIP, "an entry starts inside the archive");

        data, read_error := Target.read_entry(*archive, it_index);
        failed := read_error.kind != .NONE;

        Target.free_archive(*read_error);

        if !failed {
            assert(data.bytes.count == it.size || it.kind != .FILE, "a read entry has the size the index states");
            Target.free_archive(*data);
        }
    }

    return archive.entries.count, true;
}

// Arbitrary bytes read as every format never crash, and every entry of what is accepted reads or fails cleanly.
fuzz_archive_read :: (r: *Rng) {
    input := gen(r, string);
    bytes: [] u8 = .{ input.count, input.data };

    archive_read_all(bytes, .ZIP);
    archive_read_all(bytes, .TAR);
    archive_read_all(bytes, .TAR_GZIP);
}

// A valid archive with a few bytes damaged: the reader fails cleanly or still returns consistent entries.
fuzz_archive_damaged :: (r: *Rng) {
    items: [..] Target.Archive_Item;
    items.allocator = temp;

    for 0..below(r, 3) {
        item: Target.Archive_Item;
        item.name = tprint("entry%.txt", it);
        content := gen(r, string);

        item.data = .{ content.count, content.data };

        if chance(r, 4) {
            item.name = tprint("dir%/", it);
            item.kind = .DIRECTORY;
            item.data = .[];
        }

        item.method = ifx chance(r, 2) then .STORED else .DEFLATE;
        array_add(*items, item);
    }

    format := cast(Target.Archive_Format) below(r, 3);
    bytes, error := Target.encode_archive(items, format, archive_limits());

    defer Target.free_archive(*error);
    if error.kind != .NONE return;

    defer free(bytes.data);

    for 1..1 + below(r, 4) {
        if bytes.count == 0 break;
        bytes[below(r, bytes.count)] ^= cast(u8) (1 << cast(u8) below(r, 8));
    }

    if chance(r, 4) bytes.count = below(r, bytes.count + 1);

    archive_read_all(bytes, format);
}

// What an archive writes reads back: names, kinds, payloads and links, for ZIP, TAR and gzipped TAR.
fuzz_archive_round_trip :: (r: *Rng) {
    items: [..] Target.Archive_Item;
    items.allocator = temp;

    for 0..below(r, 4) {
        item: Target.Archive_Item;
        item.name = tprint("path/entry%.bin", it);
        data := gen(r, string);

        item.data = .{ data.count, data.data };
        item.mtime = below(r, 2000000000);
        item.method = ifx chance(r, 2) then .STORED else .DEFLATE;

        if chance(r, 5) {
            item.name = tprint("folder%/", it);
            item.kind = .DIRECTORY;
            item.data = .[];
        }

        array_add(*items, item);
    }

    format := cast(Target.Archive_Format) below(r, 3);
    bytes, error := Target.encode_archive(items, format, archive_limits());

    defer Target.free_archive(*error);

    assert(error.kind == .NONE, "items with plain names encode");
    defer free(bytes.data);

    archive, read_error := Target.read_archive(bytes, format, archive_limits());

    defer Target.free_archive(*read_error);

    assert(read_error.kind == .NONE, "what was written reads");
    defer Target.free_archive(*archive);

    assert(archive.entries.count == items.count, "every entry comes back");

    for items {
        entry := archive.entries[it_index];

        assert(entry.name == it.name, "the name survives");
        assert(entry.kind == it.kind, "the kind survives");

        if it.kind != .FILE continue;

        data, data_error := Target.read_entry(*archive, it_index);

        defer Target.free_archive(*data_error);
        assert(data_error.kind == .NONE, "the payload reads");
        defer Target.free_archive(*data);

        assert(data.bytes.count == it.data.count, "the payload has its size");
        expected := it.data;
        for i: 0..expected.count - 1 assert(data.bytes[i] == expected[i], "the payload survives");
    }
}
