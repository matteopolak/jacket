// What a path is, and changing it: stat, make, copy, move, remove.

// What the system knows about `path`. With `follow_links` false a link is described itself (`Kind.LINK`) instead of what
// it points at.
//
// ```jai
// folder := make_temp_dir("jai-doc-stat-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "s.txt");
//
// assert(!failed(write_text(path, "12345")));
// info, failure := stat(path);
// assert(!failed(failure) && info.kind == .FILE && info.size == 5 && info.modified_ns > 0);
// _, missing := stat(join(folder.path, "nope"));
// assert(missing.error == .NOT_FOUND);
// ```
stat :: (path: string, follow_links := true) -> Info, Fs_Failure {
    if path.count == 0 return .{}, .{ .INVALID, 0, path };

    return sys_stat(path, follow_links);
}

// Whether something is at `path` (a link to nothing counts as nothing).
exists :: (path: string) -> bool {
    _, failure := stat(path);

    return !failed(failure);
}

// Whether `path` is a file, after following links.
is_file :: (path: string) -> bool {
    info, failure := stat(path);

    return !failed(failure) && info.kind == .FILE;
}

// Whether `path` is a folder, after following links.
is_directory :: (path: string) -> bool {
    info, failure := stat(path);

    return !failed(failure) && info.kind == .DIRECTORY;
}

// The folder the program runs in, as a string from `context.allocator`.
working_directory :: () -> string, Fs_Failure {
    return sys_working_directory();
}

// Creates the folder `path`. Fails with `EXISTS` when something is there, unless `parents` is true: then missing folders
// on the way are created too and an existing folder is not an error (a file in the way still is).
//
// ```jai
// folder := make_temp_dir("jai-doc-make-dir-");
// defer remove_temp_dir(*folder);
// deep := join(folder.path, "a/b/c");
//
// assert(make_dir(deep).error == .NOT_FOUND);
// assert(!failed(make_dir(deep, parents = true)));
// assert(!failed(make_dir(deep, parents = true)));
// assert(make_dir(deep).error == .EXISTS);
// assert(is_directory(deep));
// ```
make_dir :: (path: string, parents := false) -> Fs_Failure {
    if path.count == 0 return .{ .INVALID, 0, path };

    if !parents return sys_make_dir(path);

    failure := sys_make_dir(path);

    if !failed(failure) return .{};

    if failure.error == .EXISTS {
        if is_directory(path) return .{};

        return failure;
    }

    if failure.error != .NOT_FOUND return failure;

    above := parent(path);

    if above.count == 0 || above == path return failure;

    up := make_dir(above, true);

    if failed(up) return up;

    failure = sys_make_dir(path);

    if failure.error == .EXISTS && is_directory(path) return .{};

    return failure;
}

// Erases the file or link `path`, or the empty folder `path`. A link is removed, not what it points at.
erase :: (path: string) -> Fs_Failure {
    info, failure := stat(path, follow_links = false);

    if failed(failure) return failure;

    if info.kind == .DIRECTORY return sys_remove_dir(path);

    return sys_remove_file(path);
}

// Removes `path` and everything below it. Links are removed, never followed, so nothing outside the tree is touched. It
// goes on after a failure and returns the first one.
//
// ```jai
// folder := make_temp_dir("jai-doc-remove-tree-");
// defer remove_temp_dir(*folder);
// deep := join(folder.path, "a/b");
//
// assert(!failed(make_dir(deep, parents = true)));
// assert(!failed(write_text(join(deep, "f.txt"), "x")));
// assert(erase(join(folder.path, "a")).error == .NOT_EMPTY);
// assert(!failed(remove_tree(join(folder.path, "a"))));
// assert(!exists(join(folder.path, "a")));
// ```
remove_tree :: (path: string) -> Fs_Failure {
    info, failure := stat(path, follow_links = false);

    if failed(failure) return failure;
    if info.kind != .DIRECTORY return sys_remove_file(path);

    names: [..] string;

    defer {
        for names free(it);
        array_free(names);
    }

    first := sys_list_names(path, *names);

    for names {
        problem := remove_tree(join(path, it));

        if failed(problem) && !failed(first) first = problem;
    }

    problem := sys_remove_dir(path);

    if failed(problem) && !failed(first) first = problem;

    return first;
}

