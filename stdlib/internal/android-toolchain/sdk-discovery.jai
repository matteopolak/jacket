#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Locates the Android SDK folder; returns `true` and a copy of its path, which the caller frees.
//
// The first folder that exists wins, in this order: `~/Android/Sdk` (`~/AppData/Local/Android/Sdk` on
// Windows), `ANDROID_HOME`, `ANDROID_SDK_ROOT`, `ANDROID_SDK_HOME`. A set environment variable that does not
// name a folder logs a warning. Returns `false` and an empty string when no folder exists.
Tc_android_find_sdk_path :: () -> bool, string {
    S :: #import "System";
    home, have_home := S.get_home_directory();
    default_dir: string;

    if have_home {
        #if OS == .WINDOWS default_dir = join_dir(home, "AppData/Local/Android/Sdk");
        else default_dir = join_dir(home, "Android/Sdk");
    }

    defer free(default_dir);
    primary := env_value("ANDROID_HOME");
    legacy_root := env_value("ANDROID_SDK_ROOT");
    legacy_home := env_value("ANDROID_SDK_HOME");

    defer free(primary);
    defer free(legacy_root);
    defer free(legacy_home);

    return first_existing_directory(string.[default_dir, primary, legacy_root, legacy_home]);
}

// Locates `platform-tools/adb` in the SDK.
// Returns `true` and the path in temporary storage, or `false` and an empty string when the SDK or the file is missing.
Tc_is_adb_installed :: () -> bool, string {
    F :: #import "File_Utilities";
    found, sdk := Tc_android_find_sdk_path();

    defer free(sdk);
    if !found return false, "";

    #if OS == .WINDOWS path := join_dir(sdk, "platform-tools/adb.exe");
    else path := join_dir(sdk, "platform-tools/adb");
    defer free(path);
    if !F.file_exists(path) return false, "";

    return true, copy_temporary_string(path);
}

#scope_module
// Joins `suffix` onto `root` with exactly one `/`; trailing separators of `root` are dropped.
join_dir :: (root: string, suffix: string) -> string {
    base := root;
    while base.count > 1 && (base[base.count - 1] == #char "/" || base[base.count - 1] == #char "\\") base.count -= 1;

    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, base);
    if base.count > 0 && base[base.count - 1] != #char "/" && base[base.count - 1] != #char "\\" append(*builder, "/");

    append(*builder, suffix);

    return builder_to_string(*builder);
}

// Returns a copy of the first entry of `candidates` that is a folder; later entries that are set but not folders are warned about when reached.
first_existing_directory :: (candidates: [] string) -> bool, string {
    F :: #import "File_Utilities";

    for path, index: candidates {
        if path.count == 0 continue;
        directory, valid := F.is_directory(path);
        if directory && valid return true, copy_string(path);
        if index > 0 context.logger("Android SDK environment path is not a directory\n", context.logger_data, Log_Info.{ common_flags = .WARNING });
    }

    return false, "";
}
