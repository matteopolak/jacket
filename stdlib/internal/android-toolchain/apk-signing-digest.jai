#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Computes the v2 content digest of `apk`.
//
// The ZIP content, the central directory and the end record are cut into 1 MiB chunks. Each chunk is hashed
// with a 0xa5 marker byte and its length in front, and the chunk hashes are hashed again with a 0x5a marker, the
// chunk count and the hashes. While this runs, the end record's central directory offset is set to the end of
// the content, where an unsigned APK's directory starts, and restored afterward; digesting one APK from two
// threads at once is therefore not allowed. Only `.SHA256` is implemented and the APK must be fully loaded.
// Other arguments fail an assertion and return zeros.
apk_content_digest :: (apk: Android_Apk, algorithm: Content_Hash) -> [SHA256_BYTES] u8 {
    assert(algorithm == .SHA256, "APK digest supports SHA256 only");
    assert(apk.entire_apk_is_loaded, "APK digest requires the entire APK");
    assert(apk.content.count >= 0 && apk.content.count <= 0xffffffff, "APK content exceeds ZIP32 offset range");
    assert(apk.central_directory.count >= 0, "APK central directory has invalid length");
    assert(apk.end_of_central_directory.count >= ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE, "APK end record is truncated");
    if algorithm != .SHA256 || !apk.entire_apk_is_loaded return .{};

    stored_offset := zip_eocd_get_start_of_central_directory_offset(apk.end_of_central_directory);

    zip_eocd_set_start_of_central_directory_offset(apk.end_of_central_directory, cast(u32) apk.content.count);
    defer zip_eocd_set_start_of_central_directory_offset(apk.end_of_central_directory, stored_offset);

    regions := string.[apk.content, apk.central_directory, apk.end_of_central_directory];
    total_chunks: u64;

    for region: regions {
        assert(region.count >= 0 && (region.count == 0 || region.data != null), "APK digest requires readable section storage");
        total_chunks += cast(u64) (region.count / DIGEST_CHUNK_BYTES);
        if region.count % DIGEST_CHUNK_BYTES != 0 total_chunks += 1;
    }

    assert(total_chunks <= 0xffffffff, "APK chunk count exceeds uint32");

    top_input := alloc_string(5 + cast(s64) total_chunks * SHA256_BYTES);

    defer free(top_input);
    top_input.data[0] = 0x5a;
    put_le32(top_input.data + 1, cast(u32) total_chunks);

    // One heap buffer serves every chunk, so no megabyte lives on the stack.
    chunk_input := alloc_string(5 + DIGEST_CHUNK_BYTES);

    defer free(chunk_input);
    chunk_input.data[0] = 0xa5;
    write_at := 5;

    for region: regions {
        offset: s64;
        while offset < region.count {
            length := min(DIGEST_CHUNK_BYTES, region.count - offset);

            put_le32(chunk_input.data + 1, cast(u32) length);
            memcpy(chunk_input.data + 5, region.data + offset, length);
            chunk_hash := sha256(string.{ length + 5, chunk_input.data });

            memcpy(top_input.data + write_at, chunk_hash.data, SHA256_BYTES);
            write_at += SHA256_BYTES;
            offset += length;
        }
    }

    return sha256(top_input);
}

#scope_export
SHA256_BYTES :: 32;

DIGEST_CHUNK_BYTES :: 1048576;