// Copies the content of the file `from` to `to`. With `overwrite` false it fails with `EXISTS` when `to` is there; with
// it true a symbolic link at `to` stays and the file it leads to is replaced.
// The new file has the bytes and the permissions of the original (not on wasm) and a new modification time. A failure
// leaves no half-written `to` that did not exist before, and an existing one as it was.
//
// ```jai
// folder := make_temp_dir("jai-doc-copy-");
// defer remove_temp_dir(*folder);
// a := join(folder.path, "a.txt");
// b := join(folder.path, "b.txt");
//
// assert(!failed(write_text(a, "data")));
// assert(!failed(copy(a, b)));
// assert(copy(a, b).error == .EXISTS);
// assert(!failed(copy(a, b, overwrite = true)));
// text, _ := read_text(b);
// defer free(text);
// assert(text == "data");
// ```
copy :: (from: string, to: string, overwrite := false) -> Fs_Failure {
    return copy_file(from, to, overwrite, through_link = true);
}

#scope_file

#if OS != .WASM {
    // Whether `path`, which may not exist yet, is the folder `folder` or below it, by the folders the system finds.
    leads_into :: (path: string, folder: string) -> bool, Fs_Failure {
        device, number, failure := sys_identity(folder);

        if failed(failure) return false, failure;

        at := path;

        while !is_directory(at) {
            above := parent(at);

            if above == at || !above.count return false, .{};

            at = above;
        }

        // Windows takes `..` out of a path before it follows the links in it, so the climb starts from the real folder.
        #if OS == .WINDOWS {
            real, found := final_path(at);

            if found at = real;
        }

        last_device: u64;
        last_number: u64;
        first := true;

        // `..` of the topmost folder is that folder again.
        while true {
            at_device, at_number, at_failure := sys_identity(at);

            if failed(at_failure) return false, at_failure;
            if at_device == device && at_number == number return true, .{};
            if !first && at_device == last_device && at_number == last_number return false, .{};

            first = false;
            last_device = at_device;
            last_number = at_number;
            at = tprint("%/..", at);
        }

        return false, .{};
    }
}

// `copy`. With `through_link` false a link at `to` is itself replaced: what `move` and `copy_tree` need.
copy_file :: (from: string, to: string, overwrite: bool, through_link: bool) -> Fs_Failure {
    // Asked before opening: Windows refuses to open a folder as a file, with a failure that says nothing of folders.
    info, stat_failure := sys_stat(from, true);

    if !failed(stat_failure) && info.kind == .DIRECTORY return .{ .IS_A_DIRECTORY, 0, from };

    source, failure := open(from, .READ);

    if failed(failure) return failure;

    defer close(*source);

    final := to;

    if overwrite && through_link {
        resolved, link_failure := resolve_links(to);

        if failed(link_failure) {
            link_failure.path = to;
            return link_failure;
        }

        final = resolved;
    }

    // With `overwrite` the copy goes beside `to` first, so a failure leaves an old file alone.
    target := final;

    if overwrite target = tprint("%.part%", final, temp_suffix());

    // Always a new file, so the one a failure removes is the one made here.
    destination, open_failure := open(target, .CREATE_NEW);

    if failed(open_failure) {
        open_failure.path = to;
        return open_failure;
    }

    block := cast(*u8) alloc(65536);

    defer free(block);

    problem: Fs_Failure;

    while true {
        got, read_failure := sys_read(source.handle, block, 65536);

        if failed(read_failure) {
            problem = read_failure;
            problem.path = from;
            break;
        }

        if got == 0 break;

        write_failure := sys_write(destination.handle, block, got);

        if failed(write_failure) {
            problem = write_failure;
            problem.path = to;
            break;
        }
    }

    close_failure := close(*destination);

    if !failed(problem) problem = close_failure;

    // The copy has the permissions of the original (a new file would get the process's default).
    #if OS != .WASM {
        if !failed(problem) && !failed(stat_failure) problem = sys_set_permissions(target, info.permissions);
    }

    if !failed(problem) && target != final problem = sys_rename(target, final);

    if failed(problem) {
        sys_remove_file(target);

        return problem;
    }

    return .{};
}

