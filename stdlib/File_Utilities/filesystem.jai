// Whether `path` is a directory, as `(is_directory, success)`. A link is followed. A path that cannot be examined (missing, no
// permission, or a NUL byte in it) gives `(false, false)`, so `success` tells a file from nothing at all.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// root := tprint("%/jai-doc-is-directory", base);
// file := tprint("%/file", root);
// defer {
//     file_delete(file);
//     delete_directory(root);
// }
//
// assert(make_directory_if_it_does_not_exist(root));
// assert(write_entire_file(file, "x"));
//
// directory, success := is_directory(root);
// assert(directory && success);
// directory, success = is_directory(file);
// assert(!directory && success);
// directory, success = is_directory(tprint("%/missing", root));
// assert(!directory && !success);
// assert(file_exists(file) && !file_exists(tprint("%/missing", root)));
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:12], [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 1:51:04], [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 1:05:55]
is_directory :: (path: string) -> bool, success: bool {
    if !Native_Path.is_valid(path) return false, false;

    name := to_c_string(path);

    defer free(name);
    stat: Posix_Api_Files.stat_t;
    if Posix_Api_Files.stat(name, *stat) != 0 return false, false;

    return Posix_Api_Files.S_ISDIR(stat.st_mode), true;
}

// Calls `proc` with `user_data` for each entry of the directory `dir_name`, and returns `true` if every entry could be examined.
// With `recursive` the walk goes into sub-directories too.
//
// - The order is the file system's and is not sorted. `.` and `..` are skipped.
// - `visit_files`, `visit_directories` and `visit_symlinks` pick what `proc` hears about. A link counts as a link whatever it
//   points at, so with `visit_symlinks` off it is never reported as a file or a directory.
// - A directory is entered whether or not it is reported. `proc` can stop that by setting `info.descend_into_directory` to
//   `false`, which needs `visit_directories` so that `proc` sees the directory.
// - `follow_directory_symlinks` decides whether links to directories are entered. A directory that is already being walked
//   further up is not entered again, so link cycles end. Two different paths to one directory are both walked.
// - `info` and its strings are valid only during the call. A link whose target is missing is reported as a link, with the details of the link itself.
//
// A missing or unreadable `dir_name` returns `false` without calling `proc`. An entry whose details cannot be read is reported
// with `had_error` set and makes the result `false`, but the walk goes on.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// root := tprint("%/jai-doc-visit-files", base);
// defer {
//     file_delete(tprint("%/top", root));
//     file_delete(tprint("%/sub/leaf", root));
//     delete_directory(tprint("%/sub", root));
//     delete_directory(root);
// }
//
// assert(make_directory_if_it_does_not_exist(tprint("%/sub", root), recursive = true));
// assert(write_entire_file(tprint("%/top", root), "top"));
// assert(write_entire_file(tprint("%/sub/leaf", root), "leaf"));
//
// Count :: struct {
//     files: int;
//     directories: int;
//     bytes: s64;
// }
// count: Count;
// tally :: (info: *File_Visit_Info, count: *Count) {
//     if info.is_directory count.directories += 1;
//     else {
//         count.files += 1;
//         count.bytes += info.size;
//     }
// }
//
// assert(visit_files(root, true, *count, tally, visit_directories = true));
// assert(count.files == 2 && count.directories == 1 && count.bytes == 7);
//
// count = .{};
// assert(visit_files(root, false, *count, tally)); // top level only
// assert(count.files == 1);
// assert(!visit_files(tprint("%/missing", root), false, *count, tally));
// ```
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:17:57], [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:12:34], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:59:46]
visit_files :: (dir_name: string, recursive: bool, user_data: $T, proc: (info: *File_Visit_Info, user_data: T), visit_files := true, visit_directories := false, visit_symlinks := true, follow_directory_symlinks := true) -> bool {
    ancestors: [..] Directory_Identity;
    defer array_free(ancestors);
    options := Visit_Options.{ visit_files, visit_directories, visit_symlinks, follow_directory_symlinks };
    return walk_directory(dir_name, recursive, user_data, proc, options, *ancestors);
}

