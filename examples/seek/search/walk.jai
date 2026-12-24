// Which files to search. Folders are searched recursively and in sorted order; folders whose
// name starts with `.` are skipped (one named on the command line is still searched).

// Everything that names a file to search, sorted by path with duplicates removed. A path that
// cannot be read becomes an entry in `errors`. The strings are allocated.
list_files :: (options: Options) -> files: [..] string, errors: [..] string {
    state: Walk_State;
    state.globs = options.globs;

    roots := options.paths;

    if roots.count == 0 roots = string.["."];

    for roots {
        if F.is_directory(it) {
            state.root = it;

            // `d` and `d/` are one folder, and must give its files one name.
            while state.root.count > 1 && ends_with(state.root, "/") state.root.count -= 1;

            // Each folder comes back in path order, so only the roots need ordering among themselves.
            if F.failed(F.walk(it, .{ recursive = true, skip_hidden_directories = true }, *state, collect)) {
                array_add(*state.errors, heap_print("%: cannot read folder", it));
            }
        } else if F.is_file(it) {
            if glob_any(options.globs, it) array_add(*state.files, copy_string(it));
        } else if F.exists(it) {
            // Opening a pipe or a device can wait for ever.
            array_add(*state.errors, heap_print("%: not a regular file", it));
        } else {
            array_add(*state.errors, heap_print("%: no such file or folder", it));
        }
    }

    quick_sort(state.files, compare_strings);
    drop_repeats(*state.files);

    return state.files, state.errors;
}

#scope_file

Walk_State :: struct {
    globs: [] string;
    root: string;
    files: [..] string;
    errors: [..] string;
}

collect :: (entry: *F.Entry, state: *Walk_State) -> F.Walk_Step {
    if entry.kind == .DIRECTORY return .CONTINUE;

    full := tprint("%/%", state.root, entry.path);

    // Pipes, sockets and devices are left alone. A link counts as what it leads to, and one that
    // leads nowhere is kept, to be reported as unreadable.
    if entry.kind != .FILE {
        info, failure := F.stat(full);

        if !F.failed(failure) && info.kind != .FILE return .CONTINUE;
    }

    if glob_any(state.globs, full) array_add(*state.files, copy_string(full));

    return .CONTINUE;
}

// `files` is sorted, so equal names are neighbours.
drop_repeats :: (files: *[..] string) {
    kept := 0;

    for files.* {
        if kept > 0 && files.*[kept - 1] == it {
            free(it);
        } else {
            files.*[kept] = it;
            kept += 1;
        }
    }

    files.count = kept;
}

heap_print :: (format: string, args: ..Any) -> string {
    return copy_string(tprint(format, ..args));
}
