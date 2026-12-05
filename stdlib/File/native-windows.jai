#assert size_of(File) == 8;
#assert size_of(File_Map_Info) == 32;

// An open file. It holds the operating system's `HANDLE` and nothing else, so a copy of a `File` is the same open file, not
// a second one. Get one from `file_open`, and give it back with `file_close` exactly once.
//
// A zero `File` is not open: `is_valid` is `false` for it and every procedure fails on it. Reads and writes go straight to
// the system without a buffer of ours in between.
//
// ```jai,only(windows)
// file, ok := file_open("jai-doc-no-such-file.txt");
// assert(!ok && !is_valid(file));
// ```
// Sources: [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 5:00:22], [@jblow-stream-2020-06-22-programming-compiler-stuff, 1:41:49], [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:12:00]
File :: struct {
    handle: Windows_Api.HANDLE;
}

// Opens the file `name` and returns it with `true`, or a closed file and `false` when that fails.
//
// - By default it opens an existing file for reading; a missing file is a failure.
// - `for_writing` opens for writing and creates the file when missing; an existing one is cut to nothing, unless
//   `keep_existing_content` is set, which keeps its bytes and starts at the first one (it does not append: use
//   `file_seek(file, 0, .END)` first). Without `for_writing` that flag does nothing.
//
// `name` is UTF-8 and is converted to UTF-16 for the system; text that is not valid UTF-8, an empty name, and a name with a
// NUL byte are refused. `/` and `\` both separate directories. Other programs may open, write and delete the file while it is
// open. A failure is logged as an error through `context.logger` only when `log_errors` is `true`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-file-open.txt", base);
// defer file_delete(path);
//
// _, found := file_open(path);
// assert(!found); // reading needs an existing file
//
// file, ok := file_open(path, for_writing = true);
// assert(ok && file_write(*file, "hello"));
// file_close(*file);
//
// // Keeping the content starts at the first byte, so this overwrites it.
// file, ok = file_open(path, for_writing = true, keep_existing_content = true);
// assert(ok && file_write(*file, "J"));
// file_close(*file);
//
// text, read_ok := read_entire_file(path);
// assert(read_ok && text == "Jello");
// free(text);
// ```
// Sources: [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 5:00:17], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:42:50], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27]
file_open :: (name: string, for_writing := false, keep_existing_content := false, log_errors := false) -> File, bool {
    path := Text.utf16_path(name);

    defer free(path);
    file: File = .{ Windows_Api.INVALID_HANDLE_VALUE };

    if path {
        access: u32 = Windows_Api.GENERIC_READ;
        creation: u32 = Windows_Api.OPEN_EXISTING;

        if for_writing {
            access |= Windows_Api.GENERIC_WRITE;
            creation = Windows_Api.CREATE_ALWAYS;
            if keep_existing_content creation = Windows_Api.OPEN_ALWAYS;
        }

        file.handle = Windows_Api.CreateFileW(path, access, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE,
                                   null, creation, Windows_Api.FILE_ATTRIBUTE_NORMAL, null);
    }

    ok := is_valid(file);
    if !ok && log_errors context.logger("file_open failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return file, ok;
} @Opens

// Whether `file` is open: `false` for a zero `File`, for one `file_open` failed to open, and for one `file_close` closed.
//
// ```jai,only(windows)
// file, ok := file_open("jai-doc-no-such-file.txt");
// assert(!ok && !is_valid(file));
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:54:07], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:04], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 0:51:48]
is_valid :: (file: File) -> bool {
    return file.handle != null && file.handle != Windows_Api.INVALID_HANDLE_VALUE;
}

