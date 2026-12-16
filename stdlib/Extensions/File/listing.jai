// Listing a folder as sorted relative paths, and walking a tree with a way to skip and stop.
//
// The order is the same on every machine: paths are in byte order, so the files of a tree come out as `sort` in the C
// locale would put them. A folder's own entry comes right before the paths inside it, where those paths sort (`a.txt`
// comes before the folder `a`, because `a.txt` sorts before `a/b`). Paths use `/`. Links to folders are listed as links and
// not entered, so a walk cannot loop.

// Calls `visit` with `user_data` for each entry of the folder `path`, in the order above. `visit` returns what to do
// next: `.CONTINUE`, `.SKIP` to not enter a folder, or `.STOP` to end the walk, which then succeeds. The entry's strings
// are valid only during the call. `options.limit` is not used here: stop by returning `.STOP`.
//
// What could not be read does not end the walk: the rest is still visited, and the first failure is returned at the end
// (a missing path fails with `NOT_FOUND`, a file with `NOT_A_DIRECTORY`).
//
// ```jai
// folder := make_temp_dir("jai-doc-walk-");
// defer remove_temp_dir(*folder);
// assert(!failed(write_text(join(folder.path, "a.txt"), "a")));
// assert(!failed(write_text(join(folder.path, "b.txt"), "b")));
//
// first: string;
// pick :: (entry: *Entry, first: *string) -> Walk_Step {
//     first.* = copy_string(entry.name);
//     return .STOP; // enough
// }
//
// assert(!failed(walk(folder.path, .{}, *first, pick)));
// assert(first == "a.txt");
// ```
walk :: (path: string, options: Walk_Options, user_data: $T, visit: (entry: *Entry, user_data: T) -> Walk_Step) -> Fs_Failure {
    info, failure := stat(path);

    if failed(failure) return failure;
    if info.kind != .DIRECTORY return .{ .NOT_A_DIRECTORY, 0, path };

    stopped := false;

    return walk_folder(path, "", 0, options, user_data, visit, *stopped);
}

// The entries of the folder `path` as relative paths in the order above, from `context.allocator`; free them with
// `free_entries`. After a failure the entries found before it are still returned. `truncated` is true only when `limit`
// cut the list and there was at least one more entry.
//
// ```jai
// folder := make_temp_dir("jai-doc-list-");
// defer remove_temp_dir(*folder);
// assert(!failed(make_dir(join(folder.path, "b"))));
// assert(!failed(write_text(join(folder.path, "b/two.txt"), "2")));
// assert(!failed(write_text(join(folder.path, "one.txt"), "1")));
//
// entries, failure, truncated := list(folder.path, .{ recursive = true });
// defer free_entries(entries);
// assert(!failed(failure) && !truncated && entries.count == 2);
// assert(entries[0].path == "b/two.txt" && entries[1].path == "one.txt");
//
// _, missing, _ := list(join(folder.path, "nothing"));
// assert(missing.error == .NOT_FOUND);
// ```
list :: (path: string, options := Walk_Options.{}) -> entries: [] Entry, failure: Fs_Failure, truncated: bool {
    Collected :: struct {
        entries: [..] Entry;
        limit: s64;
        truncated: bool;
    }

    collected: Collected;
    collected.limit = options.limit;

    collect :: (entry: *Entry, collected: *Collected) -> Walk_Step {
        if collected.limit > 0 && collected.entries.count >= collected.limit {
            collected.truncated = true;
            return .STOP;
        }

        copy: Entry = entry.*;
        copy.path = copy_string(entry.path);
        copy.name = slice(copy.path, copy.path.count - entry.name.count, entry.name.count);

        array_add(*collected.entries, copy);

        return .CONTINUE;
    }

    failure := walk(path, options, *collected, collect);

    return collected.entries, failure, collected.truncated;
}

// Frees what `list` returned: each path and the array.
free_entries :: (entries: [] Entry) {
    for entries free(it.path.data);

    array_free(entries);
}

#scope_file

Child :: struct {
    name: string;
    kind: Kind;
}

// Whether the name is entered like a folder: a real folder, never a link.
is_folder :: (child: Child) -> bool {
    return child.kind == .DIRECTORY;
}

// Byte order of the names as paths: a folder sorts as its name plus `/`.
child_before :: (a: Child, b: Child) -> bool {
    key_a := ifx is_folder(a) then tprint("%/", a.name) else a.name;
    key_b := ifx is_folder(b) then tprint("%/", b.name) else b.name;
    shared := min(key_a.count, key_b.count);

    at := 0;

    while at < shared {
        if key_a[at] != key_b[at] return key_a[at] < key_b[at];

        at += 1;
    }

    return key_a.count < key_b.count;
}

// A merge sort: stable, with no recursion and no allocation beyond one scratch array.
sort_children :: (children: [] Child) {
    if children.count < 2 return;

    scratch := NewArray(children.count, Child,, temp);
    width := 1;
    from := children;
    to := scratch;

    while width < children.count {
        start := 0;

        while start < children.count {
            middle := min(start + width, children.count);
            end := min(start + 2 * width, children.count);
            left := start;
            right := middle;
            out := start;

            while left < middle && right < end {
                if child_before(from[right], from[left]) {
                    to[out] = from[right];
                    right += 1;
                } else {
                    to[out] = from[left];
                    left += 1;
                }

                out += 1;
            }

            while left < middle {
                to[out] = from[left];
                left += 1;
                out += 1;
            }

            while right < end {
                to[out] = from[right];
                right += 1;
                out += 1;
            }

            start += 2 * width;
        }

        swap := from;

        from = to;
        to = swap;
        width *= 2;
    }

    if from.data != children.data {
        memcpy(children.data, from.data, children.count * size_of(Child));
    }
}

walk_folder :: (full: string, relative: string, depth: s64, options: Walk_Options, user_data: $T, visit: (entry: *Entry, user_data: T) -> Walk_Step, stopped: *bool) -> Fs_Failure {
    names: [..] string;
    children: [..] Child;

    defer {
        for names free(it);
        array_free(names);
        array_free(children);
    }

    result := sys_list_names(full, *names);

    for names {
        info, failure := sys_stat(join(full, it), false);

        if failed(failure) {
            if !failed(result) result = failure;

            continue;
        }

        array_add(*children, .{ it, info.kind });
    }

    sort_children(children);

    for child: children {
        hidden := child.name.count > 0 && child.name[0] == #char ".";

        if hidden && is_folder(child) && options.skip_hidden_directories continue;
        if hidden && !is_folder(child) && options.skip_hidden_files continue;

        mark := get_temporary_storage_mark();

        defer set_temporary_storage_mark(mark);

        entry_path := ifx relative.count then tprint("%/%", relative, child.name) else child.name;
        reported := ifx is_folder(child) then options.include_directories else options.include_files;
        step := Walk_Step.CONTINUE;

        if reported {
            entry := Entry.{ entry_path, child.name, child.kind, depth };

            step = visit(*entry, user_data);
        }

        if step == .STOP {
            stopped.* = true;

            return .{};
        }

        if is_folder(child) && options.recursive && step != .SKIP {
            below := walk_folder(join(full, child.name), entry_path, depth + 1, options, user_data, visit, stopped);

            if stopped.* return .{};

            if failed(below) && !failed(result) result = below;
        }
    }

    return result;
}
