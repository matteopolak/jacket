#import "Basic";
#import "String";
#import "Sort";
Utilities :: #import "File_Utilities";

// Why a listing did not complete.
List_Error :: enum {
    // It did.
    NONE;
    // Nothing that can be examined is at the path, or the path is empty.
    NOT_FOUND;
    // The path is a file, not a folder.
    NOT_A_DIRECTORY;
    // A folder, the one asked for or one below it, or an entry in it, could not be read. The rest is still listed.
    UNREADABLE;
}

// What to list and how far to go. A zero `Directory_Options` lists the files directly in the folder.
Directory_Options :: struct {
    // Go into sub-folders. Links to folders are not entered.
    recursive := false;
    // Report files (and everything that is not a folder, links included).
    include_files := true;
    // Report folders too.
    include_directories := false;
    // Leave out files whose name starts with `.`.
    skip_hidden_files := false;
    // Leave out folders whose name starts with `.`, and what is in them.
    skip_hidden_directories := false;
    // With `list_directory`, the most entries to return, `0` for no limit.
    limit := 0;
}

// One entry as `visit_directory` shows it. The strings are valid only during the call: copy them to keep them.
Directory_Entry :: struct {
    // The path below the folder that was asked about, with `/`.
    path: string;
    // The last part of `path`.
    name: string;
    is_directory: bool;
    // How many folders below the asked folder the entry is: `0` for a direct child.
    depth: s64;
}

// Calls `proc` with `user_data` for each entry of the folder `path` in the order described in the module, and returns why
// the walk did not complete, or `.NONE`. When `proc` returns `false` the walk stops at once and the result is `.NONE`.
// `options.limit` is not used here: stop by returning `false`.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/Directory_List";
// root := tprint("%/jai-doc-visit-directory", temp_directory());
// assert(make_directory_if_it_does_not_exist(root));
// assert(write_entire_file(tprint("%/a.txt", root), "a"));
// assert(write_entire_file(tprint("%/b.txt", root), "b"));
// defer {
//     file_delete(tprint("%/a.txt", root));
//     file_delete(tprint("%/b.txt", root));
//     delete_directory(root);
// }
//
// first: string;
// first_name :: (entry: *Directory_Entry, first: *string) -> bool {
//     first.* = copy_string(entry.name);
//     return false; // enough
// }
//
// assert(visit_directory(root, .{}, *first, first_name) == .NONE);
// assert(first == "a.txt");
// ```
visit_directory :: (path: string, options: Directory_Options, user_data: $T, proc: (entry: *Directory_Entry, user_data: T) -> bool) -> List_Error {
    directory, found := Utilities.is_directory(path);

    if !found return .NOT_FOUND;
    if !directory return .NOT_A_DIRECTORY;

    stopped := false;

    return walk(path, "", 0, options, user_data, proc, *stopped);
}

// The entries of the folder `path` as relative paths, in the order described in the module, with why it stopped short and
// whether `options.limit` cut it. The paths and the array come from `context.allocator`; free them with `free_listing`.
// After an error the entries found before it are still returned.
//
// `truncated` is `true` only when the limit was reached and there was at least one more entry.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/Directory_List";
// root := tprint("%/jai-doc-list-directory", temp_directory());
// assert(make_directory_if_it_does_not_exist(root));
// for string.["a", "b", "c"] assert(write_entire_file(tprint("%/%.txt", root, it), "x"));
// defer {
//     for string.["a", "b", "c"] file_delete(tprint("%/%.txt", root, it));
//     delete_directory(root);
// }
//
// entries, error, truncated := list_directory(root, .{ limit = 2 });
// defer free_listing(entries);
// assert(error == .NONE && truncated);
// assert(entries.count == 2 && entries[0] == "a.txt" && entries[1] == "b.txt");
// ```
list_directory :: (path: string, options := Directory_Options.{}) -> entries: [] string, error: List_Error, truncated: bool {
    Collected :: struct {
        entries: [..] string;
        limit: s64;
        truncated: bool;
    }

    collected: Collected;
    collected.limit = options.limit;

    collect :: (entry: *Directory_Entry, collected: *Collected) -> bool {
        if collected.limit > 0 && collected.entries.count >= collected.limit {
            collected.truncated = true;
            return false;
        }

        array_add(*collected.entries, copy_string(entry.path));

        return true;
    }

    error := visit_directory(path, options, *collected, collect);

    return collected.entries, error, collected.truncated;
}

// Frees what `list_directory` returned: each path and the array.
free_listing :: (entries: [] string) {
    for entries free(it);
    array_free(entries);
}

#scope_file

Child :: struct {
    name: string;
    is_directory: bool;
}

gather :: (full: string, children: *[..] Child) -> bool {
    collect :: (info: *Utilities.File_Visit_Info, children: *[..] Child) {
        if info.had_error return;

        // A link to a folder is listed as what it is not entered as: an entry that is not a folder.
        array_add(children, .{ copy_string(info.short_name), info.is_directory && !info.is_symlink });
    }

    return Utilities.visit_files(full, false, children, collect, visit_directories = true, follow_directory_symlinks = false);
}

// Files by name and folders by name plus `/`, which puts every path in byte order: `a.txt` before the folder `a`, whose
// paths all start with `a/`.
by_path :: (a: Child, b: Child) -> s64 {
    key_a := ifx a.is_directory then tprint("%/", a.name) else a.name;
    key_b := ifx b.is_directory then tprint("%/", b.name) else b.name;

    return compare_strings(key_a, key_b);
}

walk :: (full: string, relative: string, depth: s64, options: Directory_Options, user_data: $T, proc: (entry: *Directory_Entry, user_data: T) -> bool, stopped: *bool) -> List_Error {
    children: [..] Child;

    defer {
        for children free(it.name);
        array_free(children);
    }

    // Entries that could be read are still walked when another could not; the result then says so.
    result := ifx gather(full, *children) then List_Error.NONE else .UNREADABLE;

    quick_sort(children, by_path);

    for children {
        if begins_with(it.name, ".") && ((it.is_directory && options.skip_hidden_directories) || (!it.is_directory && options.skip_hidden_files)) continue;

        mark := get_temporary_storage_mark();

        defer set_temporary_storage_mark(mark);

        path := ifx relative.count then tprint("%/%", relative, it.name) else it.name;

        if (it.is_directory && options.include_directories) || (!it.is_directory && options.include_files) {
            entry := Directory_Entry.{ path, it.name, it.is_directory, depth };

            if !proc(*entry, user_data) {
                stopped.* = true;
                return .NONE;
            }
        }

        if it.is_directory && options.recursive {
            error := walk(tprint("%/%", full, it.name), path, depth + 1, options, user_data, proc, stopped);

            if stopped.* return .NONE;
            if error != .NONE result = error;
        }
    }

    return result;
}
