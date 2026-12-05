#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// An APK file cut into the regions that the v2 signature covers.
//
// `data` holds the whole file. `content` (the entries), `signing_block` (empty unless `is_signed`),
// `central_directory` and `end_of_central_directory` are views into `data`. [apk_load] sets
// `entire_apk_is_loaded`; digesting, verifying and iterating all rely on it.
Android_Apk :: struct {
    filepath: string;
    zip_dir: ZipDir.Zip_Directory;
    entire_apk_is_loaded := true;
    data: string;
    content: string;
    signing_block: string;
    central_directory: string;
    end_of_central_directory: string;
    is_signed := false;
}

// The 16 bytes that close an APK signing block, just before the central directory.
ANDROID_APK_SIGNING_BLOCK_MAGIC :: "APK Sig Block 42";

// Reads the APK at `filepath` into memory and cuts it into its regions.
//
// Checks that the directory, the end record and the signing block sizes agree. When they do not, or the file
// cannot be read, it logs an error that also fails an assertion and returns an empty value. Pass the result to
// [apk_deinit] when done.
apk_load :: (filepath: string) -> Android_Apk {
    apk: Android_Apk;
    apk.filepath = filepath;
    directory_ok: bool;
    directory_ok, apk.zip_dir = ZipDir.load_zip_directory(filepath);
    if !directory_ok {
        zip_fail("APK ZIP directory could not be loaded");
        return .{};
    }

    loaded: bool;
    apk.data, loaded = Files.read_entire_file(filepath);
    if !loaded {
        apk_deinit(*apk);
        zip_fail("APK file could not be read");
        return .{};
    }

    if !split_apk_regions(*apk) {
        apk_deinit(*apk);
        zip_fail("APK record bounds, signatures or signing-block sizes are invalid");
        return .{};
    }

    return apk;
}

// Frees what [apk_load] allocated and zeroes `apk`.
apk_deinit :: (apk: *Android_Apk) {
    ZipDir.deinit(*apk.zip_dir);
    free(apk.data);
    memset(apk, 0, size_of(Android_Apk));
}

#scope_module
ZipDir :: #import "Zip_File_Directory";

// Finds the end record, then the central directory and the optional signing block before it, and stores views
// of each region in `apk`. Returns false when the layout is inconsistent.
split_apk_regions :: (apk: *Android_Apk) -> bool {
    data := apk.data;
    if data.count < ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE return false;

    // The end record sits at the tail; only its trailing comment (at most 0xffff bytes) can push it earlier.
    end_at := data.count - ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE;
    earliest := max(cast(s64) 0, data.count - (ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE + 0xffff));
    found := false;

    while end_at >= earliest {
        comment_length := zip_le16(data.data + end_at + 20);
        if zip_le32(data.data + end_at) == End_Record.MAGIC && end_at + ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE + comment_length == data.count {
            found = true;
            break;
        }

        end_at -= 1;
    }

    if !found return false;

    directory_offset := cast(s64) zip_le32(data.data + end_at + 16);
    directory_size := cast(s64) zip_le32(data.data + end_at + 12);

    if directory_offset > end_at || directory_size != end_at - directory_offset || directory_size < 4 return false;
    if zip_le32(data.data + directory_offset) != Central_Entry_Header.MAGIC return false;

    apk.central_directory = .{ directory_size, data.data + directory_offset };
    apk.end_of_central_directory = .{ data.count - end_at, data.data + end_at };
    content_end := directory_offset;

    // A signing block ends with its size (8 bytes) and the magic (16 bytes); its start repeats the size.
    if directory_offset >= 24 {
        tail: string = .{ 16, data.data + directory_offset - 16 };
        if tail == ANDROID_APK_SIGNING_BLOCK_MAGIC {
            block_size := zip_le64(data.data + directory_offset - 24);
            if block_size < 24 || block_size > cast(u64) (directory_offset - 8) return false;

            block_start := directory_offset - cast(s64) block_size - 8;
            if zip_le64(data.data + block_start) != block_size return false;

            apk.is_signed = true;
            apk.signing_block = .{ directory_offset - block_start, data.data + block_start };
            content_end = block_start;
        }
    }

    apk.content = .{ content_end, data.data };

    return true;
}
