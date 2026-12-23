#import "internal/libc";

// An open file. It holds the operating system's handle (a C `FILE *` here, a `HANDLE` on Windows) and nothing else, so a
// copy of a `File` is the same open file, not a second one. Get one from `file_open`, and give it back with `file_close`
// exactly once; closing through a copy leaves the other copy dangling.
//
// A zero `File` is not open: `is_valid` is `false` for it and every procedure fails on it. Reads and writes go through the
// C library's buffer, so written bytes can still be in memory until `file_flush` or `file_close`.
//
// ```jai
// file: File;
// assert(!is_valid(file)); // a zero File is closed
// ```
// Sources: [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 5:00:22], [@jblow-stream-2020-06-22-programming-compiler-stuff, 1:41:49], [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:12:00]
File :: struct {
    handle: *Posix_Api_Files.FILE;
}

// Opens the file `name` and returns it with `true`, or a closed file and `false` when that fails.
//
// - By default it opens an existing file for reading; a missing file is a failure.
// - `for_writing` opens for writing and creates the file when missing; an existing one is cut to nothing, unless
//   `keep_existing_content` is set, which keeps its bytes and starts at the first one (it does not append: use
//   `file_seek(file, 0, .END)` first). Without `for_writing` that flag does nothing.
// - A truncating open (`for_writing` alone) cannot be read back; a `keep_existing_content` open can. Seek when switching
//   between reading and writing on one file.
//
// `name` is a path in bytes: the C library takes them as they are. A name with a NUL byte in it is refused. A failure
// (a missing directory, no permission, a folder where a file is wanted) is returned and, when `log_errors`
// is `true`, also logged as an error through `context.logger`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !Native_Path.is_valid(name) {
        if log_errors context.logger("file_open failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return File.{}, false;
    }

    cname := to_c_string(name);

    defer free(cname);
    mode := "rb";

    if for_writing {
        if keep_existing_content mode = "r+b";
        else mode = "wb";
    }

    handle := Streams.open_stream(cname, mode.data);
    if !handle && for_writing && keep_existing_content {
        // The file does not exist yet: update mode cannot create it, so create it empty.
        handle = Streams.open_stream(cname, "w+b".data);
    }

    // Some C libraries open a folder for reading, and report its length as the largest integer.
    if handle && !for_writing && is_folder(cname) {
        Posix_Api_Files.fclose(handle);
        handle = null;
    }

    if !handle && log_errors context.logger("file_open failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return File.{ handle }, handle != null;
} @Opens

// Closes `file` and sets it to the closed state. A file that is already closed, or was never opened, is left alone, so closing
// twice is safe. Buffered output is written first; a failure to do so is logged, and the file is closed all the same.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if file.handle {
        result := Posix_Api_Files.fclose(file.handle);
        if result != 0 context.logger("file_close failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
    }

    file.handle = null;
}

// Whether `file` is open: `false` for a zero `File`, for one `file_open` failed to open, and for one `file_close` closed.
//
// ```jai
// file, ok := file_open("jai-doc-no-such-file.txt");
// assert(!ok && !is_valid(file));
// ```
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 0:54:07], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:04], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 0:51:48]
is_valid :: (file: File) -> bool {
    return file.handle != null;
}

// Reads up to `bytes_to_read` bytes from the current position into `vdata`, and returns `(success, total_read)`.
//
// `success` is `true` and `total_read` smaller than asked at the end of the file, and `0` right at the end: that is how a loop
// knows to stop. A closed file, a `null` buffer or a count of `0` or less fails with `0` bytes. A read error gives `false`
// with the bytes that did arrive. The position moves by `total_read`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if bytes_to_read <= 0 || !vdata || !f.handle return false, 0;

    count := Posix_Api_Files.fread(vdata, 1, cast(Posix_Api_Types.size_t) bytes_to_read, f.handle);
    success := Posix_Api_Files.ferror(f.handle) == 0;

    // The C library remembers the end it met and reads no further. A file can grow after that: moving to
    // where it stands makes it look again. This fails on a pipe or a terminal, whose end stays one.
    if success && cast(s64) count < bytes_to_read Posix_Api_Files.fseeko(f.handle, 0, Posix_Api_Files.SEEK_CUR);

    return success, cast(s64) count;
}

// The position of the next read or write, in bytes from the start of the file, and whether it could be read.
// A closed file gives `(0, false)`. See `file_tell` for the same answer with the results swapped.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !f.handle return 0, false;
    position := Posix_Api_Files.ftello(f.handle);
    return position, position >= 0;
}

// Moves to byte `pos` counted from the start of the file. Returns `false` for a closed file or a negative `pos`.
// A position past the end is allowed; a write there fills the gap with zero bytes on most file systems.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    return f.handle != null && pos >= 0 && Posix_Api_Files.fseeko(f.handle, pos, Posix_Api_Files.SEEK_SET) == 0;
}