// Whether something exists at `path`: a file, a directory or anything else the system can examine. A link is followed,
// so a link whose target is missing does not count. `false` also for an empty path or one with a NUL byte.
//
// ```jai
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
file_exists :: (path: string) -> bool {
    if !Native_Path.is_valid(path) return false;

    name := to_c_string(path);

    defer free(name);
    stat: Posix_Api_Files.stat_t;

    return Posix_Api_Files.stat(name, *stat) == 0;
}

// When the file was last written, how many bytes it holds, and whether it exists: `(modtime, size, file_exists)`.
//
// For a missing file or a path with a NUL byte it returns `APOLLO_TIME_INVALID`, `0` and `false`. A link is followed. The
// time keeps the file system's resolution (nanoseconds on most Unix targets); compare two with `compare_apollo_times`.
// A directory's size is whatever the system reports for it.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-modtime.txt", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "copper"));
// time, size, found := file_modtime_and_size(path);
// assert(found && size == 6);
// same, still_found := file_modtime(path);
// assert(still_found && compare_apollo_times(time, same) == 0);
//
// _, _, found = file_modtime_and_size(tprint("%-missing", path));
// assert(!found);
// ```
// Sources: [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:15:36], [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:00:11], [@jblow-stream-2022-03-18-undo-situation, 2:27:12]
file_modtime_and_size :: (file_path: string) -> (modtime: Apollo_Time, size: s64, file_exists: bool) {
    if !Native_Path.is_valid(file_path) return APOLLO_TIME_INVALID, 0, false;

    name := to_c_string(file_path);

    defer free(name);
    stat: Posix_Api_Files.stat_t;
    if Posix_Api_Files.stat(name, *stat) != 0 return APOLLO_TIME_INVALID, 0, false;

    return stat_timestamp(stat), stat.st_size, true;
}

// When the file was last written, and whether it exists; the same as `file_modtime_and_size` without the size.
//
// ```jai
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
file_modtime :: (file_path: string) -> (modtime: Apollo_Time, file_exists: bool) {
    time, _, ok := file_modtime_and_size(file_path);
    return time, ok;
}

// Copies the content of the file `source` to `dest`, which is created or, if it exists, replaced. Returns whether it all worked.
//
// The parent folder of `dest` must exist. Fails when `source` is missing or is a directory, when `dest` is the same file as
// `source` (it would be emptied first), or when either path has a NUL byte. If the copy fails half-way, `dest` keeps what was
// written. Permissions and times are not copied. `silent` has no effect here; on
// Windows a failure is logged only when it is `false`, and passing it keeps code the same on every target.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// source := tprint("%/jai-doc-copy-source.txt", base);
// dest := tprint("%/jai-doc-copy-dest.txt", base);
// defer {
//     file_delete(source);
//     file_delete(dest);
// }
//
// assert(write_entire_file(source, "copper"));
// assert(write_entire_file(dest, "a longer file that gets replaced"));
// assert(copy_file(source, dest));
// text, ok := read_entire_file(dest);
// assert(ok && text == "copper");
// free(text);
//
// assert(!copy_file(source, source, silent = true)); // onto itself
// assert(!copy_file(tprint("%-missing", source), dest, silent = true));
// ```
// Sources: [@jblow-stream-2025-04-24-late-night-codeimprovementing, 0:00:00], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:36:09], [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:52]
copy_file :: (source: string, dest: string, silent := true) -> bool {
    if !Native_Path.is_valid(source) || !Native_Path.is_valid(dest) return false;

    source_name := to_c_string(source);

    defer free(source_name);
    dest_name := to_c_string(dest);

    defer free(dest_name);
    source_stat: Posix_Api_Files.stat_t;
    dest_stat: Posix_Api_Files.stat_t;

    if Posix_Api_Files.stat(source_name, *source_stat) != 0 return false;
    if Posix_Api_Files.S_ISDIR(source_stat.st_mode) return false;
    if Posix_Api_Files.stat(dest_name, *dest_stat) == 0 && source_stat.st_dev == dest_stat.st_dev && source_stat.st_ino == dest_stat.st_ino return false;

    input, ok := F.file_open(source);
    if !ok return false;

    defer F.file_close(*input);
    output, valid := F.file_open(dest, true);
    if !valid return false;

    defer F.file_close(*output);
    buffer: [65536] u8;

    while true {
        read_ok, count := F.file_read(input, buffer.data, buffer.count);
        if !read_ok return false;
        if count == 0 break;
        if !F.file_write(*output, buffer.data, count) return false;
    }

    return F.file_flush(output);
}

