// Whether something exists at `path`: a file or a directory. `false` for an empty path, a path with a NUL byte, or text that is not valid UTF-8.
//
// ```jai,only(windows)
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-exists.txt", base);
// defer file_delete(path);
// assert(!file_exists(path));
// assert(write_entire_file(path, "x"));
// assert(file_exists(path));
// ```
// Sources: [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 3:03:35], [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:00:11], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 2:21:45]
file_exists :: (file_path: string) -> bool {
    _, success := is_directory(file_path);
    return success;
}

// Whether `path` is a directory, as `(is_directory, success)`. A path that cannot be examined (missing, no permission, or not valid
// UTF-8) gives `(false, false)`, so `success` tells a file from nothing at all.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:12], [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 1:51:04], [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 1:05:55]
is_directory :: (path: string) -> bool, success: bool {
    name := Text.utf16_path(path);
    if !name return false, false;

    defer free(name);
    attributes := Windows_Api.GetFileAttributesW(name);
    if attributes == Windows_Api.INVALID_FILE_ATTRIBUTES return false, false;

    return (attributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0, true;
}

// When the file was last written, how many bytes it holds, and whether it exists: `(modtime, size, file_exists)`.
// For a missing file or an invalid path it returns `APOLLO_TIME_INVALID`, `0` and `false`. The time has the file system's
// resolution (100 ns ticks); compare two with `compare_apollo_times`.
// Sources: [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:15:36], [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:00:11], [@jblow-stream-2022-03-18-undo-situation, 2:27:12]
file_modtime_and_size :: (file_path: string) -> (modtime: Apollo_Time, size: s64, success: bool) {
    name := Text.utf16_path(file_path);
    if !name return APOLLO_TIME_INVALID, 0, false;

    defer free(name);
    data: Windows_Api.WIN32_FILE_ATTRIBUTE_DATA;
    if Windows_Api.GetFileAttributesExW(name, .GetFileExInfoStandard, *data) == 0 return APOLLO_TIME_INVALID, 0, false;

    size := ((cast(u64) data.nFileSizeHigh) << 32) | cast(u64) data.nFileSizeLow;
    if size > 0x7fffffffffffffff return APOLLO_TIME_INVALID, 0, false;

    return filetime_to_apollo(data.ftLastWriteTime), cast(s64) size, true;
}

// When the file was last written, and whether it exists; the same as `file_modtime_and_size` without the size.
//
// ```jai,only(windows)
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-file-modtime.txt", base);
// defer file_delete(path);
// assert(write_entire_file(path, "x"));
// time, found := file_modtime(path);
// assert(found && compare_apollo_times(time, APOLLO_TIME_INVALID) != 0);
// ```
// Sources: [@jblow-stream-2021-03-24-winning-weissman-trophy, 0:36:00], [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 1:14:36], [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:43:00]
file_modtime :: (file_path: string) -> (modtime: Apollo_Time, success: bool) {
    time, _, success := file_modtime_and_size(file_path);
    return time, success;
}

// Copies the file `source` to `dest`, replacing `dest` if it exists. Returns whether it worked.
//
// The system's copy is used, so the attributes of the file come along with the content. It fails when `source` is missing or
// is a directory, when the parent folder of `dest` is missing, or when `dest` is read-only. A failure is logged through
// `context.logger` when `silent` is `false`.
// Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:00], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:36:09], [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:52]
copy_file :: (source: string, dest: string, silent := true) -> bool {
    from := Text.utf16_path(source);
    if !from return false;

    defer free(from);
    to := Text.utf16_path(dest);
    if !to return false;

    defer free(to);
    success := Windows_Api.CopyFileW(from, to, 0) != 0;
    if !success && !silent context.logger("CopyFileW failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return success;
}

// Moves `old_filename` to `new_filename`, replacing a file already there. Returns whether it worked.
// It is a replacing move, so a reader sees the old file or the new one. To change a file safely, write the new content
// to a second file in the same folder and move it over the old one.
// Sources: [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:00:11], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:21], [@creikey/fastcord, src/discord/cookies.jai:243]
atomic_file_replace_or_just_rename_if_destination_file_does_not_exist :: (old_filename: string, new_filename: string) -> bool {
    from := Text.utf16_path(old_filename);
    if !from return false;

    defer free(from);
    to := Text.utf16_path(new_filename);
    if !to return false;

    defer free(to);

    return Windows_Api.MoveFileExW(from, to, Windows_Api.MOVEFILE_REPLACE_EXISTING) != 0;
}

// Calls `proc` with `user_data` for each entry of the directory `dir_name`, and returns `true` if every entry could be examined.
// With `recursive` the walk goes into sub-directories too.
//
// - The order is the file system's and is not sorted. `.` and `..` are skipped.
// - `visit_files`, `visit_directories` and `visit_symlinks` pick what `proc` hears about. Symbolic links and junctions count as
//   links whatever they point at.
// - A directory is entered whether or not it is reported. `proc` can stop that by setting `info.descend_into_directory` to
//   `false`, which needs `visit_directories` so that `proc` sees the directory.
// - `follow_directory_symlinks` decides whether links to directories are entered. A directory that is already being walked
//   further up is not entered again, so link cycles end.
// - `info` and its strings are valid only during the call. `full_name` joins with `/`.
//
// A missing or unreadable `dir_name` returns `false` without calling `proc`. An entry whose details cannot be read is reported
// with `had_error` set and makes the result `false`, but the walk goes on.
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:17:57], [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:12:34], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:59:46]
visit_files :: (dir_name: string, recursive: bool, user_data: $T, proc: (info: *File_Visit_Info, user_data: T), visit_files := true, visit_directories := false, visit_symlinks := true, follow_directory_symlinks := true) -> bool {
    ancestors: [..] Windows_Api.FILE_ID_INFO;
    defer array_free(ancestors);
    options := Visit_Options.{ visit_files, visit_directories, visit_symlinks, follow_directory_symlinks };
    return walk_directory(dir_name, recursive, user_data, proc, options, *ancestors);
}

