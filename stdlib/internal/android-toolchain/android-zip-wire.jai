#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// The signature that starts a central directory file header.
ZIP_CENTRAL_DIRECTORY_FILE_HEADER_SIGNATURE: u32 : 0x02014b50;

// The signature that starts the end of central directory record.
ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIGNATURE: u32 : 0x06054b50;

// The size in bytes of an end of central directory record without a comment.
ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE :: 22;

// Where in the end record the offset of the central directory is stored.
ZIP_EOCD_OFFSET_FIELD_OFFSET :: 16;

// Returns the offset of the central directory stored in the end record `eocd`.
//
// Returns 0 when `eocd` is not a complete end record; that also logs an error and fails an assertion.
zip_eocd_get_start_of_central_directory_offset :: (eocd: string) -> u32 {
    if !zip_eocd_valid(eocd) return 0;
    return zip_wire_u32(eocd.data + ZIP_EOCD_OFFSET_FIELD_OFFSET);
}

// Overwrites the central directory offset inside the end record `eocd`, in place, with `new_offset`.
//
// Changes nothing when `eocd` is not a complete end record; that also logs an error and fails an assertion.
zip_eocd_set_start_of_central_directory_offset :: (eocd: string, new_offset: u32) {
    if !zip_eocd_valid(eocd) return;
    for index: 0..3 eocd.data[ZIP_EOCD_OFFSET_FIELD_OFFSET + index] = cast(u8) ((new_offset >> (index * 8)) & 255);
}

// Returns the CRC-32 of `s`, as ZIP stores it.
zip_crc32 :: (s: string) -> u32 {
    if s.count < 0 || (s.count > 0 && !s.data) {
        zip_wire_failure("ZIP CRC requires readable string storage");
        return 0;
    }

    return Deflate.crc32(cast([] u8) s);
}

#scope_export
Deflate :: #import "Extensions/Deflate";

zip_eocd_valid :: (eocd: string) -> bool {
    if eocd.count < ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE || !eocd.data {
        zip_wire_failure("ZIP end record is truncated");
        return false;
    }

    if zip_wire_u32(eocd.data) != ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIGNATURE {
        zip_wire_failure("ZIP end record has invalid signature");
        return false;
    }

    return true;
}

zip_wire_u32 :: (data: *u8) -> u32 {
    result: u32;
    for index: 0..3 result |= (cast(u32) data[index]) << (index * 8);
    return result;
}

zip_wire_failure :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}
