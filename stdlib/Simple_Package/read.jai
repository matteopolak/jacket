// Reads a package from `data`, which must stay valid while `package` is used: entry names and
// data point into it. Returns false and logs an error, naming `name_for_debugging`, when the
// data isn't a valid package.
// Sources: [@jai-toolbox/assets, module.jai:82]
init_from_memory :: (package: *Load_Package, data: [] u8, name_for_debugging := "") -> bool {
    release_metadata(package);
    package.* = .{};
    bytes := string.{ data.count, data.data };
    valid, header := read_header(bytes, name_for_debugging);

    if !valid return false;

    offset := header.table_of_contents_offset;
    if offset < 64 || offset > bytes.count || bytes.count - offset <= 64 return fail(name_for_debugging, offset, "invalid table-of-contents offset");

    package.header = header;
    package.data = data;
    if !read_table_entries(package, .{ data.count - offset, data.data + offset }, data.data, name_for_debugging, offset) {
        package.* = .{};
        return false;
    }

    return true;
}

// Reads the whole file into memory and reads a package from it, as [init_from_memory] does. The
// bytes stay allocated in `package.data`.
// Sources: [@katajisto/trueno, modules/Simple_Package_Reader/examples/example.jai:36], [@qiekn/enigmash, src/core/package.jai:24]
init_from_file :: (package: *Load_Package, filename: string) -> bool {
    bytes, ok := Files.read_entire_file(filename, log_errors = false);
    if !ok return fail(filename, 0, "unable to read package");

    if !init_from_memory(package, .{ bytes.count, bytes.data }, filename) {
        B.free(bytes);
        return false;
    }

    package.owns_data = true;

    return true;
}

// Opens the package file `filename` and reads only its header and table of contents. The entries have their
// names, sizes and `offset_from_start_of_file`, but their `data` stays empty: read each payload from the file
// when it is needed. `data` of the returned package holds just the table's bytes (the entry names point into
// them) and is freed by `free_package` (Extensions/Assets). Returns false, logging an error naming the file, with
// an empty package when the file can't be read or isn't a valid package.
//
// ```jai,no_run
// loaded, pack := load_table_of_contents_only("assets.pack");
// assert(loaded);
// entry := pack.entries[0]; // read its payload later, from `entry.offset_from_start_of_file`
// ```
// Sources: [@jai-toolbox/assets, module.jai:67]
load_table_of_contents_only :: (filename: string) -> bool, Load_Package {
    package: Load_Package;
    file, opened := Files.file_open(filename);

    if !opened return fail(filename, 0, "unable to read package"), package;

    defer Files.file_close(*file);
    length, length_ok := Files.file_length(file);
    if !length_ok return fail(filename, 0, "unable to read package"), package;

    header_bytes, header_read := read_range(file, 0, B.min(length, 64));
    if !header_read return fail(filename, 0, "unable to read package"), package;

    valid, header := read_header(header_bytes, filename);

    B.free(header_bytes);
    if !valid return false, package;

    offset := header.table_of_contents_offset;
    if offset < 64 || offset > length || length - offset <= 64 return fail(filename, offset, "invalid table-of-contents offset"), package;

    table, table_read := read_range(file, offset, length - offset);
    if !table_read return fail(filename, offset, "unable to read package"), package;

    package.header = header;
    if !read_table_entries(*package, .{ table.count, table.data }, null, filename, offset) {
        B.free(table);

        return false, .{};
    }

    package.data = .{ table.count, table.data };
    package.owns_data = true;

    return true, package;
}