// The files below the folder `path`, as full paths: `path` joined with each name with `/`. Directories are not listed.
// With `recursive` it also lists the files of every sub-folder. `follow_directory_symlinks` is as in `visit_files`.
//
// The order is the file system's. The array and every string in it are new allocations from `context.allocator`: free each
// string and then the array. A missing folder or a read error is logged, and the files found before it are still returned.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 2:36:16], [@jblow-stream-2021-03-22-making-gains, 2:53:46], [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 1:06:01]
file_list :: (path: string, recursive := false, follow_directory_symlinks := true) -> [] string {
    result: [..] string;
    collector :: (info: *File_Visit_Info, result: *[..] string) {
        if !info.is_directory && !info.had_error array_add(result, copy_string(info.full_name));
    }

    success := visit_files(path, recursive, *result, collector, follow_directory_symlinks = follow_directory_symlinks);

    if !success context.logger("file_list encountered a filesystem error\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return result;
}

// Copies the folder `source` and everything in it to `dest`, including empty sub-folders. Returns whether it all worked.
//
// `dest` and any missing parents are created; an existing `dest` is merged into, and files with the same names are replaced.
// It refuses (`false`, nothing copied) when `dest` is `source` or inside it, since that would never end. A failure
// part-way leaves what was copied so far.
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:52], [@davidcolson/photon, build.jai:122], [@rubenbala/uppies, build.jai:415]
copy_directory :: (source: string, dest: string) -> bool {
    source_id, valid := directory_identity(source);
    if !valid || dest.count == 0 return false;

    destination, resolved := absolute_path(dest);
    if !resolved return false;

    defer free(destination);
    ancestor := destination;
    while ancestor.count > 0 {
        if file_exists(ancestor) {
            identity, ok := directory_identity(ancestor);
            if !ok || same_identity(source_id, identity) return false;
        }

        parent := parent_path(ancestor);
        if parent.count >= ancestor.count break;

        ancestor = parent;
    }

    ancestors: [..] Windows_Api.FILE_ID_INFO;

    defer array_free(ancestors);

    if !make_directory(destination) return false;

    // A link in `source` can lead to a folder that holds `dest`, and the copy must not copy itself.
    dest_id, made := directory_identity(destination);
    if !made return false;

    array_add(*ancestors, dest_id);

    return copy_tree(source, destination, *ancestors);
}

// How many leading words of `path` exist: `(fully_exists, how_much_exists)`. It checks `a`, then `a/b`, then `a/b/c` and so on, and
// stops at the first that is missing. The count is `0` when even the first is missing and the number of words when all of them exist.
// An empty path is `(true, 0)`.
// Sources: [@gufnz/jai, updateIncludeVersions.jai:18], [@valignatev/hitboxer, linux.jai:1270], [@okmatija/prizm, source/app.jai:219]
how_much_of_path_exists_on_the_local_filesystem :: (path: Path) -> (fully_exists: bool, how_much_exists: s32) {
    found: s32;

    for i: 1..path.words.count {
        prefix := path_to_string(path, i);
        exists := file_exists(prefix);

        free(prefix);
        if !exists return false, found;

        found = cast(s32) i;
    }

    return true, found;
}

#scope_file
#import "Basic";

FILETIME_TICKS_PER_SECOND :: 10000000;
FILETIME_EPOCH_TO_UNIX_SECONDS :: 11644473600;
NANOSECONDS_PER_FILETIME_TICK :: 100;

Windows_Api :: #import "internal/bindings/windows-api/kernel";
Windows_Api_Errors :: #import "internal/bindings/windows-api/errors";
Text :: #import "internal/files/windows-text";
S :: #import "String";