// Moves `old_filename` to `new_filename`, replacing a file already there. Returns whether it worked.
//
// On Unix targets this is `rename`, which readers see as either the old file or the new one and never a mix; on Windows
// it is a replacing move. Both names must be on one file system. To change a file safely, write the new content to a
// second file in the same folder and move it over the old one.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// current := tprint("%/jai-doc-replace.txt", base);
// fresh := tprint("%/jai-doc-replace.new", base);
// defer {
//     file_delete(current);
//     file_delete(fresh);
// }
//
// assert(write_entire_file(current, "old"));
// assert(write_entire_file(fresh, "new"));
// assert(atomic_file_replace_or_just_rename_if_destination_file_does_not_exist(fresh, current));
// assert(!file_exists(fresh));
// text, ok := read_entire_file(current);
// assert(ok && text == "new");
// free(text);
// ```
// Sources: [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:00:11], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:21], [@creikey/fastcord, src/discord/cookies.jai:243]
atomic_file_replace_or_just_rename_if_destination_file_does_not_exist :: (old_filename: string, new_filename: string) -> bool {
    if !Native_Path.is_valid(old_filename) || !Native_Path.is_valid(new_filename) return false;
    return F.file_move(old_filename, new_filename);
}

// The files below the folder `path`, as full paths: `path` joined with each name with `/`. Directories are not listed;
// links to files and links with a missing target are. With `recursive` it also lists the files of every sub-folder.
// `follow_directory_symlinks` is as in `visit_files`.
//
// The order is the file system's. The array and every string in it are new allocations from `context.allocator`: free each
// string and then the array. A missing folder or a read error is logged, and the files found before it are still returned.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// root := tprint("%/jai-doc-file-list", base);
// defer {
//     file_delete(tprint("%/a.txt", root));
//     file_delete(tprint("%/sub/b.txt", root));
//     delete_directory(tprint("%/sub", root));
//     delete_directory(root);
// }
//
// assert(make_directory_if_it_does_not_exist(tprint("%/sub", root), recursive = true));
// assert(write_entire_file(tprint("%/a.txt", root), "a"));
// assert(write_entire_file(tprint("%/sub/b.txt", root), "b"));
//
// top := file_list(root);
// assert(top.count == 1);
// for name: top free(name);
// array_free(top);
//
// all := file_list(root, recursive = true);
// assert(all.count == 2);
// for name: all free(name);
// array_free(all);
// ```
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 2:36:16], [@jblow-stream-2021-03-22-making-gains, 2:53:46], [@jblow-stream-2021-03-21-programming-smaller-compiler-fixes-just-hanging, 1:06:01]
file_list :: (path: string, recursive := false, follow_directory_symlinks := true) -> [] string {
    result: [..] string;
    collector :: (info: *File_Visit_Info, result: *[..] string) {
        if !info.is_directory && !info.had_error array_add(result, copy_string(info.full_name));
    }

    ok := visit_files(path, recursive, *result, collector, follow_directory_symlinks = follow_directory_symlinks);

    if !ok context.logger("file_list encountered a filesystem error\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

    return result;
}

// Copies the folder `source` and everything in it to `dest`, including empty sub-folders. Returns whether it all worked.
//
// `dest` and any missing parents are created; an existing `dest` is merged into, and files with the same names are replaced.
// It refuses (`false`, nothing copied) when `dest` is `source` or inside it, since that would never end. Links are followed
// and copied as what they point to, with link cycles cut. As with `copy_file`, permissions and times are not copied. A failure
// part-way leaves what was copied so far.
//
// ```jai
// Files :: #import "Extensions/File";
// #import "File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// source := tprint("%/jai-doc-copy-tree", base);
// dest := tprint("%/jai-doc-copy-tree-copy", base);
// defer {
//     file_delete(tprint("%/sub/leaf", source));
//     delete_directory(tprint("%/sub", source));
//     delete_directory(source);
//     file_delete(tprint("%/sub/leaf", dest));
//     delete_directory(tprint("%/sub", dest));
//     delete_directory(dest);
// }
//
// assert(make_directory_if_it_does_not_exist(tprint("%/sub", source), recursive = true));
// assert(write_entire_file(tprint("%/sub/leaf", source), "copper"));
//
// assert(!copy_directory(source, tprint("%/inside", source))); // into itself
// assert(copy_directory(source, dest));
// text, ok := read_entire_file(tprint("%/sub/leaf", dest));
// assert(ok && text == "copper");
// free(text);
// ```
// Sources: [@jblow-stream-2022-07-31-value-go-brrrrrrr, 0:13:52], [@davidcolson/photon, build.jai:122], [@rubenbala/uppies, build.jai:415]
copy_directory :: (source: string, dest: string) -> bool {
    if !Native_Path.is_valid(source) || !Native_Path.is_valid(dest) return false;

    canonical, ok := F.get_absolute_path(source);
    if !ok return false;

    defer free(canonical);
    destination, valid := canonical_destination(dest);
    if !valid return false;

    defer free(destination);
    prefix := S.join(canonical, "/");

    defer free(prefix);
    if destination == canonical || canonical == "/" || S.begins_with(destination, prefix) return false;

    ancestors: [..] Directory_Identity;

    defer array_free(ancestors);

    if !F.make_directory_if_it_does_not_exist(dest, true) return false;

    // A link in `source` can lead to a folder that holds `dest`, and the copy must not copy itself.
    if push_directory(dest, *ancestors) != .ADDED return false;

    // Walk directories directly, preserving empty directories too.
    return copy_tree(source, dest, *ancestors);
}

// How many leading words of `path` exist: `(fully_exists, how_much_exists)`. It checks `a`, then `a/b`, then `a/b/c` and so on, and
// stops at the first that is missing. The count is `0` when even the first is missing and the number of words when all of them exist.
// An empty path is `(true, 0)`.
//
// ```jai
// path := parse_path("jai-doc-no-such-folder/inner/file");
// defer array_free(path.words);
// exists, count := how_much_of_path_exists_on_the_local_filesystem(path);
// assert(!exists && count == 0);
// ```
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

#if OS == .WASM {
    Posix_Api_Errno :: #import "internal/files/wasi-libc";
    Posix_Api_Set_Errno :: #import "internal/files/wasi-libc";
    Posix_Api_Files :: #import "internal/files/wasi-libc";
} else {
    Posix_Api_Errno :: #import "internal/bindings/posix/errno";
    Posix_Api_Set_Errno :: #import "internal/errno-write";
    Posix_Api_Files :: #import "internal/bindings/posix/files";
}

