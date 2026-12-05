#scope_file
#import "Android/Toolchain";
#import "Basic";
#import "File";
#scope_export

// What the writer remembers about each entry it has written, to emit the central directory.
//
// `filename` points at the name passed to [zip_add_file] or [zip_add_file_from_memory]: it is not copied.
Zip_File_Info :: struct {
    filename: string;
    compression_method: Zip_Compression_Method;
    general_purpose_bit_flag: u16;
    crc: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    offset: u32;
}

// Builds a classic (non-zip64) zip file in memory, for packaging an APK. Entries are stored or deflated, get the
// fixed timestamp 1980-01-01 so that output is reproducible, and may be aligned to a power-of-two boundary.
// Limits: 65535 entries, and the file and every entry under 4 GiB.
//
// Add entries with [zip_add_file] and [zip_add_file_from_memory], finish with [zip_write_central_directory], then
// take the bytes from `builder` and free it. Entry names are borrowed: keep them alive until the central
// directory is written.
Zip_Writer :: struct {
    // Stands in for every CRC when the writer was set up with `do_crcs = false`.
    DUMMY_CRC: u32 : 0;

    builder: String_Builder;
    zip_file_infos: [..] Zip_File_Info;
    // Whether entries get their real CRC-32.
    write_crcs := true;
    // Zero bytes that pad an entry up to its alignment: an alignment of `n` needs `n - 1` of them. Empty until
    // [zip_init_writer], which allows only alignment 1. Freed by [zip_write_central_directory].
    dumb_padding_memory: [] u8;
}

// Prepares `writer` for entries aligned up to `max_alignment` bytes. `do_crcs` false skips computing CRC-32
// values, which leaves an archive that cannot pass verification. Without it, a writer takes entries without
// alignment. Fails an assertion for a `max_alignment` below 1.
zip_init_writer :: (writer: *Zip_Writer, max_alignment := 4096, do_crcs := true) {
    if max_alignment < 1 {
        zip_wire_failure("zip alignment limit must be at least 1");
        return;
    }

    free(writer.dumb_padding_memory.data);

    writer.write_crcs = do_crcs;
    writer.dumb_padding_memory = NewArray(max_alignment, u8);
}

// Adds the bytes `data` as an entry named `name`. With `alignment` above 1, the entry's data starts at a multiple
// of it. Returns false, and fails an assertion, when the alignment is beyond what [zip_init_writer] allowed, the
// data or name is invalid or too large, or the writer is full. An unsupported method returns false and logs an error.
zip_add_file_from_memory :: (writer: *Zip_Writer, data: string, name: string, method := Zip_Compression_Method.NONE, alignment := 1) -> bool {
    if method != .NONE && method != .DEFLATE {
        log_error("zip: unsupported compression method\n");
        return false;
    }

    if alignment < 1 || alignment - 1 > writer.dumb_padding_memory.count {
        zip_wire_failure("zip alignment exceeds the writer's padding memory");
        return false;
    }

    if data.count < 0 || (data.count > 0 && !data.data) || data.count > 0xffffffff || name.count < 0 || name.count > 0xffff || writer.zip_file_infos.count >= 0xffff {
        zip_wire_failure("zip entry data, name or count is invalid");
        return false;
    }

    crc := Zip_Writer.DUMMY_CRC;
    if writer.write_crcs crc = Deflate.crc32(cast([] u8) data);

    payload := data;

    if method == .DEFLATE {
        packed := Deflate.deflate(cast([] u8) data, .RAW);
        payload = cast(string) packed;
    }

    defer if method == .DEFLATE free(payload.data);

    offset := builder_string_length(*writer.builder);
    data_start := offset + ZIP_LOCAL_HEADER_SIZE + name.count;
    padding := (alignment - data_start % alignment) % alignment;

    if payload.count > 0xffffffff || data_start + padding + payload.count > 0xffffffff return false;

    flags: u16;
    for byte: name if byte >= 0x80 flags = 0x800;

    header: Zip_Local_File_Header;
    header.version_needed_to_extract = ZIP_VERSION_DEFAULT;
    header.general_purpose_bit_flag = flags;
    header.compression_method = method;
    header.last_mod_file_time = DOS_TIME;
    header.last_mod_file_date = DOS_DATE;
    header.crc_32 = crc;
    header.compressed_size = cast(u32) payload.count;
    header.uncompressed_size = cast(u32) data.count;
    header.file_name_length = cast(u16) name.count;
    header.extra_field_length = cast(u16) padding;

    append(*writer.builder, cast(*u8) *header, size_of(Zip_Local_File_Header));
    append(*writer.builder, name);
    append(*writer.builder, writer.dumb_padding_memory.data, padding);
    append(*writer.builder, payload);

    info: Zip_File_Info;
    info.filename = name;
    info.compression_method = method;
    info.general_purpose_bit_flag = flags;
    info.crc = crc;
    info.compressed_size = header.compressed_size;
    info.uncompressed_size = header.uncompressed_size;
    info.offset = cast(u32) offset;
    array_add(*writer.zip_file_infos, info);

    return !writer.builder.failed;
}

// Reads the file `path` and adds it as an entry named `name`, as [zip_add_file_from_memory] does. Returns false
// when the file cannot be read.
zip_add_file :: (writer: *Zip_Writer, path: string, name: string, method := Zip_Compression_Method.NONE, alignment := 1) -> bool {
    data, read := read_entire_file(path);
    if !read return false;

    defer free(data);

    return zip_add_file_from_memory(writer, data, name, method, alignment);
}

// Writes the central directory and the end record after the last entry, completing the file in
// `writer.builder`, and frees the padding memory. Entry names are no longer needed afterwards.
zip_write_central_directory :: (writer: *Zip_Writer) {
    start := builder_string_length(*writer.builder);

    for info: writer.zip_file_infos {
        header: Zip_Central_Directory_Header;
        header.version_made_by = ZIP_VERSION_DEFAULT;
        header.version_needed_to_extract = ZIP_VERSION_DEFAULT;
        header.general_purpose_bit_flag = info.general_purpose_bit_flag;
        header.compression_method = info.compression_method;
        header.last_mod_file_time = DOS_TIME;
        header.last_mod_file_date = DOS_DATE;
        header.crc_32 = info.crc;
        header.compressed_size = info.compressed_size;
        header.uncompressed_size = info.uncompressed_size;
        header.file_name_length = cast(u16) info.filename.count;
        header.relative_offset_of_local_header = info.offset;

        append(*writer.builder, cast(*u8) *header, size_of(Zip_Central_Directory_Header));
        append(*writer.builder, info.filename);
    }

    count := cast(u16) writer.zip_file_infos.count;
    end: Zip_End_Of_Central_Directory_Record;
    end.total_number_of_entries_in_the_central_directory_on_this_disk = count;
    end.total_number_of_entries_in_the_central_directory = count;
    end.size_of_the_central_directory = cast(u32) (builder_string_length(*writer.builder) - start);
    end.offset_of_start_of_central_directory_with_respect_to_the_starting_disk_number = cast(u32) start;

    append(*writer.builder, cast(*u8) *end, size_of(Zip_End_Of_Central_Directory_Record));

    free(writer.dumb_padding_memory.data);
    writer.dumb_padding_memory = .[];
}

#scope_export
Zip_File :: #import "File";

// 1980-01-01 00:00:00 in the MS-DOS time and date fields.
DOS_TIME: u16 : 0;

DOS_DATE: u16 : 0x21;