// Closes `file` and sets it to the closed state. A file that is already closed, or was never opened, is left alone, so closing
// twice is safe. A failure to close is logged and leaves the handle as it was.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-close.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "x"));
// file, ok := file_open(path);
// assert(ok && is_valid(file));
// file_close(*file);
// assert(!is_valid(file));
// file_close(*file); // closing twice is fine
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:03:19], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:42:50], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27]
file_close :: (file: *File) {
    if is_valid(file.*) {
        if Windows_Api.CloseHandle(file.handle) == 0 {
            context.logger("file_close failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            return;
        }
    }

    file.handle = Windows_Api.INVALID_HANDLE_VALUE;
}

// Reads up to `bytes_to_read` bytes from the current position into `vdata`, and returns `(success, total_read)`.
//
// It keeps reading until the count is met or the end is reached, so a short count with `true` means the end of the file (or
// of a pipe whose writer closed), and `0` means it is at the end. A closed file, a `null` buffer or a count of `0` or less
// fails with `0` bytes. A read error gives `false` with the bytes that did arrive. The position moves by `total_read`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-file-read.bin", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
//
// buffer: [4] u8;
// success, count := file_read(file, buffer.data, buffer.count);
// assert(success && count == 4 && buffer[0] == #char "a");
// success, count = file_read(file, buffer.data, buffer.count);
// assert(success && count == 2); // short: the end of the file
// success, count = file_read(file, buffer.data, buffer.count);
// assert(success && count == 0); // at the end
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:02:23], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:10], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:04]
file_read :: (f: File, vdata: *void, bytes_to_read: s64) -> (success: bool, total_read: s64) {
    if !is_valid(f) || !vdata || bytes_to_read <= 0 return false, 0;

    total: s64;
    while total < bytes_to_read {
        chunk := cast(u32) min(bytes_to_read - total, 0x7fffffff);
        received: u32;
        ok := Windows_Api.ReadFile(f.handle, cast(*u8) vdata + total, chunk, *received, null);

        total += received;

        if ok == 0 {
            error := Windows_Api.GetLastError();
            // Synchronous pipes report their closed writer as BROKEN_PIPE;
            // HANDLE_EOF is the native explicit end-of-file status.
            if error == Windows_Api.ERROR_BROKEN_PIPE || error == ERROR_HANDLE_EOF return true, total;

            return false, total;
        }

        if received < chunk break;
    }

    return true, total;
}

// Writes `length` bytes at `data` at the current position. Returns `false` for a closed file, a negative `length`, `null`
// `data` with a positive length, or a write error (then an unknown part of the bytes may be in the file). A `length` of `0` succeeds.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-write-bytes.bin", base);
// defer file_delete(path);
// file, ok := file_open(path, for_writing = true);
// assert(ok);
// bytes := u8.[1, 2, 3];
// assert(file_write(*file, bytes.data, bytes.count));
// file_close(*file);
// text, read_ok := read_entire_file(path);
// assert(read_ok && text.count == 3 && text[2] == 3);
// free(text);
// ```
// Sources: [@chowdhury-dsp/wdf_compiler, compiler/netlist_converter_standalone.jai:69], [@demonkingswarn/stream-timer, modules/Qrencode/module.jai:9], [@ivo-balbaert/the_way_to_jai, examples/27/27.1_working_with_files.jai:53]
file_write :: (file: *File, data: *void, length: s64) -> bool {
    if !is_valid(file.*) || length < 0 || (!data && length > 0) return false;

    total: s64;
    while total < length {
        chunk := cast(u32) min(length - total, 0x7fffffff);
        written: u32;
        ok := Windows_Api.WriteFile(file.handle, cast(*u8) data + total, chunk, *written, null);

        total += written;
        if ok == 0 || written == 0 return false;
    }

    return true;
}

// Asks the system to write the file's buffers to the device (`FlushFileBuffers`); returns `false` for a closed file or on an error.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-flush.bin", base);
// defer file_delete(path);
// file, ok := file_open(path, for_writing = true);
// assert(ok);
// defer file_close(*file);
// assert(file_write(*file, "data"));
// assert(file_flush(file));
// text, read_ok := read_entire_file(path); // another reader sees it already
// assert(read_ok && text == "data");
// free(text);
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:15], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:42:50], [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:18:54]
file_flush :: (file: File) -> bool {
    return is_valid(file) && Windows_Api.FlushFileBuffers(file.handle) != 0;
}

// The size of the file in bytes and whether it could be read. The position does not change.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-length.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
// length, length_ok := file_length(file);
// assert(length_ok && length == 6);
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:03:19], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:58:37], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:10]
file_length :: (file: File) -> s64, bool {
    if !is_valid(file) return 0, false;
    length: Windows_Api.LARGE_INTEGER;
    ok := Windows_Api.GetFileSizeEx(file.handle, *length) != 0;
    return length.QuadPart, ok;
}

// The position of the next read or write, in bytes from the start of the file, and whether it could be read.
// A closed file gives `(0, false)`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-position.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
// buffer: [2] u8;
// file_read(file, buffer.data, 2);
// position, position_ok := file_current_position(file);
// assert(position_ok && position == 2);
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:10], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:09], [@jblow-stream-2021-03-22-making-gains, 2:52:58]
file_current_position :: (f: File) -> s64, bool {
    if !is_valid(f) return 0, false;

    distance: Windows_Api.LARGE_INTEGER;
    position: Windows_Api.LARGE_INTEGER;
    ok := Windows_Api.SetFilePointerEx(f.handle, distance, *position, Windows_Api.FILE_CURRENT) != 0;

    return position.QuadPart, ok;
}

