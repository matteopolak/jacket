#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Frees everything `manifest` owns and zeroes it.
//
// Frees the strings and arrays that reading allocated, and `raw_data` when `free_data_on_deinit` is set.
Tc_deinit :: (using manifest: *Tc_Android_Manifest_Binary) {
    for s: string_pool free(s);

    free(string_pool.data);
    free(resource_ids.data);
    for e: elements free(e.attributes.data);

    array_free(elements);
    if free_data_on_deinit free(raw_data);

    memset(manifest, 0, size_of(Tc_Android_Manifest_Binary));
}

// Parses the binary `AndroidManifest.xml` in `data`.
//
// Returns `true` and the manifest, or `false` and an empty manifest when the data is not a supported binary
// XML document. The manifest keeps `data` as `raw_data` without copying it, so `data` must outlive it and the
// caller keeps ownership. `filename` only names the input in the debug message.
read_binary_manifest_from_memory :: (data: string, filename := "<memory>") -> bool, Tc_Android_Manifest_Binary {
    result: Tc_Android_Manifest_Binary;
    result.raw_data = data;
    if !am_read(*result) {
        Tc_deinit(*result);
        if __debug_manifest_reading print("Invalid binary manifest: %\n", filename);
        return false, .{};
    }

    return true, result;
}

// Reads the binary `AndroidManifest.xml` entry out of the APK `apk_filename`.
//
// Accepts stored and DEFLATE entries and checks the entry's CRC-32 against the ZIP directory; any other
// compression method fails. Returns `true` and the manifest, or `false` and an empty manifest when the APK has
// no such entry or the entry is damaged or invalid. The manifest owns its data; [deinit] frees it.
Tc_read_binary_manifest_from_apk :: (apk_filename: string) -> bool, Tc_Android_Manifest_Binary {
    apk := apk_load(apk_filename);

    defer apk_deinit(*apk);

    for entry: apk {
        if entry.filename != "AndroidManifest.xml" continue;
        if entry.offset > apk.data.count || entry.compressed_size > apk.data.count - entry.offset return false, .{};

        compressed := string.{ entry.compressed_size, apk.data.data + entry.offset };
        data: string;

        if entry.compression_method == .NONE {
            if entry.compressed_size != entry.uncompressed_size return false, .{};
            data = copy_string(compressed);
        } else if entry.compression_method == .DEFLATE {
            decoded: bool;
            decoded, data = am_inflate(compressed, entry.uncompressed_size);
            if !decoded return false, .{};
        } else return false, .{};

        if zip_crc32(data) != apk.zip_dir.entries[it_index].crc {
            free(data);
            return false, .{};
        }

        ok, result := read_binary_manifest_from_memory(data, apk_filename);
        if !ok {
            free(data);
            return false, .{};
        }

        result.free_data_on_deinit = true;

        return true, result;
    }

    return false, .{};
}

// Encodes the binary `AndroidManifest.xml` for `config`.
//
// Returns `true` and the bytes, which the caller frees, or `false` and an empty string when encoding fails.
write_binary_app_manifest_to_memory :: (config: Android_Project_Config) -> bool, string {
    b: String_Builder;
    defer free_buffers(*b);
    if !write_binary_app_manifest_to_builder(*b, config) return false, "";
    return true, builder_to_string(*b);
}

// Appends the binary `AndroidManifest.xml` for `config` to `b`. Returns `false` when encoding fails.
write_binary_app_manifest_to_builder :: (b: *String_Builder, config: Android_Project_Config) -> bool {
    return am_write(b, config);
}
