// Copies `local_source` to `remote_destination` on the device with `adb push`.
//
// `only_update_newer_files` passes `--sync`, and `dry_run` passes `-n`. A compression algorithm, or
// `disable_compression`, but not both, can be chosen; combining them fails an assertion.
// Sources: [@spanzeri/jai-slang-bindings, test/build_android.jai:212]
adb_push :: (local_source: string, remote_destination: string, only_update_newer_files := false, dry_run := false, compression_algorithm := Tc_Adb_Compression_Algorithm.UNSPECIFIED, disable_compression := false) -> bool {
    arguments: [..] string;

    defer array_free(arguments);
    array_add(*arguments, "push");
    if only_update_newer_files array_add(*arguments, "--sync");
    if dry_run array_add(*arguments, "-n");
    if !compression_arguments(*arguments, compression_algorithm, disable_compression) return false;

    array_add(*arguments, local_source);
    array_add(*arguments, remote_destination);

    return discard_capture(arguments);
}

#scope_module

#scope_file

discard_capture :: (arguments: [] string) -> bool {
    success, output, errors := adb(..arguments);
    defer free(output);
    defer free(errors);
    return success;
}

compression_arguments :: (arguments: *[..] string, algorithm: Tc_Adb_Compression_Algorithm, disabled: bool) -> bool {
    if disabled {
        if algorithm != .UNSPECIFIED {
            adb_failure("ADB compression algorithm conflicts with disabled compression");
            return false;
        }

        array_add(arguments, "-Z");

        return true;
    }

    if algorithm == .UNSPECIFIED return true;

    name: string;
    if algorithm == .ANY name = "any";
    else if algorithm == .NONE name = "none";
    else if algorithm == .BROTLI name = "brotli";
    else if algorithm == .LZ4 name = "lz4";
    else if algorithm == .ZSTD name = "zstd";
    else {
        context.logger("unsupported ADB compression algorithm\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false;
    }

    array_add(arguments, "-z");
    array_add(arguments, name);

    return true;
}

#scope_file
#import "internal/android-toolchain";