Visit_Options :: struct {
    files: bool;
    directories: bool;
    symlinks: bool;
    follow: bool;
}

same_identity :: (a: Windows_Api.FILE_ID_INFO, b: Windows_Api.FILE_ID_INFO) -> bool {
    if a.VolumeSerialNumber != b.VolumeSerialNumber return false;
    for i: 0..15 if a.FileId.Identifier[i] != b.FileId.Identifier[i] return false;
    return true;
}

directory_identity :: (path: string) -> Windows_Api.FILE_ID_INFO, bool {
    directory, exists := is_directory(path);
    if !directory || !exists return .{}, false;

    name := Text.utf16_path(path);
    if !name return .{}, false;

    defer free(name);
    handle := Windows_Api.CreateFileW(name, 0, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);
    if handle == Windows_Api.INVALID_HANDLE_VALUE return .{}, false;

    identity: Windows_Api.FILE_ID_INFO;
    success := Windows_Api.GetFileInformationByHandleEx(handle, .FileIdInfo, *identity, size_of(Windows_Api.FILE_ID_INFO)) != 0;

    // FAT32 and exFAT have no `FileIdInfo`; the older volume serial and file index tell folders apart there.
    if !success {
        information: Windows_Api.BY_HANDLE_FILE_INFORMATION;

        success = Windows_Api.GetFileInformationByHandle(handle, *information) != 0;

        if success {
            identity = .{};
            identity.VolumeSerialNumber = information.dwVolumeSerialNumber;
            index := ((cast(u64) information.nFileIndexHigh) << 32) | cast(u64) information.nFileIndexLow;

            for 0..7 identity.FileId.Identifier[it] = cast(u8) ((index >> (8 * it)) & 0xff);
        }
    }

    if Windows_Api.CloseHandle(handle) == 0 success = false;

    return identity, success;
}

// Whether the link at `path` names a folder that is not there. There is nothing below such a link to visit.
leads_nowhere :: (path: string) -> bool {
    name := Text.utf16_path(path);
    if !name return false;

    defer free(name);

    handle := Windows_Api.CreateFileW(name, 0, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);
    error := Windows_Api.GetLastError();

    if handle != Windows_Api.INVALID_HANDLE_VALUE {
        Windows_Api.CloseHandle(handle);
        return false;
    }

    return error == Windows_Api_Errors.ERROR_FILE_NOT_FOUND || error == Windows_Api_Errors.ERROR_PATH_NOT_FOUND;
}

#scope_module