// Moves by `pos` bytes relative to `.START`, `.CURRENT` or `.END` of the file. A negative `pos` goes backwards. Returns
// `false` for a closed file or when the result would be before the start. Going past the end is allowed, as in `file_set_position`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !file.handle return false;

    origin: s32;
    if type == .START origin = Posix_Api_Files.SEEK_SET;
    else if type == .CURRENT origin = Posix_Api_Files.SEEK_CUR;
    else if type == .END origin = Posix_Api_Files.SEEK_END;
    else return false;

    return Posix_Api_Files.fseeko(file.handle, pos, origin) == 0;
}

// The size of the file in bytes and whether it could be read. The position is put back where it was.
// It reports the size of a regular file; a pipe or terminal has none and fails.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
file_length :: (file: File) -> (length: s64, success: bool) {
    current, ok := file_current_position(file);
    if !ok return 0, false;
    if Posix_Api_Files.fseeko(file.handle, 0, Posix_Api_Files.SEEK_END) != 0 return 0, false;

    length, end_ok := file_current_position(file);
    restored := file_set_position(file, current);

    return length, end_ok && restored;
}

// Hands buffered output to the operating system; returns `false` for a closed file or on an error. This makes the bytes visible
// to other readers of the file but does not force them to disk. `file_close` flushes too.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    return file.handle != null && Posix_Api_Files.fflush(file.handle) == 0;
}

// Writes `length` bytes at `data` at the current position. Returns `false` for a closed file, a negative `length`, `null`
// `data` with a positive length, or a write error or short write (then an unknown part of the bytes may be in the file).
// A `length` of `0` succeeds. The bytes are buffered; see `file_flush`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !file.handle || length < 0 || (!data && length > 0) return false;
    if length == 0 return true;
    count := Posix_Api_Files.fwrite(data, 1, cast(Posix_Api_Types.size_t) length, file.handle);
    return count == cast(Posix_Api_Types.size_t) length && Posix_Api_Files.ferror(file.handle) == 0;
}

// Renames the file or directory `name_old` to `name_new`. Returns `false` if that fails.
//
// The rename replaces an existing file at `name_new` in one step, and fails across file systems or when `name_new`
// is a non-empty directory. On Windows it fails when `name_new` exists. For a replacement that works the same
// everywhere, see `File_Utilities.atomic_file_replace_or_just_rename_if_destination_file_does_not_exist`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !Native_Path.is_valid(name_old) || !Native_Path.is_valid(name_new) return false;

    old := to_c_string(name_old);

    defer free(old);
    new := to_c_string(name_new);

    defer free(new);

    return Posix_Api_Files.rename(old, new) == 0;
}

// Deletes the file `filename`; `false` if it does not exist or is a directory (see `delete_directory`).
// Other open handles on the file keep working until closed on Unix targets.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-delete.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "x"));
// assert(file_delete(path));
// assert(!file_delete(path)); // already gone
// ```
// Sources: [@jblow-stream-2019-10-01-csi-compiler-source-improvement, 2:55:20], [@jblow-stream-modern-c, 0:12:12], [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 3:08:22]
file_delete :: (filename: string) -> bool {
    if !Native_Path.is_valid(filename) return false;

    name := to_c_string(filename);
    defer free(name);
    return Posix_Api_Files.unlink(name) == 0;
}

// Creates the hard link `linkpath` to the existing file `filepath`, so both names are one file. Note the order: the new
// name comes first. Fails if `linkpath` exists, if `filepath` is a directory, or across file systems.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
file_link :: (linkpath: string, filepath: string) -> bool {
    if !Native_Path.is_valid(linkpath) || !Native_Path.is_valid(filepath) return false;

    link := to_c_string(linkpath);

    defer free(link);
    target := to_c_string(filepath);

    defer free(target);

    return Posix_Api_Files.link(target, link) == 0;
}

// Removes the directory `dirname` if it is empty. Returns `false` if it is missing, not empty, or not a directory.
// To remove a folder with its content, see `File_Utilities.delete_directory_tree`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-rmdir.bin", base);
// defer file_delete(path);
// directory := tprint("%.dir", path);
// assert(make_directory_if_it_does_not_exist(directory));
// assert(delete_directory(directory));
// assert(!delete_directory(directory)); // gone
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:12], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:17], [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:29:16]
delete_directory :: (dirname: string) -> bool {
    if !Native_Path.is_valid(dirname) return false;

    name := to_c_string(dirname);
    defer free(name);
    return Posix_Api_Files.rmdir(name) == 0;
}