// Moves by `pos` bytes relative to `.START`, `.CURRENT` or `.END` of the file. A negative `pos` goes backwards. Returns
// `false` for a closed file or when the result would be before the start. Going past the end is allowed.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-file-seek.bin", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
//
// assert(file_seek(file, -2, .END));
// tail, tail_ok := read_entire_file(file);
// assert(tail_ok && tail == "ef");
// free(tail);
//
// assert(file_seek(file, 1, .START) && file_seek(file, 2, .CURRENT));
// position, position_ok := file_current_position(file);
// assert(position_ok && position == 3);
// assert(!file_seek(file, -1, .START));
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:00], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:05], [@jblow-stream-2022-03-13-ui-situation, 0:22:29]
file_seek :: (file: File, pos: s64, type: Seek_Type) -> (success: bool) {
    if !is_valid(file) return false;

    origin: u32;
    if type == .START origin = Windows_Api.FILE_BEGIN;
    else if type == .CURRENT origin = Windows_Api.FILE_CURRENT;
    else if type == .END origin = Windows_Api.FILE_END;
    else return false;

    distance: Windows_Api.LARGE_INTEGER;
    distance.QuadPart = pos;

    return Windows_Api.SetFilePointerEx(file.handle, distance, null, origin) != 0;
}

// Moves to byte `pos` counted from the start of the file. Returns `false` for a closed file or a negative `pos`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-set-position.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
// assert(file_set_position(file, 4));
// rest, rest_ok := read_entire_file(file);
// assert(rest_ok && rest == "ef");
// free(rest);
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:03:22], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:42:50], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:01:38]
file_set_position :: (f: File, pos: s64) -> bool {
    return pos >= 0 && file_seek(f, pos, .START);
}

// Deletes the file `filename`; `false` if it does not exist, is a directory (see `delete_directory`) or is read-only. Files this
// module opened can be deleted while open.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-delete.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "x"));
// assert(file_delete(path));
// assert(!file_delete(path)); // already gone
// ```
// Sources: [@jblow-stream-2019-10-01-csi-compiler-source-improvement, 2:55:20], [@jblow-stream-modern-c, 0:12:12], [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 3:08:22]
file_delete :: (filename: string) -> bool {
    path := Text.utf16_path(filename);
    defer free(path);
    return path != null && Windows_Api.DeleteFileW(path) != 0;
}

// Renames the file `name_old` to `name_new`, which may be on another volume. Returns `false` if that fails, including
// when `name_new` already exists: delete it first, or see
// `File_Utilities.atomic_file_replace_or_just_rename_if_destination_file_does_not_exist`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-move.bin", base);
// defer file_delete(path);
// to := tprint("%.moved", path);
// defer file_delete(to);
// assert(write_entire_file(path, "content"));
// assert(file_move(path, to));
// text, ok := read_entire_file(to);
// assert(ok && text == "content");
// free(text);
// _, still_there := file_open(path);
// assert(!still_there);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:55:23], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 0:49:32], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 1:47:34]
file_move :: (name_old: string, name_new: string) -> bool {
    old := Text.utf16_path(name_old);

    defer free(old);
    new := Text.utf16_path(name_new);

    defer free(new);

    return old != null && new != null && Windows_Api.MoveFileW(old, new) != 0;
}

// Creates the hard link `link` to the existing file `filepath`, so both names are one file. Note the order: the new name
// comes first. Fails if `link` exists, on a directory, or across volumes or on a file system without hard links.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-link.bin", base);
// defer file_delete(path);
// other := tprint("%.link", path);
// defer file_delete(other);
// assert(write_entire_file(path, "shared"));
// assert(file_link(other, path));
// text, ok := read_entire_file(other);
// assert(ok && text == "shared");
// free(text);
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:54:07], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:04], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 0:49:38]
file_link :: (link: string, filepath: string) -> bool {
    name := Text.utf16_path(link);

    defer free(name);
    target := Text.utf16_path(filepath);

    defer free(target);

    return name != null && target != null && Windows_Api.CreateHardLinkW(name, target, null) != 0;
}

// Removes the directory `dirname` if it is empty. Returns `false` if it is missing, not empty, or not a directory.
// To remove a folder with its content, see `File_Utilities.delete_directory_tree`.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// path := tprint("%/jai-doc-rmdir.bin", base);
// defer file_delete(path);
// directory := tprint("%.dir", path);
// assert(make_directory_if_it_does_not_exist(directory));
// assert(delete_directory(directory));
// assert(!delete_directory(directory)); // gone
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:12], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:17], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:29:16]
delete_directory :: (dirname: string) -> bool {
    path := Text.utf16_path(dirname);
    defer free(path);
    return path != null && Windows_Api.RemoveDirectoryW(path) != 0;
}