F :: #import "File";
S :: #import "String";
Native_Path :: #import "internal/native-path";

Directory_Identity :: struct {
    device: u64;
    inode: u64;
}

Visit_Options :: struct {
    files: bool;
    directories: bool;
    symlinks: bool;
    follow: bool;
}

#scope_module

// Whether `path` is itself a link. It asks the path, so it holds however the name is spelled.
path_is_link :: (path: string) -> bool {
    if !Native_Path.is_valid(path) return false;

    name := to_c_string(path);

    defer free(name);

    stat: Posix_Api_Files.stat_t;

    return Posix_Api_Files.lstat(name, *stat) == 0 && Posix_Api_Files.S_ISLNK(stat.st_mode);
}

#scope_file

walk_directory :: (path: string, recursive: bool, user_data: $T, proc: (info: *File_Visit_Info, user_data: T), options: Visit_Options, ancestors: *[..] Directory_Identity) -> bool {
    if !Native_Path.is_valid(path) return false;

    name := to_c_string(path);

    defer free(name);
    parent_stat: Posix_Api_Files.stat_t;
    if Posix_Api_Files.stat(name, *parent_stat) != 0 || !Posix_Api_Files.S_ISDIR(parent_stat.st_mode) return false;

    identity := Directory_Identity.{ cast(u64) parent_stat.st_dev, cast(u64) parent_stat.st_ino };
    // Only ancestor identities suppress descent; distinct paths to a directory remain visitable.
    for ancestor: ancestors.* if ancestor.device == identity.device && ancestor.inode == identity.inode return true;

    array_add(ancestors, identity);
    defer ancestors.count -= 1;
    directory := Posix_Api_Files.opendir(name);
    if !directory return false;

    success := true;

    while true {
        Posix_Api_Set_Errno.set_errno(cast(Posix_Api_Errno.OS_Error_Code) 0);
        entry := Posix_Api_Files.readdir(directory);
        if !entry {
            if Posix_Api_Errno.errno() != 0 success = false;
            break;
        }

        short := to_string(entry.d_name.data);
        if short == "." || short == ".." continue;

        full := S.path_join(path, short);

        defer free(full);
        cname := to_c_string(full);

        defer free(cname);
        stat: Posix_Api_Files.stat_t;
        info: File_Visit_Info;
        info.short_name = short;
        info.full_name = full;
        info.modification_time = APOLLO_TIME_INVALID;

        if Posix_Api_Files.lstat(cname, *stat) != 0 {
            info.had_error = true;
            success = false;
        } else {
            info.is_symlink = Posix_Api_Files.S_ISLNK(stat.st_mode);
            if info.is_symlink {
                target: Posix_Api_Files.stat_t;
                if Posix_Api_Files.stat(cname, *target) == 0 stat = target;
                else if Posix_Api_Errno.errno() != cast(Posix_Api_Errno.OS_Error_Code) Posix_Api_Errno.ENOENT {
                    info.had_error = true;
                    success = false;
                }
            }

            info.is_directory = Posix_Api_Files.S_ISDIR(stat.st_mode);
            info.size = stat.st_size;
            info.modification_time = stat_timestamp(stat);
        }

        can_descend := recursive && info.is_directory && (!info.is_symlink || options.follow);

        info.descend_into_directory = can_descend;
        selected := ifx info.is_symlink then options.symlinks else ifx info.is_directory then options.directories else options.files;
        if selected proc(*info, user_data);

        if can_descend && info.descend_into_directory && !info.had_error {
            if !walk_directory(full, true, user_data, proc, options, ancestors) success = false;
        }
    }

    if Posix_Api_Files.closedir(directory) != 0 success = false;

    return success;
}

