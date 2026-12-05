// A zip made by the writer starts with a local header, carries the CRC-32 of its data, and ends with a record that
// points at the central directory. 0xcbf43926 is the CRC-32 check value of "123456789" from the zlib and PNG documents.
#import "Basic";
T :: #import "internal/android-toolchain";

u32_at :: (s: string, at: s64) -> u32 {
    value: u32;
    for 0..3 value |= (cast(u32) s[at + it]) << (it * 8);
    return value;
}

main :: () {
    assert(T.zip_crc32("123456789") == 0xcbf43926);
    assert(T.zip_crc32("") == 0);

    writer: T.Zip_Writer;

    T.zip_init_writer(*writer, 16);
    assert(T.zip_add_file_from_memory(*writer, "123456789", "a.txt"));
    assert(T.zip_add_file_from_memory(*writer, "aligned", "b.bin", alignment = 16));
    assert(T.zip_add_file_from_memory(*writer, "squeeze squeeze squeeze squeeze", "c.txt", .DEFLATE));
    T.zip_write_central_directory(*writer);

    bytes := builder_to_string(*writer.builder);

    defer free(bytes);

    print("entries %\n", writer.zip_file_infos.count);
    assert(u32_at(bytes, 0) == 0x04034b50);
    assert(writer.zip_file_infos.count == 3);
    assert(writer.zip_file_infos[0].crc == 0xcbf43926);
    header_at := writer.zip_file_infos[1].offset;
    data_at := header_at + T.ZIP_LOCAL_HEADER_SIZE + 5 + bytes[header_at + 28];

    print("b.bin data at %\n", data_at);
    assert(data_at % 16 == 0 && bytes[data_at] == #char "a");
    assert(writer.zip_file_infos[2].compressed_size < writer.zip_file_infos[2].uncompressed_size);

    end := string.{ T.ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE, bytes.data + bytes.count - T.ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE };
    start := T.zip_eocd_get_start_of_central_directory_offset(end);

    assert(u32_at(bytes, start) == T.ZIP_CENTRAL_DIRECTORY_FILE_HEADER_SIGNATURE);
    assert(u32_at(end, 0) == T.ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIGNATURE);

    T.zip_eocd_set_start_of_central_directory_offset(end, 0x01020304);
    assert(T.zip_eocd_get_start_of_central_directory_offset(end) == 0x01020304);
    print("ok\n");
}