// Whether `path` is itself a symbolic link or a junction. It asks the path, so it holds however the name is
// spelled, also when the folder above cannot be listed.
path_is_link :: (path: string) -> bool {
    name := Text.utf16_path(path);
    if !name return false;

    defer free(name);

    flags: u32 = Windows_Api.FILE_FLAG_BACKUP_SEMANTICS | Windows_Api.FILE_FLAG_OPEN_REPARSE_POINT;
    handle := Windows_Api.CreateFileW(name, 0, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE, null, Windows_Api.OPEN_EXISTING, flags, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return false;

    defer Windows_Api.CloseHandle(handle);

    tag: Windows_Api.FILE_ATTRIBUTE_TAG_INFO;
    if Windows_Api.GetFileInformationByHandleEx(handle, .FileAttributeTagInfo, *tag, size_of(Windows_Api.FILE_ATTRIBUTE_TAG_INFO)) == 0 return false;

    return (tag.FileAttributes & Windows_Api.FILE_ATTRIBUTE_REPARSE_POINT) != 0 && (tag.ReparseTag == 0xa000000c || tag.ReparseTag == 0xa0000003);
}

#scope_file

walk_directory :: (path: string, recursive: bool, user_data: $T, proc: (info: *File_Visit_Info, user_data: T), options: Visit_Options, ancestors: *[..] Windows_Api.FILE_ID_INFO) -> bool {
    identity, valid := directory_identity(path);
    if !valid return false;
    for ancestor: ancestors.* if same_identity(identity, ancestor) return true;

    array_add(ancestors, identity);
    defer ancestors.count -= 1;
    pattern := S.path_join(path, "*");

    defer free(pattern);
    name := Text.utf16_path(pattern);
    if !name return false;

    defer free(name);
    entry: Windows_Api.WIN32_FIND_DATAW;
    handle := Windows_Api.FindFirstFileW(name, *entry);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return Windows_Api.GetLastError() == Windows_Api_Errors.ERROR_FILE_NOT_FOUND;

    success := true;

    while true {
        short, converted := Text.from_utf16(entry.cFileName.data);
        if !converted success = false;
        else {
            defer free(short);

            if short != "." && short != ".." {
                full := S.path_join(path, short, separator = #char "/");

                defer free(full);
                info: File_Visit_Info;
                info.short_name = short;
                info.full_name = full;
                info.modification_time = filetime_to_apollo(entry.ftLastWriteTime);
                size := ((cast(u64) entry.nFileSizeHigh) << 32) | cast(u64) entry.nFileSizeLow;
                if size > 0x7fffffffffffffff {
                    info.had_error = true;
                    success = false;
                } else info.size = cast(s64) size;

                info.is_directory = (entry.dwFileAttributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0;
                // Reparse points also include non-link facilities; recognize link/junction tags.
                info.is_symlink = entry.dwReserved0 == 0xa000000c || entry.dwReserved0 == 0xa0000003;
                can_descend := recursive && info.is_directory && (!info.is_symlink || options.follow && !leads_nowhere(full));

                info.descend_into_directory = can_descend;
                selected := ifx info.is_symlink then options.symlinks else ifx info.is_directory then options.directories else options.files;
                if selected proc(*info, user_data);

                if can_descend && info.descend_into_directory && !info.had_error {
                    if !walk_directory(full, true, user_data, proc, options, ancestors) success = false;
                }
            }
        }

        if Windows_Api.FindNextFileW(handle, *entry) == 0 {
            if Windows_Api.GetLastError() != 18 success = false;
            break;
        }
    }

    if Windows_Api.FindClose(handle) == 0 success = false;

    return success;
}

absolute_path :: (path: string) -> string, bool {
    name := Text.to_utf16(path);
    if !name return "", false;

    defer free(name);
    capacity: u32 = 256;

    while true {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);
        if !buffer return "", false;

        count := Windows_Api.GetFullPathNameW(name, capacity, buffer, null);
        if count == 0 {
            free(buffer);
            return "", false;
        }

        if count < capacity {
            result, ok := Text.from_utf16(buffer, cast(s32) count);
            free(buffer);
            return result, ok;
        }

        free(buffer);
        if count > 0x7fffffff return "", false;

        capacity = count;
    }

    return "", false;
}

parent_path :: (path: string) -> string {
    trimmed := path;
    while trimmed.count > 0 && S.is_any(trimmed[trimmed.count - 1], "/\\") {
        if trimmed.count == 3 && trimmed[1] == #char ":" break;
        trimmed.count -= 1;
    }

    return S.path_strip_filename(trimmed);
}

make_directory :: (path: string) -> bool {
    directory, exists := is_directory(path);
    if exists return directory;

    parent := parent_path(path);
    if parent.count > 0 && parent.count < path.count {
        if !make_directory(parent) return false;
    }

    name := Text.utf16_path(path);
    if !name return false;

    defer free(name);
    if Windows_Api.CreateDirectoryW(name, null) != 0 return true;

    directory, exists = is_directory(path);

    return exists && directory;
}

Copy_State :: struct {
    destination: string;
    ancestors: *[..] Windows_Api.FILE_ID_INFO;
    success := true;
}

copy_tree :: (source: string, dest: string, ancestors: *[..] Windows_Api.FILE_ID_INFO) -> bool {
    identity, valid := directory_identity(source);
    if !valid return false;
    // A link back up is left out, as `visit_files` leaves it out.
    for ancestor: ancestors.* if same_identity(identity, ancestor) return true;

    array_add(ancestors, identity);
    defer ancestors.count -= 1;
    if !make_directory(dest) return false;

    state := Copy_State.{ destination = dest, ancestors = ancestors };
    copier :: (info: *File_Visit_Info, state: *Copy_State) {
        if !state.success return;

        if info.had_error {
            state.success = false;
            return;
        }

        destination := S.path_join(state.destination, info.short_name);

        defer free(destination);
        if info.is_directory state.success = copy_tree(info.full_name, destination, state.ancestors);
        else state.success = copy_file(info.full_name, destination);
    }

    visited := visit_files(source, false, *state, copier, visit_directories = true);

    return visited && state.success;
}

filetime_to_apollo :: (time: Windows_Api.FILETIME) -> Apollo_Time #no_aoc {
    ticks := ((cast(u64) time.dwHighDateTime) << 32) | cast(u64) time.dwLowDateTime;
    seconds := seconds_to_apollo(cast(s64) (ticks / FILETIME_TICKS_PER_SECOND) - FILETIME_EPOCH_TO_UNIX_SECONDS);
    fraction := nanoseconds_to_apollo(cast(s64) (ticks % FILETIME_TICKS_PER_SECOND) * NANOSECONDS_PER_FILETIME_TICK);
    low := seconds.low + fraction.low;
    high := seconds.high + fraction.high;

    if low < seconds.low high += 1;

    epoch_low := low + APOLLO_TIME_FOR_JAN_1_1970.low;

    high += APOLLO_TIME_FOR_JAN_1_1970.high;
    if epoch_low < low high += 1;

    return .{ epoch_low, high };
}