canonical_destination :: (path: string) -> string, bool {
    if path.count == 0 return "", false;

    // The part that exists, with its links followed, then the names that are still missing. Only `/` separates here: a `\` belongs to a name.
    existing := path;

    while true {
        while existing.count > 1 && existing[existing.count - 1] == 47 existing.count -= 1;

        looked_at := ifx existing.count == 0 then "." else existing;

        if file_exists(looked_at) {
            resolved, ok := F.get_absolute_path(looked_at);
            if !ok return "", false;

            defer free(resolved);

            return add_missing_names(resolved, S.slice(path, existing.count, path.count - existing.count)), true;
        }

        if existing.count == 0 || existing == "/" return "", false;

        while existing.count > 0 && existing[existing.count - 1] != 47 existing.count -= 1;
    }

    return "", false;
}

// `folder` with the names in `missing` put after it, where `..` takes one away.
add_missing_names :: (folder: string, missing: string) -> string {
    result: [..] u8;

    if folder != "/" array_add(*result, ..cast([] u8) folder);

    names := S.split(missing, cast(u8) 47);

    defer array_free(names);

    for names {
        if it == "" || it == "." continue;

        if it == ".." {
            while result.count > 0 && result[result.count - 1] != 47 result.count -= 1;
            if result.count > 0 result.count -= 1;
            continue;
        }

        array_add(*result, 47);
        array_add(*result, ..cast([] u8) it);
    }

    if result.count == 0 array_add(*result, 47);

    return string.{ result.count, result.data };
}

