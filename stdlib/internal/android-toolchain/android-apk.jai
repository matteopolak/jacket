#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// An APK file cut into the regions that the v2 signature covers.
//
// `data` holds the whole file. `content` (the entries), `signing_block` (empty unless `is_signed`),
// `central_directory` and `end_of_central_directory` are views into `data`. [read_apk_image] sets
// `entire_apk_is_loaded`; digesting, verifying and iterating all rely on it.
Apk_Image :: struct {
    filepath: string;
    zip_dir: Archive_Directory.Zip_Directory;
    entire_apk_is_loaded := true;
    data: string;
    content: string;
    signing_block: string;
    central_directory: string;
    end_of_central_directory: string;
    is_signed := false;
}

// Where one entry of an APK keeps its data.
//
// `offset` is where the stored or deflated bytes start in the file, `compressed_size` and `uncompressed_size`
// their sizes.
Apk_Entry :: struct {
    filename: string;
    method: Entry_Method;
    compressed_size: u32;
    uncompressed_size: u32;
    offset: u32;
}

// Locates the data of entry `index` of the ZIP directory of `apk`, reading its local header.
//
// Returns false when the local header is truncated, has the wrong signature, or the data lies outside the
// content region. The sizes are the central directory's: a local header may leave them to a data descriptor.
apk_entry_at :: (apk: Apk_Image, index: s64) -> bool, Apk_Entry {
    source := apk.zip_dir.entries[index];
    at := cast(s64) source.chunk_offset;

    if at > apk.content.count - LOCAL_ENTRY_HEADER_SIZE return false, .{};

    header := apk.content.data + at;
    if wire_u32(header) != Local_Entry_Header.MAGIC return false, .{};

    payload := at + LOCAL_ENTRY_HEADER_SIZE + wire_u16(header + 26) + wire_u16(header + 28);
    compressed := source.compressed_len;

    if payload > apk.content.count || compressed > cast(u64) (apk.content.count - payload) || payload > 0xffffffff return false, .{};

    return true, .{ source.filename, cast(Entry_Method) wire_u16(header + 8), compressed, source.chunk_len, cast(u32) payload };
}

// The 16 bytes that close an APK signing block, just before the central directory.
SIGNING_BLOCK_TRAILER_MAGIC :: "APK Sig Block 42";

// Reads the APK at `filepath` into memory and cuts it into its regions.
//
// Checks that the directory, the end record and the signing block sizes agree. When they do not, or the file
// cannot be read, it logs an error that also fails an assertion and returns an empty value. Pass the result to
// [release_apk_image] when done.
read_apk_image :: (filepath: string) -> Apk_Image {
    apk: Apk_Image;
    apk.filepath = filepath;
    directory_ok: bool;
    directory_ok, apk.zip_dir = Archive_Directory.read_central_directory(filepath);
    if !directory_ok {
        archive_fail("APK ZIP directory could not be loaded");
        return .{};
    }

    loaded: bool;
    apk.data, loaded = Files.read_entire_file(filepath);
    if !loaded {
        release_apk_image(*apk);
        archive_fail("APK file could not be read");
        return .{};
    }

    if !carve_apk_regions(*apk) {
        release_apk_image(*apk);
        archive_fail("APK record bounds, signatures or signing-block sizes are invalid");
        return .{};
    }

    return apk;
}

// Frees what [read_apk_image] allocated and zeroes `apk`.
release_apk_image :: (apk: *Apk_Image) {
    Archive_Directory.release_central_directory(*apk.zip_dir);
    free(apk.data);
    memset(apk, 0, size_of(Apk_Image));
}

#scope_module
Archive_Directory :: #import "internal/archives/central-directory";

// Finds the end record, then the central directory and the optional signing block before it, and stores views
// of each region in `apk`. Returns false when the layout is inconsistent.
carve_apk_regions :: (apk: *Apk_Image) -> bool {
    data := apk.data;
    if data.count < END_RECORD_BYTES return false;

    // The end record sits at the tail; only its trailing comment (at most 0xffff bytes) can push it earlier.
    end_at := data.count - END_RECORD_BYTES;
    earliest := max(cast(s64) 0, data.count - (END_RECORD_BYTES + 0xffff));
    found := false;

    while end_at >= earliest {
        comment_length := wire_u16(data.data + end_at + 20);
        if wire_u32(data.data + end_at) == End_Record.MAGIC && end_at + END_RECORD_BYTES + comment_length == data.count {
            found = true;
            break;
        }

        end_at -= 1;
    }

    if !found return false;

    directory_offset := cast(s64) wire_u32(data.data + end_at + 16);
    directory_size := cast(s64) wire_u32(data.data + end_at + 12);

    if directory_offset > end_at || directory_size != end_at - directory_offset || directory_size < 4 return false;
    if wire_u32(data.data + directory_offset) != Central_Entry_Header.MAGIC return false;

    apk.central_directory = .{ directory_size, data.data + directory_offset };
    apk.end_of_central_directory = .{ data.count - end_at, data.data + end_at };
    content_end := directory_offset;

    // A signing block ends with its size (8 bytes) and the magic (16 bytes); its start repeats the size.
    if directory_offset >= 24 {
        tail: string = .{ 16, data.data + directory_offset - 16 };
        if tail == SIGNING_BLOCK_TRAILER_MAGIC {
            block_size := wire_u64(data.data + directory_offset - 24);
            if block_size < 24 || block_size > cast(u64) (directory_offset - 8) return false;

            block_start := directory_offset - cast(s64) block_size - 8;
            if wire_u64(data.data + block_start) != block_size return false;

            apk.is_signed = true;
            apk.signing_block = .{ directory_offset - block_start, data.data + block_start };
            content_end = block_start;
        }
    }

    apk.content = .{ content_end, data.data };

    return true;
}
