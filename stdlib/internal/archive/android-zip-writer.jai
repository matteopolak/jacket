// Builds a ZIP32 file in memory: files are appended one at a time, then `zip_write_central_directory`
// adds the directory. Only stored and deflated entries are supported. An entry can be aligned to a
// 4096-byte boundary for APKs, by padding the local header's extra field with zeros.

Zip_Writer :: struct {
    File_Info :: struct {
        // Borrowed from the caller until the central directory is written.
        filename: string;
        offset: u32;
        compression_method: Zip_Compression_Method;
        compressed_size: u32;
        uncompressed_size: u32;
        crc: u32;
    }

    // The CRC recorded when `write_crcs` is off.
    DUMMY_CRC: u32 : 0x12345678;

    zip_file_infos: [..] File_Info;
    builder: String_Builder;

    write_crcs := true;

    // Zero bytes available for alignment padding.
    dumb_padding_memory: [] u8;
}

// Prepares `w`. Calling it is only needed to turn off CRCs (`do_crcs`, for faster output when the
// checksums do not matter) or to allow aligned entries: `max_alignment` is how many padding bytes an
// entry may need, 4095 for 4096-byte alignment.
zip_init_writer :: (using w: *Zip_Writer, do_crcs := true, max_alignment := 0) {
    if max_alignment < 0 {
        zip_writer_failure("ZIP writer padding capacity cannot be negative");
        return;
    }

    write_crcs = do_crcs;
    dumb_padding_memory = .{ min(max_alignment, padding_zeros.count), padding_zeros.data };
}

// Appends the file at `filepath` as `zip_filename`. Stops the program if the file cannot be read;
// returns false if `compression` is unsupported or fails, or `alignment` is not 0 or 4096.
// `zip_filename` must stay valid until `zip_write_central_directory`.
zip_add_file :: (using w: *Zip_Writer, filepath: string, zip_filename: string, compression := Zip_Compression_Method.NONE, alignment := 0) -> bool {
    contents, read := Zip_File.read_entire_file(filepath);
    if !read {
        zip_writer_failure(tprint("could not read '%' for the ZIP file", filepath));
        return false;
    }

    defer free(contents);

    return zip_add_file_from_memory(w, contents, zip_filename, compression, alignment);
}

// Appends `file_data` as `zip_filename`. The bytes are copied into the output, deflated if asked.
// Returns false, and adds nothing, when:
// - `compression` is neither NONE nor DEFLATE;
// - `alignment` is not 0 or 4096, or the padding it needs is more than the writer's capacity;
// - the data, or the name, is too big for a ZIP32 field, or the data pointer is null;
// - the file would end after the 4 GiB limit of ZIP32.
// `zip_filename` must stay valid until `zip_write_central_directory`.
zip_add_file_from_memory :: (using w: *Zip_Writer, file_data: string, zip_filename: string, compression := Zip_Compression_Method.NONE, alignment := 0) -> bool {
    if compression != .NONE && compression != .DEFLATE {
        log_error("ZIP compression method % is not supported", compression);
        return false;
    }

    if alignment != 0 && alignment != 4096 {
        zip_writer_failure(tprint("ZIP alignment % is not supported", alignment));
        return false;
    }

    if file_data.count < 0 || file_data.count > 0xffffffff || (file_data.count > 0 && !file_data.data) {
        zip_writer_failure("ZIP file data is not a readable block of at most 4 GiB");
        return false;
    }

    if zip_filename.count < 0 || zip_filename.count > 0xffff || (zip_filename.count > 0 && !zip_filename.data) {
        zip_writer_failure("ZIP file name is not a readable string of at most 65535 bytes");
        return false;
    }

    start := builder_string_length(*builder);
    data_start := start + ZIP_LOCAL_HEADER_SIZE + zip_filename.count;
    padding: s64;

    if alignment > 0 padding = (alignment - data_start % alignment) % alignment;

    if padding > dumb_padding_memory.count {
        zip_writer_failure("the ZIP writer has too little padding capacity for this alignment");
        return false;
    }

    payload := cast([] u8) file_data;
    stored_size := file_data.count;

    if compression == .DEFLATE {
        payload = Deflate.deflate(payload, .RAW);
        if !payload.data {
            log_error("could not deflate '%'", zip_filename);
            return false;
        }

        stored_size = payload.count;
    }

    defer if compression == .DEFLATE free(payload.data);

    if start + ZIP_LOCAL_HEADER_SIZE + zip_filename.count + padding + stored_size > 0xffffffff {
        zip_writer_failure("the ZIP file would be larger than 4 GiB");
        return false;
    }

    crc := Zip_Writer.DUMMY_CRC;
    if write_crcs crc = zip_crc32(file_data);

    header: Zip_Local_File_Header;
    header.version_needed_to_extract = ZIP_VERSION_DEFAULT;
    header.compression_method = compression;
    header.last_mod_file_date = DOS_DATE_1980;
    header.crc_32 = crc;
    header.compressed_size = cast(u32) stored_size;
    header.uncompressed_size = cast(u32) file_data.count;
    header.filename_length = cast(u16) zip_filename.count;
    header.extra_field_length = cast(u16) padding;

    append(*builder, cast(*u8) *header, size_of(Zip_Local_File_Header));
    append(*builder, zip_filename);
    if padding > 0 append(*builder, dumb_padding_memory.data, padding);
    if stored_size > 0 append(*builder, payload.data, stored_size);

    array_add(*zip_file_infos, .{
        filename = zip_filename,
        offset = cast(u32) start,
        compression_method = compression,
        compressed_size = cast(u32) stored_size,
        uncompressed_size = cast(u32) file_data.count,
        crc = crc
    });

    return true;
}

// Appends the central directory and the end record for every file added so far. Call it once, after
// the last file; the finished archive is then `builder_to_string(*w.builder)`.
zip_write_central_directory :: (using w: *Zip_Writer) {
    if zip_file_infos.count > 0xffff {
        zip_writer_failure("a ZIP32 file holds at most 65535 entries");
        return;
    }

    directory_start := builder_string_length(*builder);

    for info: zip_file_infos {
        header: Zip_Central_Directory_Header;
        header.version_made_by = ZIP_VERSION_DEFAULT;
        header.version_needed_to_extract = ZIP_VERSION_DEFAULT;
        header.compression_method = info.compression_method;
        header.last_mod_file_date = DOS_DATE_1980;
        header.crc_32 = info.crc;
        header.compressed_size = info.compressed_size;
        header.uncompressed_size = info.uncompressed_size;
        header.filename_length = cast(u16) info.filename.count;
        header.relative_offset_of_local_header = info.offset;

        append(*builder, cast(*u8) *header, size_of(Zip_Central_Directory_Header));
        append(*builder, info.filename);
    }

    end: Zip_End_Of_Central_Directory_Record;
    end.total_entries_this_disk = cast(u16) zip_file_infos.count;
    end.total_entries = cast(u16) zip_file_infos.count;
    end.central_directory_size = cast(u32) (builder_string_length(*builder) - directory_start);
    end.central_directory_offset = cast(u32) directory_start;

    append(*builder, cast(*u8) *end, size_of(Zip_End_Of_Central_Directory_Record));
}

#scope_module
Zip_File :: #import "File";

// 1980-01-01, the earliest MS-DOS date; entries carry no time so the archive is reproducible.
DOS_DATE_1980: u16 : 0x0021;

// Logs an error and fails an assertion with `message`.
zip_writer_failure :: (message: string) {
    zip_wire_failure(message);
}

#scope_file
padding_zeros: [4096] u8;
