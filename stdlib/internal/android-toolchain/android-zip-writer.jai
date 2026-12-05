#scope_file
#import "Android/Toolchain";
#import "Basic";
#import "File";
#scope_export

// What the writer keeps about an entry it has written, so the central directory can be emitted later.
// `name` is not copied: it points at the string the caller passed in.
Written_Entry :: struct {
    name: string;
    method: Entry_Method;
    flags: u16;
    crc: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    offset: u32;
}

// Assembles a classic (non-zip64) zip file in memory, for packaging an APK. Entries are stored or deflated and
// carry the fixed timestamp 1980-01-01, so the output is reproducible. An entry's data can be aligned to a
// power-of-two boundary. The file and each entry must stay under 4 GiB, with at most 65535 entries.
//
// Add entries with [archive_add_disk_file] and [archive_add_bytes], call [archive_finish], then take
// the bytes from `builder` and free it. Entry names are borrowed and must stay alive until the central
// directory is written.
Archive_Builder :: struct {
    // The CRC recorded for every entry when checksums are switched off.
    SKIPPED_CRC: u32 : 0;

    builder: String_Builder;
    entries: [..] Written_Entry;
    // Whether entries get their real CRC-32.
    compute_crcs := true;
    // Zeros used to pad an entry to its alignment; alignment `n` needs `n - 1` of them. Empty until
    // [archive_builder_open] runs. [archive_finish] frees it.
    zeros: [] u8;
}

// Prepares `writer` for entries aligned up to `max_alignment` bytes. With `do_crcs` false the CRC-32 values are
// not computed and the archive fails verification. Fails an assertion when `max_alignment` is below 1.
archive_builder_open :: (writer: *Archive_Builder, max_alignment := 4096, do_crcs := true) {
    if max_alignment < 1 {
        archive_fail("zip alignment limit must be at least 1");
        return;
    }

    free(writer.zeros.data);

    writer.compute_crcs = do_crcs;
    writer.zeros = NewArray(max_alignment, u8);
}

// Adds `data` as an entry called `name`. When `alignment` is above 1 the entry's data starts at a multiple of it.
// Returns false when something is wrong: an alignment beyond the limit given to [archive_builder_open], bad or
// oversized data or name, or a full writer each fail an assertion; an unsupported method only logs an error.
archive_add_bytes :: (writer: *Archive_Builder, data: string, name: string, method := Entry_Method.NONE, alignment := 1) -> bool {
    if method != .NONE && method != .DEFLATE {
        log_error("zip: unsupported compression method\n");
        return false;
    }

    if alignment < 1 || alignment - 1 > writer.zeros.count {
        archive_fail("zip alignment is larger than the writer allows");
        return false;
    }

    data_unusable := data.count < 0 || (data.count > 0 && !data.data) || data.count > 0xffffffff;
    name_unusable := name.count < 0 || name.count > 0xffff;

    if data_unusable || name_unusable || writer.entries.count >= 0xffff {
        archive_fail("zip entry data, name or count is invalid");
        return false;
    }

    crc := Archive_Builder.SKIPPED_CRC;
    if writer.compute_crcs crc = Deflate.crc32(cast([] u8) data);

    payload := data;

    if method == .DEFLATE {
        packed := Deflate.deflate(cast([] u8) data, .RAW);
        payload = cast(string) packed;
    }

    defer if method == .DEFLATE free(payload.data);

    offset := builder_string_length(*writer.builder);
    data_start := offset + LOCAL_ENTRY_HEADER_SIZE + name.count;
    padding := (alignment - data_start % alignment) % alignment;

    if payload.count > 0xffffffff || data_start + padding + payload.count > 0xffffffff return false;

    // Bit 11 marks a name that is UTF-8 rather than ASCII.
    flags: u16;
    for byte: name if byte >= 0x80 flags = 0x800;

    header: Local_Entry_Header;
    header.version_needed = ARCHIVE_VERSION_20;
    header.flags = flags;
    header.method = method;
    header.mod_time = FIXED_DOS_TIME;
    header.mod_date = FIXED_DOS_DATE;
    header.crc = crc;
    header.compressed_size = cast(u32) payload.count;
    header.uncompressed_size = cast(u32) data.count;
    header.name_length = cast(u16) name.count;
    header.extra_length = cast(u16) padding;

    append(*writer.builder, cast(*u8) *header, size_of(Local_Entry_Header));
    append(*writer.builder, name);
    append(*writer.builder, writer.zeros.data, padding);
    append(*writer.builder, payload);

    written: Written_Entry;
    written.name = name;
    written.method = method;
    written.flags = flags;
    written.crc = crc;
    written.compressed_size = header.compressed_size;
    written.uncompressed_size = header.uncompressed_size;
    written.offset = cast(u32) offset;
    array_add(*writer.entries, written);

    return !writer.builder.failed;
}

// Reads the file at `path` and adds it as an entry called `name`, as [archive_add_bytes] does.
// Returns false when the file cannot be read.
archive_add_disk_file :: (writer: *Archive_Builder, path: string, name: string, method := Entry_Method.NONE, alignment := 1) -> bool {
    contents, read := read_entire_file(path);
    if !read return false;

    defer free(contents);

    return archive_add_bytes(writer, contents, name, method, alignment);
}

// Appends the central directory and the end record after the last entry, which completes the file in
// `writer.builder`, then frees the padding zeros. Entry names may be released afterwards.
archive_finish :: (writer: *Archive_Builder) {
    directory_start := builder_string_length(*writer.builder);

    for entry: writer.entries {
        header: Central_Entry_Header;
        header.version_made_by = ARCHIVE_VERSION_20;
        header.version_needed = ARCHIVE_VERSION_20;
        header.flags = entry.flags;
        header.method = entry.method;
        header.mod_time = FIXED_DOS_TIME;
        header.mod_date = FIXED_DOS_DATE;
        header.crc = entry.crc;
        header.compressed_size = entry.compressed_size;
        header.uncompressed_size = entry.uncompressed_size;
        header.name_length = cast(u16) entry.name.count;
        header.local_header_offset = entry.offset;

        append(*writer.builder, cast(*u8) *header, size_of(Central_Entry_Header));
        append(*writer.builder, entry.name);
    }

    entry_count := cast(u16) writer.entries.count;
    record: End_Record;
    record.entries_on_disk = entry_count;
    record.entries_total = entry_count;
    record.directory_size = cast(u32) (builder_string_length(*writer.builder) - directory_start);
    record.directory_offset = cast(u32) directory_start;

    append(*writer.builder, cast(*u8) *record, size_of(End_Record));

    free(writer.zeros.data);
    writer.zeros = .[];
}

#scope_module
Files :: #import "File";

#scope_export

// 1980-01-01 00:00:00 as MS-DOS time and date fields.
FIXED_DOS_TIME: u16 : 0;
FIXED_DOS_DATE: u16 : 0x21;