// Makes sure the directory `name` exists and returns whether it does afterwards: an existing directory is a success, a file
// of that name or (without `recursive`) a missing parent is a failure. With `recursive`, missing parents are created too.
// Both `/` and `\` work as separators.
//
// ```jai,only(windows)
// #import "Extensions/Environment";
// base := environment_variable("TMPDIR");
// if base == "" base = environment_variable("TEMP");
// if base == "" base = "/tmp";
// root := tprint("%/jai-doc-make-directory", base);
// leaf := tprint("%/a/b", root);
// defer {
//     delete_directory(leaf);
//     delete_directory(tprint("%/a", root));
//     delete_directory(root);
// }
//
// assert(!make_directory_if_it_does_not_exist(leaf)); // the parents are missing
// assert(make_directory_if_it_does_not_exist(leaf, recursive = true));
// assert(make_directory_if_it_does_not_exist(leaf)); // already there
// ```
// Sources: [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 1:03:35], [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:09:47], [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 1:13:56]
make_directory_if_it_does_not_exist :: (name: string, recursive := false) -> directory_now_exists: bool {
    path := Text.utf16_path(name);

    defer free(path);
    if !path return false;
    if Windows_Api.CreateDirectoryW(path, null) != 0 return true;

    attributes := Windows_Api.GetFileAttributesW(path);

    if attributes != 0xffffffff return (attributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0;
    if !recursive return false;

    // Existing native roots stop the walk before any attempt to create them.
    parent := Strings.trim_right(Strings.path_strip_filename(name), "/\\");
    if parent.count == 0 || parent == name return false;
    if !make_directory_if_it_does_not_exist(parent, true) return false;
    if Windows_Api.CreateDirectoryW(path, null) != 0 return true;

    attributes = Windows_Api.GetFileAttributesW(path);

    return attributes != 0xffffffff && (attributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0;
}

// The absolute form of `relative_path`, in a new string from `context.allocator` that the caller frees, and whether it worked.
//
// The path need not exist and links are not followed; `.` and `..` are resolved textually. The result uses `/` as separator,
// as on other targets, so it can go into a string literal or a `#load`.
//
// ```jai,only(windows)
// path, ok := get_absolute_path(".");
// assert(ok && path.count > 0);
// free(path);
// ```
// Sources: [@valigo-2026-06-16-power-simplicity-jai, 0:01:06], [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:31:30], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:01]
get_absolute_path :: inline (relative_path: string) -> string, success: bool {
    path := Text.utf16_path(relative_path);

    defer free(path);
    if !path return "", false;

    capacity := Windows_Api.GetFullPathNameW(path, 0, null, null);
    while capacity > 0 {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := Windows_Api.GetFullPathNameW(path, capacity, buffer, null);
        if count == 0 return "", false;

        if count < capacity {
            result, ok := Text.utf8_text(buffer, count);

            // `/` as on every other target, so a path can go into a string literal or a `#load`.
            if ok {
                for *result {
                    if it.* == #char "\\" it.* = #char "/";
                }
            }

            return result, ok;
        }

        capacity = count;
    }

    return "", false;
}

#scope_export

// A read-only view of a whole file, from `map_file`: `data` is its content, `mapping` the mapping object and `file` the open file.
// Give it back to `munmap_file`. Writing to `data` faults.
File_Map_Info :: struct {
    file: File = .{ Windows_Api.INVALID_HANDLE_VALUE };
    mapping: Windows_Api.HANDLE = null;
    data: string;
}

// The legacy folder id of the roaming application data folder, for Windows APIs that take one. Windows only.
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:00], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 1:49:10], [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 1:54:05]
CSIDL_APPDATA :: 0x001a;
// The known-folder flag that creates the folder when it is missing, as `get_path_os_program_data` and `get_path_os_saved_games` ask for. Windows only.
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:00], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 1:49:10]
KF_FLAG_CREATE :: 0x00008000;
// The text form of the known-folder id of the Saved Games folder. Windows only.
// Sources: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:00], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 1:49:10]
FOLDERID_SavedGames_uid_string :: "4C5C32FF-BB9D-43b0-B5B4-2D72E54EAAA4";

// The final path of an open file, with links followed, in a new string that the caller frees; `""` when `file` is closed or
// the system cannot say. Windows spells it with the `\\?\` prefix and `\` separators.
file_get_canonical_path :: (file: File) -> string {
    if !is_valid(file) return "";

    capacity := Windows_Api.GetFinalPathNameByHandleW(file.handle, null, 0, 0);
    while capacity > 0 {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := Windows_Api.GetFinalPathNameByHandleW(file.handle, buffer, capacity, 0);
        if count == 0 return "";

        if count < capacity {
            result, ok := Text.utf8_text(buffer, count);
            if !ok return "";
            return result;
        }

        capacity = count;
    }

    return "";
}