#scope_export

// Copies the folder `from` and everything in it to `to`, which is created (with its parents) and may already exist. Files
// that are already in `to` fail with `EXISTS` unless `overwrite` is true. Links and special files are skipped. Copying a
// folder into itself fails with `INVALID`.
//
// ```jai
// folder := make_temp_dir("jai-doc-copy-tree-");
// defer remove_temp_dir(*folder);
// source := join(folder.path, "src");
//
// assert(!failed(make_dir(join(source, "inner"), parents = true)));
// assert(!failed(write_text(join(source, "inner/f.txt"), "deep")));
// assert(!failed(copy_tree(source, join(folder.path, "dst"))));
// text, _ := read_text(join(folder.path, "dst/inner/f.txt"));
// defer free(text);
// assert(text == "deep");
// ```
copy_tree :: (from: string, to: string, overwrite := false) -> Fs_Failure {
    info, failure := stat(from);

    if failed(failure) return failure;
    if info.kind != .DIRECTORY return .{ .NOT_A_DIRECTORY, 0, from };

    from_absolute, from_failure := absolute(from);
    to_absolute, to_failure := absolute(to);

    if failed(from_failure) return from_failure;
    if failed(to_failure) return to_failure;
    if is_within(to_absolute, from_absolute) return .{ .INVALID, 0, to };

    // Two names can lead to one folder, through a link or a letter's case, so the folders themselves are compared too.
    #if OS != .WASM {
        inside, inside_failure := leads_into(to_absolute, from);

        if failed(inside_failure) return inside_failure;
        if inside return .{ .INVALID, 0, to };
    }

    made := make_dir(to, parents = true);

    if failed(made) return made;

    State :: struct {
        from: string;
        to: string;
        overwrite: bool;
        first: Fs_Failure;
    }

    state := State.{ from, to, overwrite, .{} };

    visit :: (entry: *Entry, state: *State) -> Walk_Step {
        target := join(state.to, entry.path);
        problem: Fs_Failure;

        if entry.kind == .DIRECTORY {
            problem = make_dir(target);

            if problem.error == .EXISTS && is_directory(target) problem = .{};
        } else if entry.kind == .FILE {
            // Never through a link in the destination, which could lead out of it.
            problem = copy_file(join(state.from, entry.path), target, state.overwrite, through_link = false);
        }

        if failed(problem) && !failed(state.first) state.first = problem;

        return .CONTINUE;
    }

    walked := walk(from, .{ recursive = true, include_directories = true }, *state, visit);

    if failed(state.first) return state.first;

    return walked;
}

// Moves `from` to `to`. With `overwrite` false it fails with `EXISTS` when `to` is there (checked first, so another
// program can still create it in between). Like a rename, it takes the place of a symbolic link at `to`. A file moved across volumes is copied and then removed; a folder or a link cannot be,
// and fails with `CROSS_DEVICE`.
//
// ```jai
// folder := make_temp_dir("jai-doc-move-");
// defer remove_temp_dir(*folder);
// a := join(folder.path, "a.txt");
// b := join(folder.path, "b.txt");
//
// assert(!failed(write_text(a, "x")));
// assert(!failed(move(a, b)));
// assert(!exists(a) && exists(b));
// ```
move :: (from: string, to: string, overwrite := false) -> Fs_Failure {
    _, source_failure := stat(from, follow_links = false);

    if failed(source_failure) return source_failure;

    if !overwrite {
        _, there := stat(to, follow_links = false);

        if !failed(there) return .{ .EXISTS, 0, to };
    }

    failure := sys_rename(from, to);

    if failure.error != .CROSS_DEVICE return failure;

    info, _ := stat(from, follow_links = false);

    if info.kind != .FILE return failure;

    copied := copy_file(from, to, overwrite, through_link = false);

    if failed(copied) return copied;

    return sys_remove_file(from);
}

