// Finds the installed Windows SDK, as `find_windows_kit_root(version)` or `find_windows_kit_root()`.
//
// - `find_windows_kit_root(version)` returns the install root stored in the registry value named `version`,
//   such as `KitsRoot10`, in temporary storage, or an empty string when there is none.
// - `find_windows_kit_root()` prefers the Windows 10 SDK and falls back to the 8.1 one. It returns the
//   directory of the newest SDK version and `windows_version` 10 or 8, or `""` and 0 when none is
//   installed. The string is allocated; the caller frees it.
// Sources: [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:59:19], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:46:53], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 2:21:51]
find_windows_kit_root :: (version: string) -> string {
    return registry_text("SOFTWARE\\Microsoft\\Windows Kits\\Installed Roots", version);
}

// Like the first overload without `version`: finds the newest installed SDK, preferring Windows 10, and
// returns its directory and the major version (10 or 8), or `""` and 0 when none is installed.
// Sources: [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:59:19], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:46:53], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 2:21:51]
find_windows_kit_root :: () -> (root: string, windows_version: s32) {
    ten := find_windows_kit_root("KitsRoot10");
    selected := select_sdk_directory(ten, 4, "");

    if selected.count > 0 return selected, 10;

    eight := find_windows_kit_root("KitsRoot81");

    selected = select_sdk_directory(eight, 2, "winv");
    if selected.count > 0 return selected, 8;

    return "", 0;
}

// Finds the x64 Visual C++ runtime library and linker directories.
//
// Uses the toolset a developer prompt names in `VCToolsInstallDir` first, then the installed Visual
// Studio instances, then the registry entries of the 2015 to 2010 releases. Returns empty strings when
// none has the runtime library. The strings are in temporary storage.
//
// - library_path: the directory that holds `vcruntime.lib`.
// - linker_path: the directory that holds the linker.
// Sources: [@jblow-stream-2019-01-29-compiler-programming-finishing-visual-studio, 0:22:59], [@gufnz/jai, oldModules/BuildCpp.jai:45], [@davidcolson/photon, source/language.jai:939]
find_visual_studio_in_a_ridiculous_garbage_way :: () -> (library_path := "", linker_path := "") {
    toolset := Strings.trim_right(Environment.environment_variable("VCToolsInstallDir"), "\\/");
    if toolset.count > 0 {
        library := B.tprint("%/lib/x64", toolset);
        if has_runtime_library(library) return library, B.tprint("%/bin/Hostx64/x64", toolset);
    }

    library, linker := discover_setup_instances();
    if library.count > 0 return library, linker;

    versions: [4] string = .["14.0", "12.0", "11.0", "10.0"];
    for version: versions {
        installation := registry_text("SOFTWARE\\Microsoft\\VisualStudio\\SxS\\VS7", version);
        if installation.count == 0 continue;

        library = B.tprint("%/VC/Lib/amd64", installation);
        linker = B.tprint("%/VC/bin", installation);
        if has_runtime_library(library) return library, linker;
    }

    return "", "";
}

#scope_file
Environment :: #import "Extensions/Environment";
Files :: #import "File";
Utilities :: #import "File_Utilities";
Strings :: #import "String";
Versions :: #import "internal/resource-wire/tool-versions";

registry_text :: (key_name: string, value_name: string) -> string {
    key_path := Paths.to_utf16(key_name);
    value_path := Paths.to_utf16(value_name);

    defer B.free(key_path);
    defer B.free(value_path);
    if !key_path || !value_path return "";

    views: [2] Windows_Api.REGSAM = .[Windows_Api.KEY_WOW64_32KEY, Windows_Api.KEY_WOW64_64KEY];
    for view: views {
        key: Windows_Api.HKEY;
        if Windows_Api.RegOpenKeyExW(Windows_Api.HKEY_LOCAL_MACHINE, key_path, 0, Windows_Api.KEY_READ | view, *key) != 0 continue;

        defer close_registry_key(key);
        kind: u32;
        byte_count: u32;

        if Windows_Api.RegQueryValueExW(key, value_path, null, *kind, null, *byte_count) != 0 || kind != 1 || byte_count < 2 || byte_count % 2 != 0 continue;

        storage := cast(*u8) B.alloc(cast(s64) byte_count + 2);
        if !storage return "";

        defer B.free(storage);
        capacity := byte_count;
        if Windows_Api.RegQueryValueExW(key, value_path, null, *kind, storage, *capacity) != 0 || kind != 1 || capacity > byte_count || capacity % 2 != 0 continue;

        units := cast(*u16) storage;
        units[capacity / 2] = 0;
        count := cast(s32) (capacity / 2);
        if count > 0 && units[count - 1] == 0 count -= 1;

        converted, valid := Paths.from_utf16(units, count);
        if !valid continue;

        defer B.free(converted);

        return B.copy_temporary_string(converted);
    }

    return "";
}

close_registry_key :: (key: Windows_Api.HKEY) {
    status := Windows_Api.RegCloseKey(key);
    if status != 0 B.log_error("Registry key close failed (Win32 error %)", status);
}

Version_Selection :: struct {
    fields: s32;
    prefix: string;
    best: string;
    digits: [4] u32;
}

consider_directory :: (info: *Utilities.File_Visit_Info, selection: *Version_Selection) {
    if info.had_error || !info.is_directory return;

    valid, digits := Versions.parse_version(info.short_name, selection.fields, selection.prefix);
    if !valid || (selection.best.count > 0 && !Versions.is_later(digits, selection.digits)) return;

    B.free(selection.best);
    selection.best = B.copy_string(info.full_name);
    selection.digits = digits;
}

select_sdk_directory :: (root: string, fields: s32, prefix: string) -> string {
    if root.count == 0 return "";

    directory := B.sprint("%/Lib", root);

    defer B.free(directory);
    selection := Version_Selection.{ fields = fields, prefix = prefix };
    success := Utilities.visit_files(directory, false, *selection, consider_directory, visit_files = false, visit_directories = true, visit_symlinks = false, follow_directory_symlinks = false);

    if !success {
        B.free(selection.best);
        return "";
    }

    return selection.best;
}

#scope_module
has_runtime_library :: (library: string) -> bool {
    filename := B.tprint("%/vcruntime.lib", library);
    return Utilities.file_exists(filename);
}
