// test: skip_on(.WASM, reason = "needs the Process module, which has no wasm target")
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
    assert(T.archive_crc32("123456789") == 0xcbf43926);
    assert(T.archive_crc32("") == 0);

    writer: T.Archive_Builder;

    T.archive_builder_open(*writer, 16);
    assert(T.archive_add_bytes(*writer, "123456789", "a.txt"));
    assert(T.archive_add_bytes(*writer, "aligned", "b.bin", alignment = 16));
    assert(T.archive_add_bytes(*writer, "squeeze squeeze squeeze squeeze", "c.txt", .DEFLATE));
    T.archive_finish(*writer);

    bytes := builder_to_string(*writer.builder);

    defer free(bytes);

    print("entries %\n", writer.entries.count);
    assert(u32_at(bytes, 0) == 0x04034b50);
    assert(writer.entries.count == 3);
    assert(writer.entries[0].crc == 0xcbf43926);
    header_at := writer.entries[1].offset;
    data_at := header_at + T.LOCAL_ENTRY_HEADER_SIZE + 5 + bytes[header_at + 28];

    print("b.bin data at %\n", data_at);
    assert(data_at % 16 == 0 && bytes[data_at] == #char "a");
    assert(writer.entries[2].compressed_size < writer.entries[2].uncompressed_size);

    end := string.{ T.END_RECORD_BYTES, bytes.data + bytes.count - T.END_RECORD_BYTES };
    start := T.end_record_get_directory_offset(end);

    assert(u32_at(bytes, start) == T.Central_Entry_Header.MAGIC);
    assert(u32_at(end, 0) == T.End_Record.MAGIC);

    T.end_record_set_directory_offset(end, 0x01020304);
    assert(T.end_record_get_directory_offset(end) == 0x01020304);
    print("ok\n");
}

//= stdout
//| entries 3
//| b.bin data at 80
//| ok