// Moves the file `from` to `to` in one step of the file system, replacing `to` when it exists: a reader finds the old
// content or the new. Both must be on the same volume; a missing `from` fails and leaves `to` alone. To change a file
// safely by hand: write a second file in the same folder, `sync` it, `replace`, then `sync_directory` on the folder.
// (`write_all` does all that for you.)
//
// ```jai
// folder := make_temp_dir("jai-doc-replace-");
// defer remove_temp_dir(*folder);
// a := join(folder.path, "a.txt");
// b := join(folder.path, "b.txt");
//
// assert(!failed(write_text(a, "new")));
// assert(!failed(write_text(b, "old")));
// assert(!failed(replace(a, b)));
// text, _ := read_text(b);
// defer free(text);
// assert(text == "new");
// ```
replace :: (from: string, to: string) -> Fs_Failure {
    return sys_rename(from, to);
}

#if OS != .WASM {
    // Sets when the content of `path` was last changed, in nanoseconds since 1970-01-01 UTC, the unit of `Info.modified_ns`. The
    // system may keep less precision than that. A link is followed. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-modified-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "a.txt");
    // assert(!failed(write_text(path, "a")));
    // assert(!failed(set_modified(path, 1500000000 * 1000000000)));
    // info, _ := stat(path);
    // assert(info.modified_ns == 1500000000 * 1000000000);
    // ```
    set_modified :: (path: string, modified_ns: s64) -> Fs_Failure {
        if !path.count return .{ .INVALID, 0, path };

        return sys_set_modified(path, modified_ns);
    }

    // Sets the permission bits of `path`, as `chmod` writes them, in hex because Jai has no octal literal: `0x1A4` is `0o644`, `0x1ED` is `0o755`. Only the lowest twelve bits are used.
    // Windows has only a read-only flag: a file without the owner's write bit (`0x80`) becomes read-only, and any other
    // bit is ignored. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-permissions-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "a.txt");
    // assert(!failed(write_text(path, "a")));
    // assert(!failed(set_permissions(path, 0x124)));
    // info, _ := stat(path);
    // assert(info.permissions & 0x80 == 0);
    // assert(!failed(set_permissions(path, 0x1A4)));
    // ```
    set_permissions :: (path: string, permissions: u32) -> Fs_Failure {
        if !path.count return .{ .INVALID, 0, path };

        return sys_set_permissions(path, permissions);
    }

    // How much room the volume holding `path` has, in bytes, for a file or a folder. Fails with `NOT_FOUND` when nothing is
    // there. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-space-");
    // defer remove_temp_dir(*folder);
    // space, failure := disk_space(folder.path);
    // assert(!failed(failure));
    // assert(space.total > 0 && space.available <= space.free && space.free <= space.total);
    // ```
    disk_space :: (path: string) -> Space, Fs_Failure {
        if !path.count return .{}, .{ .INVALID, 0, path };

        return sys_disk_space(path);
    }

    // Takes a lock on the file `stream` has open and waits for as long as another stream or program holds a conflicting
    // one. `.SHARED` locks go together; an `.EXCLUSIVE` one (the default) goes with none. The lock covers the whole file,
    // belongs to this stream, and ends with `unlock` or `close`. On Unix it is advisory: it orders programs that all ask for
    // it, and does not stop one that does not. On Windows it is mandatory. Locking again on the same stream changes the
    // lock's mode on Unix and fails on Windows, so lock once. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-lock-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "state.lock");
    // assert(!failed(write_text(path, "")));
    // file, _ := open(path, .READ_WRITE);
    // assert(!failed(lock(*file)));
    // // ... change what the lock protects ...
    // assert(!failed(unlock(*file)));
    // assert(!failed(close(*file)));
    // ```
    lock :: (stream: *Stream, mode := Lock_Mode.EXCLUSIVE) -> Fs_Failure {
        if !stream.handle || stream.is_standard_input return .{ .INVALID, 0, "" };

        locked, failure := sys_lock(stream.handle, mode, true);

        if locked stream.locked = true;

        return failure;
    }

    // Takes the lock `lock` describes if nothing conflicts, and says whether it did: `false` with no failure means another
    // stream or program holds one, and the stream has no lock. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-try-lock-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "state.lock");
    // assert(!failed(write_text(path, "")));
    // first, _ := open(path, .READ_WRITE);
    // second, _ := open(path, .READ_WRITE);
    // got, failure := try_lock(*first);
    // assert(!failed(failure) && got);
    // got, failure = try_lock(*second);
    // assert(!failed(failure) && !got);
    // assert(!failed(close(*first)) && !failed(close(*second)));
    // ```
    try_lock :: (stream: *Stream, mode := Lock_Mode.EXCLUSIVE) -> bool, Fs_Failure {
        if !stream.handle || stream.is_standard_input return false, .{ .INVALID, 0, "" };

        locked, failure := sys_lock(stream.handle, mode, false);

        if locked stream.locked = true;

        return locked, failure;
    }

    // Gives up the lock of `stream` so others can take it, once what was written has reached the system. Closing the stream does the same. Not on wasm: the name does
    // not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-unlock-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "state.lock");
    // assert(!failed(write_text(path, "")));
    // file, _ := open(path, .READ_WRITE);
    // assert(!failed(lock(*file)));
    // assert(!failed(unlock(*file)));
    // assert(!failed(close(*file)));
    // ```
    unlock :: (stream: *Stream) -> Fs_Failure {
        if !stream.handle || stream.is_standard_input return .{ .INVALID, 0, "" };

        flushed: Fs_Failure;

        if stream.writable flushed = sys_flush(stream.handle);

        failure := sys_unlock(stream.handle);

        if !failed(failure) stream.locked = false;

        return ifx failed(flushed) then flushed else failure;
    }

    // Makes a symbolic link at `path` that holds the text `target`. The text is kept as given: a relative one is read from the
    // folder of the link, and it need not name anything yet. Fails with `EXISTS` when `path` is taken. On Windows a link
    // needs the right to make one (developer mode, or an administrator). Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-link-");
    // defer remove_temp_dir(*folder);
    // path := join(folder.path, "a.txt");
    // assert(!failed(write_text(path, "data")));
    // link := join(folder.path, "link");
    // failure := make_link(link, "a.txt");
    // if !failed(failure) {
    //     assert(is_file(link)); // stat follows it
    //     info, _ := stat(link, follow_links = false);
    //     assert(info.kind == .LINK);
    // }
    // ```
    make_link :: (path: string, target: string) -> Fs_Failure {
        if !path.count || !target.count return .{ .INVALID, 0, path };

        return sys_make_link(path, target);
    }

    // Makes `path` a second name for the file `existing`: both then name one file, and `same_file` says so. The file must
    // exist and be on the same volume as `path`. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-hard-link-");
    // defer remove_temp_dir(*folder);
    // a := join(folder.path, "a.txt");
    // b := join(folder.path, "b.txt");
    // assert(!failed(write_text(a, "data")));
    // assert(!failed(make_hard_link(a, b)));
    // same, _ := same_file(a, b);
    // assert(same);
    // ```
    make_hard_link :: (existing: string, path: string) -> Fs_Failure {
        if !existing.count || !path.count return .{ .INVALID, 0, path };

        return sys_make_hard_link(existing, path);
    }

    // The text a symbolic link holds, from `context.allocator`; free it with `free`. Fails with `INVALID` when `path` is not a
    // link and `NOT_FOUND` when nothing is there. Windows gives the target with `/`. Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-read-link-");
    // defer remove_temp_dir(*folder);
    // link := join(folder.path, "link");
    // if !failed(make_link(link, "nowhere/yet")) {
    //     target, failure := read_link(link);
    //     defer free(target);
    //     assert(!failed(failure) && target == "nowhere/yet");
    // }
    // ```
    read_link :: (path: string) -> string, Fs_Failure {
        if !path.count return "", .{ .INVALID, 0, path };

        return sys_read_link(path);
    }

    // Whether `a` and `b` name the same file: the same path, or a hard link, or a path through a link. Both must exist.
    // Not on wasm: the name does not exist there.
    //
    // ```jai,skip_on(wasm)
    // folder := make_temp_dir("jai-doc-same-");
    // defer remove_temp_dir(*folder);
    // a := join(folder.path, "a.txt");
    // b := join(folder.path, "b.txt");
    // assert(!failed(write_text(a, "x")));
    // assert(!failed(write_text(b, "x")));
    // same, failure := same_file(a, join(folder.path, "../", file_name(folder.path), "a.txt"));
    // assert(!failed(failure) && same);
    // different, _ := same_file(a, b);
    // assert(!different);
    // ```
    same_file :: (a: string, b: string) -> bool, Fs_Failure {
        if !a.count return false, .{ .INVALID, 0, a };
        if !b.count return false, .{ .INVALID, 0, b };

        first_device, first_number, failure := sys_identity(a);

        if failed(failure) return false, failure;

        second_device, second_number, second := sys_identity(b);

        if failed(second) return false, second;

        return first_device == second_device && first_number == second_number, .{};
    }
}

