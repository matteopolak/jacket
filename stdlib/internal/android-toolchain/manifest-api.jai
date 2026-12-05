#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Frees everything `manifest` owns, then zeroes it.
//
// That is the pool strings, the arrays filled while parsing, and `raw_data` when `free_data_on_deinit` is set.
Tc_deinit :: (using manifest: *Tc_Android_Manifest_Binary) {
    for s: string_pool free(s);

    free(string_pool.data);
    free(resource_ids.data);
    for e: elements free(e.attributes.data);

    array_free(elements);
    if free_data_on_deinit free(raw_data);

    memset(manifest, 0, size_of(Tc_Android_Manifest_Binary));
}

// Parses the binary `AndroidManifest.xml` held in `data`.
//
// Returns true and the manifest, or false and an empty manifest when `data` is not binary XML the reader
// supports. The manifest points at `data` through `raw_data` instead of copying it, so `data` must outlive the
// manifest and stays owned by the caller. `filename` only labels the message printed when
// `report_rejected_manifests` is set.
read_binary_manifest_from_memory :: (data: string, filename := "<memory>") -> bool, Tc_Android_Manifest_Binary {
    result: Tc_Android_Manifest_Binary;
    result.raw_data = data;
    if !parse_binary_manifest(*result) {
        Tc_deinit(*result);
        if report_rejected_manifests print("Invalid binary manifest: %\n", filename);
        return false, .{};
    }

    return true, result;
}

// Reads the `AndroidManifest.xml` entry of the APK at `apk_filename` and parses it.
//
// The entry may be stored or deflated, and its CRC-32 must match the one in the ZIP directory. Returns true and
// the manifest, or false and an empty manifest when there is no such entry, it is damaged, it uses another
// method, or it does not parse. The manifest owns its bytes; [Tc_deinit] frees them.
Tc_read_binary_manifest_from_apk :: (apk_filename: string) -> bool, Tc_Android_Manifest_Binary {
    apk := apk_load(apk_filename);

    defer apk_deinit(*apk);

    for entry: apk {
        if entry.filename != "AndroidManifest.xml" continue;
        if entry.offset > apk.data.count || entry.compressed_size > apk.data.count - entry.offset return false, .{};

        stored := string.{ entry.compressed_size, apk.data.data + entry.offset };
        contents: string;

        if entry.compression_method == .NONE {
            if entry.compressed_size != entry.uncompressed_size return false, .{};
            contents = copy_string(stored);
        } else if entry.compression_method == .DEFLATE {
            inflated: bool;
            inflated, contents = inflate_exactly(stored, entry.uncompressed_size);
            if !inflated return false, .{};
        } else return false, .{};

        if zip_checksum(contents) != apk.zip_dir.entries[it_index].crc {
            free(contents);
            return false, .{};
        }

        ok, manifest := read_binary_manifest_from_memory(contents, apk_filename);
        if !ok {
            free(contents);
            return false, .{};
        }

        manifest.free_data_on_deinit = true;

        return true, manifest;
    }

    return false, .{};
}

// Encodes the binary `AndroidManifest.xml` for `config`.
//
// Returns true and the bytes, which the caller frees, or false and an empty string when encoding fails.
write_binary_app_manifest_to_memory :: (config: Android_Project_Config) -> bool, string {
    b: String_Builder;
    defer free_buffers(*b);
    if !write_binary_app_manifest_to_builder(*b, config) return false, "";
    return true, builder_to_string(*b);
}

// Appends the binary `AndroidManifest.xml` for `config` to `b`. Returns false when encoding fails.
write_binary_app_manifest_to_builder :: (b: *String_Builder, config: Android_Project_Config) -> bool {
    return encode_binary_manifest(b, config);
}