#scope_module
// Reads the table of contents in `data` into `package.entries` and `package.lookup`. With
// `base_file_data_if_file_is_loaded`, each entry's `data` is set to point into that copy of the
// file.
read_table_entries :: (package: *Load_Package, data: [] u8, base_file_data_if_file_is_loaded: *u8, name_for_debugging: string, offset_for_debugging: s64) -> bool {
    release_metadata(package);
    bytes := string.{ data.count, data.data };
    if !Wire_Integers.contains_extent(bytes, 0, 64) || Wire_Integers.load_u32(bytes, 0) != TOC_MAGIC return fail(name_for_debugging, offset_for_debugging, "invalid or truncated table");

    toc := Table_Of_Contents.{ table_of_contents_magic = Wire_Integers.load_u32(bytes, 0), reserved0 = Wire_Integers.load_u32(bytes, 4), number_of_entries = cast,no_check(s64) Wire_Integers.load_u64(bytes, 8) };
    for *value, index: toc.reserved value.* = Wire_Integers.load_u64(bytes, 16 + 8 * index);

    count := toc.number_of_entries;
    if count < 0 || count > (bytes.count - 64) / TABLE_ENTRY_FIXED_SIZE || count > 0x7fffffffffffffff / size_of(Entry_Info) return fail(name_for_debugging, offset_for_debugging, "invalid entry count");

    entries := ([] Entry_Info).{ count, cast(*Entry_Info) B.alloc(count * size_of(Entry_Info)) };
    if count > 0 && !entries.data return fail(name_for_debugging, offset_for_debugging, "entry allocation failed");

    memset(entries.data, 0, count * size_of(Entry_Info));
    package.entries = entries;
    // Header offset, not relative allocation addresses, bounds payload views.
    payload_limit := package.header.table_of_contents_offset;
    if payload_limit < 64 return malformed(package, name_for_debugging, offset_for_debugging, "invalid header payload boundary");

    cursor: s64 = 64;

    for *entry: entries {
        if !Wire_Integers.contains_extent(bytes, cursor, 4) return malformed(package, name_for_debugging, cursor, "missing name length");

        name_length := cast(s64) Wire_Integers.load_u32(bytes, cursor);

        cursor += 4;
        if !Wire_Integers.contains_extent(bytes, cursor, name_length) || !Wire_Integers.contains_extent(bytes, cursor + name_length, 17) return malformed(package, name_for_debugging, cursor, "truncated entry");
        if bytes[cursor + name_length] != 0 return malformed(package, name_for_debugging, cursor, "name is not terminated");

        entry.name = .{ name_length, bytes.data + cursor };
        cursor += name_length + 1;
        size := cast,no_check(s64) Wire_Integers.load_u64(bytes, cursor);
        offset := cast,no_check(s64) Wire_Integers.load_u64(bytes, cursor + 8);

        cursor += 16;
        if size < 0 || offset < 64 || offset > 0x7fffffffffffffff - size return malformed(package, name_for_debugging, cursor, "invalid payload extent");
        if payload_limit >= 0 && (offset > payload_limit || size > payload_limit - offset) return malformed(package, name_for_debugging, cursor, "payload overlaps table or is outside file");

        entry.offset_from_start_of_file = offset;
        entry.size_of_entry = size;

        if base_file_data_if_file_is_loaded {
            entry.data = .{ size, base_file_data_if_file_is_loaded + offset };
        }
    }

    for *entry: entries {
        if !HT.table_contains(*package.lookup, entry.name) HT.table_add(*package.lookup, entry.name, entry);
    }

    package.table_of_contents = toc;

    return true;
}

TABLE_ENTRY_FIXED_SIZE :: 21;

release_metadata :: (package: *Load_Package) {
    HT.deinit(*package.lookup);
    B.array_free(package.entries);
    package.entries = .{};
    package.table_of_contents = .{};
}

#scope_file
read_header :: (bytes: string, name: string) -> bool, Package_Header {
    if !Wire_Integers.contains_extent(bytes, 0, 64) return fail(name, 0, "package header is truncated"), .{};

    header := Package_Header.{ magic = Wire_Integers.load_u32(bytes, 0), version = Wire_Integers.load_u32(bytes, 4), flags = Wire_Integers.load_u32(bytes, 8), reserved0 = Wire_Integers.load_u32(bytes, 12), table_of_contents_offset = cast,no_check(s64) Wire_Integers.load_u64(bytes, 16) };
    for *value, index: header.reserved value.* = Wire_Integers.load_u64(bytes, 24 + 8 * index);
    if header.magic != HEADER_MAGIC || header.version > 1 return fail(name, 0, "unknown package signature or version"), .{};

    return true, header;
}

// The `count` bytes of `file` from `offset`, in a new allocation.
read_range :: (file: Files.File, offset: s64, count: s64) -> string, bool {
    bytes := B.alloc_string(count);
    if count == 0 return bytes, true;

    if !Files.file_seek(file, offset, .START) {
        B.free(bytes);
        return "", false;
    }

    read_ok, bytes_read := Files.file_read(file, bytes.data, count);

    if !read_ok || bytes_read != count {
        B.free(bytes);
        return "", false;
    }

    return bytes, true;
}

fail :: (name: string, offset: s64, message: string) -> bool {
    B.log_error("Package '%' near offset %: %", name, offset, message);
    return false;
}

malformed :: (package: *Load_Package, name: string, offset: s64, message: string) -> bool {
    release_metadata(package);
    return fail(name, offset, message);
}
