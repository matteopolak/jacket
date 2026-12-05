#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Size of an end record that has no trailing comment.
ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE :: 22;

// Position inside the end record of the field that holds the central directory offset.
END_RECORD_DIR_OFFSET_AT :: 16;

// Reads the central directory offset out of the end record `record`.
// Returns 0 when `record` is not a whole end record; that case also logs an error and fails an assertion.
zip_eocd_get_start_of_central_directory_offset :: (record: string) -> u32 {
    if !end_record_is_sound(record) return 0;
    return zip_le32(record.data + END_RECORD_DIR_OFFSET_AT);
}

// Replaces the central directory offset in the end record `record`, in place.
// Does nothing when `record` is not a whole end record; that case also logs an error and fails an assertion.
zip_eocd_set_start_of_central_directory_offset :: (record: string, offset: u32) {
    if !end_record_is_sound(record) return;
    for i: 0..3 record.data[END_RECORD_DIR_OFFSET_AT + i] = cast(u8) ((offset >> (i * 8)) & 255);
}

// Returns the CRC-32 of `bytes`, the checksum that ZIP stores per entry.
zip_checksum :: (bytes: string) -> u32 {
    if bytes.count < 0 || (bytes.count > 0 && !bytes.data) {
        zip_fail("ZIP checksum input is not readable");
        return 0;
    }

    return Deflate.crc32(cast([] u8) bytes);
}

#scope_export
Deflate :: #import "Extensions/Deflate";

end_record_is_sound :: (record: string) -> bool {
    if record.count < ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE || !record.data {
        zip_fail("ZIP end record is truncated");
        return false;
    }

    if zip_le32(record.data) != End_Record.MAGIC {
        zip_fail("ZIP end record has the wrong magic number");
        return false;
    }

    return true;
}

zip_le16 :: (p: *u8) -> u16 {
    return (cast(u16) p[0]) | ((cast(u16) p[1]) << 8);
}

zip_le32 :: (p: *u8) -> u32 {
    value: u32;
    for i: 0..3 value |= (cast(u32) p[i]) << (i * 8);
    return value;
}

zip_le64 :: (p: *u8) -> u64 {
    return (cast(u64) zip_le32(p)) | ((cast(u64) zip_le32(p + 4)) << 32);
}

// Logs `message` as an error, then fails an assertion with it.
zip_fail :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}