// The final path of the file or directory `filepath`, with links followed; `""` when it does not exist. See the overload for an open file.
file_get_canonical_path :: (filepath: string) -> string {
    path := Text.utf16_path(filepath);

    defer free(path);
    if !path return "";

    file := File.{ Windows_Api.CreateFileW(path, 0, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE,
                                null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null) };
    if !is_valid(file) return "";

    defer file_close(*file);

    return file_get_canonical_path(file);
}

// Maps the whole file `name` for reading and returns `ok`; an empty file succeeds with empty `data`. Give the result to
// `munmap_file`. A failure is logged through `context.logger` when `log_errors` is `true`, and nothing needs releasing then.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:47]
map_file :: (name: string, log_errors := false) -> File_Map_Info, bool {
    result: File_Map_Info;
    opened: bool;
    result.file, opened = file_open(name, log_errors = log_errors);
    if !opened return result, false;

    length, sized := file_length(result.file);
    if sized && length == 0 return result, true;

    if sized && length > 0 {
        result.mapping = Windows_Api.CreateFileMappingW(result.file.handle, null, Windows_Api.PAGE_READONLY, 0, 0, null);
        if result.mapping {
            data := Windows_Api.MapViewOfFile(result.mapping, Windows_Api.FILE_MAP_READ, 0, 0, 0);
            if data {
                result.data = .{ length, cast(*u8) data };
                return result, true;
            }
        }
    }

    if log_errors context.logger("map_file failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    cleaned := munmap_file(*result);
    if !cleaned context.logger("map_file cleanup failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return result, false;
}

// Releases a `File_Map_Info`: unmaps the view, closes the mapping and the file. Safe to call again on the same record;
// returns `false` if the system refuses.
munmap_file :: (file_map: *File_Map_Info) -> bool {
    if file_map.data.data {
        if Windows_Api.UnmapViewOfFile(file_map.data.data) == 0 return false;
        file_map.data = "";
    }

    if file_map.mapping {
        if Windows_Api.CloseHandle(file_map.mapping) == 0 return false;
        file_map.mapping = null;
    }

    if is_valid(file_map.file) {
        if Windows_Api.CloseHandle(file_map.file.handle) == 0 return false;
        file_map.file.handle = Windows_Api.INVALID_HANDLE_VALUE;
    }

    return true;
}

// The path of the machine-wide application data folder (`ProgramData`), created if missing, in a new UTF-8 string the caller frees; `""` on failure.
// Sources: [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 1:54:34], [@luisthiamnye/butterytaskbar2, config.jai:397], [@tracemyers/vai, src/project_config.jai:6]
get_path_os_program_data :: () -> string {
    id := Windows_Api.GUID.{ 0x3eb685db, 0x65f9, 0x4cf6, .[0xa0, 0x3a, 0xe3, 0xef, 0x65, 0x72, 0x9f, 0x3d] };
    return known_folder_path(*id);
}

// The path of the current user's Saved Games folder, created if missing, in a new UTF-8 string the caller frees; `""` on failure.
// Sources: [@daafu/sokoban, src/game.jai:158]
get_path_os_saved_games :: () -> string {
    id := Windows_Api.GUID.{ 0x4c5c32ff, 0xbb9d, 0x43b0, .[0xb5, 0xb4, 0x2d, 0x72, 0xe5, 0x4e, 0xaa, 0xa4] };
    return known_folder_path(*id);
}

#scope_file
Windows_Api :: #import "internal/bindings/windows-api";

ERROR_HANDLE_EOF :: 38;

Text :: #import "internal/files/windows-text";

shell32 :: #system_library "shell32";

@native(external)
ole32 :: #system_library "ole32";

@native(external)
SHGetKnownFolderPath :: (id: *Windows_Api.GUID, flags: u32, token: Windows_Api.HANDLE, path: **u16) -> s32 #foreign shell32;

CoTaskMemFree :: (memory: *void) #foreign ole32;

known_folder_path :: (id: *Windows_Api.GUID) -> string {
    path: *u16;
    status := SHGetKnownFolderPath(id, KF_FLAG_CREATE, null, *path);

    defer if path CoTaskMemFree(path);
    if status < 0 || !path return "";

    count: s64;
    while path[count] != 0 count += 1;

    result, ok := Text.utf8_text(path, count);
    if !ok return "";

    return result;
}