stat_timestamp :: (stat: Posix_Api_Files.stat_t) -> Apollo_Time #no_aoc {
    #if OS == .MACOS || OS == .IOS {
        modified := stat.st_mtimespec;
    } else #if OS == .LINUX || OS == .ANDROID {
        modified := stat.st_mtim;
    } else {
        modified := stat.st_mtime;
    }

    seconds := seconds_to_apollo(modified.tv_sec);
    nanos := nanoseconds_to_apollo(modified.tv_nsec);
    low := seconds.low + nanos.low;
    high := seconds.high + nanos.high;

    if low < seconds.low high += 1;

    next := low + APOLLO_TIME_FOR_JAN_1_1970.low;

    high += APOLLO_TIME_FOR_JAN_1_1970.high;
    if next < low high += 1;

    return Apollo_Time.{ next, high };
}

Pushed :: enum {
    FAILED;
    ADDED;
    ALREADY_THERE;
}

push_directory :: (path: string, ancestors: *[..] Directory_Identity) -> Pushed {
    name := to_c_string(path);

    defer free(name);
    stat: Posix_Api_Files.stat_t;
    if Posix_Api_Files.stat(name, *stat) != 0 || !Posix_Api_Files.S_ISDIR(stat.st_mode) return .FAILED;

    device := cast(u64) stat.st_dev;
    inode := cast(u64) stat.st_ino;

    for identity: ancestors.* if identity.device == device && identity.inode == inode return .ALREADY_THERE;

    array_add(ancestors, Directory_Identity.{ device, inode });

    return .ADDED;
}

copy_tree :: (source: string, dest: string, ancestors: *[..] Directory_Identity) -> bool {
    pushed := push_directory(source, ancestors);

    // A link back up is left out, as `visit_files` leaves it out.
    if pushed != .ADDED return pushed == .ALREADY_THERE;

    defer ancestors.count -= 1;
    if !F.make_directory_if_it_does_not_exist(dest, true) return false;

    name := to_c_string(source);

    defer free(name);
    directory := Posix_Api_Files.opendir(name);
    if !directory return false;

    copied := copy_directory_entries(directory, source, dest, ancestors);
    closed := Posix_Api_Files.closedir(directory) == 0;

    return copied && closed;
}

copy_directory_entries :: (directory: *Posix_Api_Files.DIR, source: string, dest: string, ancestors: *[..] Directory_Identity) -> bool {
    while true {
        Posix_Api_Set_Errno.set_errno(cast(Posix_Api_Errno.OS_Error_Code) 0);
        entry := Posix_Api_Files.readdir(directory);
        if !entry return Posix_Api_Errno.errno() == 0;

        short := to_string(entry.d_name.data);
        if short == "." || short == ".." continue;

        from := S.path_join(source, short);

        defer free(from);
        to := S.path_join(dest, short);

        defer free(to);
        cname := to_c_string(from);

        defer free(cname);
        stat: Posix_Api_Files.stat_t;
        if Posix_Api_Files.stat(cname, *stat) != 0 return false;

        if Posix_Api_Files.S_ISDIR(stat.st_mode) {
            if !copy_tree(from, to, ancestors) return false;
        } else if !copy_file(from, to) return false;
    }

    return false;
}