// Makes sure the directory `name` exists and returns whether it does afterwards: an existing directory is a success, a file
// of that name or a missing parent is a failure. With `recursive`, missing parents are created too, so the whole path
// exists on success.
//
// New directories get the permissions `0777` less the process mask on Unix targets. Both `/` and, on Windows, `\` work as
// separators. A failure part-way through a recursive call leaves the parents it made.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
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
    if !Native_Path.is_valid(name) return false;

    if recursive {
        // `a/b/` names the same folder as `a/b`, and its parent is `a`.
        folder := Strings.trim_right(name, "/");
        if folder.count == 0 folder = name;

        parent := folder;
        while parent.count > 0 && parent[parent.count - 1] != 47 parent.count -= 1;

        if parent.count > 1 && parent != folder {
            parent = Strings.trim_right(parent, "/");
            if parent.count > 0 && !make_directory_if_it_does_not_exist(parent, true) return false;
        }
    }

    cname := to_c_string(name);

    defer free(cname);
    if Posix_Api_Files.mkdir(cname, cast(Posix_Api_Types.mode_t) 511) == 0 return true;

    return is_folder(cname);
}

#scope_file

// Whether `cname` names a folder, or a link to one.
is_folder :: (cname: *u8) -> bool {
    #if OS == .WASM {
        directory := Posix_Api_Files.opendir(cname);
        if !directory return false;
        return Posix_Api_Files.closedir(directory) == 0;
    } else {
        stat: Posix_Api_Files.stat_t;
        return Posix_Api_Files.stat(cname, *stat) == 0 && Posix_Api_Files.S_ISDIR(stat.st_mode);
    }
}

#scope_export

// The absolute form of `relative_path`, in a new string from `context.allocator` that the caller frees, and whether it worked.
//
// A path that exists is resolved through the file system: symbolic links in it are followed and `.` and `..` are removed.
// A path that does not exist gets its lexical absolute form instead: the working directory is put in front of a relative
// path, `.`, `..` and repeated `/` are removed textually, and links are not followed. The empty path, a path with a NUL
// byte and a path the file system refuses to look at (no permission, a link loop) fail with `("", false)`. On Windows the
// path need not exist and links are not followed; the result uses `/` there too.
//
// ```jai,skip_on(windows)
// path, ok := get_absolute_path(".");
// assert(ok && path.count > 0);
// free(path);
//
// missing, found := get_absolute_path("/no-such-dir/./sub/../leaf");
// assert(found && missing == "/no-such-dir/leaf");
// free(missing);
// ```
// Sources: [@valigo-2026-06-16-power-simplicity-jai, 0:01:06], [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:31:30], [@jblow-stream-2025-07-14-compiler-game-programming, 1:02:01]
get_absolute_path :: inline (relative_path: string) -> string, success: bool {
    if !Native_Path.is_valid(relative_path) return "", false;

    name := to_c_string(relative_path);

    defer free(name);
    resolved := Posix_Api_Stdlib.realpath(name, null);
    if !resolved {
        if Posix_Api_Errno.errno() != cast(Posix_Api_Errno.OS_Error_Code) Posix_Api_Errno.ENOENT return "", false;

        return lexical_absolute_path(relative_path);
    }

    result := copy_string(to_string(resolved));

    c_free(resolved);

    return result, true;
}

#scope_file

// `path` made absolute and normalised without asking the file system about it: a relative path starts at the working
// directory, `.` and empty parts are dropped, and `..` removes the part before it (at the root it does nothing).
lexical_absolute_path :: (path: string) -> string, bool {
    if path.count == 0 return "", false;

    parts: [..] string;

    defer array_free(parts);
    cwd: string;

    defer free(cwd);

    if path[0] != #char "/" {
        cwd = get_working_directory();
        if cwd.count == 0 || cwd[0] != #char "/" return "", false;

        add_path_parts(*parts, cwd);
    }

    add_path_parts(*parts, path);

    builder: String_Builder;

    defer free_buffers(*builder);

    for parts {
        append(*builder, "/");
        append(*builder, it);
    }

    if parts.count == 0 append(*builder, "/");

    assert(!builder.failed, "get_absolute_path: out of memory");

    return builder_to_string(*builder), true;
}

// Applies the `/`-separated parts of `path` to `parts`. The strings in `parts` are views into the arguments, which the
// caller keeps until it has built the result.
add_path_parts :: (parts: *[..] string, path: string) {
    start := 0;

    for 0..path.count {
        if it != path.count && path[it] != #char "/" continue;

        part := string.{ it - start, path.data + start };

        start = it + 1;
        if part.count == 0 || part == "." continue;

        if part == ".." {
            if parts.count > 0 parts.count -= 1;
            continue;
        }

        array_add(parts, part);
    }
}

#if OS == .WASM {
    Posix_Api_Errno :: #import "internal/files/wasi-libc";
    Posix_Api_Files :: #import "internal/files/wasi-libc";
    Posix_Api_Stdlib :: #import "internal/files/wasi-libc";
    Posix_Api_Types :: #import "internal/files/wasi-libc";
} else {
    Posix_Api_Errno :: #import "internal/bindings/posix/errno";
    Posix_Api_Files :: #import "internal/bindings/posix/files";
    Posix_Api_Stdlib :: #import "internal/bindings/posix/stdlib";
    Posix_Api_Types :: #import "internal/bindings/posix/types";
}

Streams :: #import "internal/files/open-stream";