// Moves `path` to the user's trash, where the user can still get it back.
//
// - path: the file or folder.
// - trash_folder: where the trash is. Empty is the system's: `<home>/.Trash` on macOS and `<data>/Trash` on Linux (the
//   freedesktop layout, with a `files` folder and an `info` folder that records the old place). Windows has no
//   trash folder to move into and fails with `UNSUPPORTED`.
//
// A name already in the trash gets a number after it. The trash must be on the same volume as `path`, or this fails with
// `CROSS_DEVICE`.
//
// ```jai
// folder := make_temp_dir("jai-doc-trash-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "old.txt");
// bin := join(folder.path, "bin");
//
// assert(!failed(write_text(path, "x")));
// assert(!failed(trash(path, bin)));
// assert(!exists(path));
// ```
trash :: (path: string, trash_folder := "") -> Fs_Failure {
    _, there := stat(path, follow_links = false);

    if failed(there) return there;

    folder := trash_folder;

    if !folder.count {
        #if OS == .WINDOWS {
            return .{ .UNSUPPORTED, 0, path };
        } else #if OS == .MACOS || OS == .IOS {
            if !home_directory().count return .{ .NOT_FOUND, 0, path };

            folder = join(home_directory(), ".Trash");
        } else {
            data, _ := Env.read_variable("XDG_DATA_HOME");

            if !data.count || data[0] != #char "/" {
                if !home_directory().count return .{ .NOT_FOUND, 0, path };

                data = join(home_directory(), ".local/share");
            }

            folder = join(data, "Trash");
        }
    }

    #if OS == .LINUX {
        files := join(folder, "files");
        info := join(folder, "info");
    } else {
        files := folder;
    }

    made := make_dir(files, parents = true);

    if failed(made) return made;

    #if OS == .LINUX {
        made = make_dir(info, parents = true);

        if failed(made) return made;
    }

    name := file_name(path);
    target := join(files, name);

    for 2..1000 {
        if !exists(target) break;

        target = join(files, tprint("% %", name, it));
    }

    #if OS == .LINUX {
        whole, resolved := absolute(path);

        if failed(resolved) return resolved;

        now := to_calendar(current_time_consensus(), .LOCAL);
        record := tprint("[Trash Info]\nPath=%\nDeletionDate=%-%-%T%:%:%\n", whole, now.year, pad2(now.month_starting_at_0 + 1), pad2(now.day_of_month_starting_at_0 + 1), pad2(now.hour), pad2(now.minute), pad2(now.second));
        record_path := join(info, tprint("%.trashinfo", file_name(target)));
        written := write_text(record_path, record);

        if failed(written) return written;
    }

    moved := move(path, target);

    #if OS == .LINUX {
        // Nothing arrived, so there is nothing to record.
        if failed(moved) && !exists(target) sys_remove_file(record_path);
    }

    return moved;
}

#scope_module

// Where a write to `path` lands: `path`, or what the symbolic links there lead to, which may not exist. A path read
// from a link is in temporary storage.
resolve_links :: (path: string) -> string, Fs_Failure {
    #if OS != .WASM {
        current := path;

        // As many links as Linux follows in one path.
        for 0..40 {
            info, failure := sys_stat(current, false);

            if failed(failure) || info.kind != .LINK return current, .{};

            target, read_failure := sys_read_link(current,, temp);

            // A Windows reparse point that is not a link, such as a file kept in the cloud, is written itself.
            if read_failure.error == .INVALID return current, .{};
            if failed(read_failure) return "", read_failure;

            current = sys_link_destination(current, target);
        }

        return "", .{ .LOOP, 0, path };
    } else {
        return path, .{};
    }
}

#scope_file

#if OS == .LINUX {
    pad2 :: (value: s64) -> string {
        return ifx value < 10 then tprint("0%", value) else tprint("%", value);
    }
}
