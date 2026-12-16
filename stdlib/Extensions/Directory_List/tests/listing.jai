// `list_directory` and `visit_directory`: sorted relative paths, early stops and the reason a listing failed.
#import "Basic";
#import "String";
F :: #import "File";
D :: #import "Extensions/Directory_List";
E :: #import "Extensions/Environment";

join :: (entries: [] string) -> string {
    builder: String_Builder;

    for entries {
        if it_index > 0 append(*builder, ",");
        append(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

touch :: (root: string, relative: string) {
    assert(F.write_entire_file(tprint("%/%", root, relative), "x"));
}

main :: () {
    root := tprint("%/jai-directory-list-test", E.temp_directory());
    names := string.["a/m/k.txt", "a/z.txt", "a.txt", "b.txt", ".dot.txt", ".hidden/x.txt"];

    for names {
        parent := path_strip_filename(tprint("%/%", root, it));
        assert(F.make_directory_if_it_does_not_exist(parent, recursive = true));
    }

    assert(F.make_directory_if_it_does_not_exist(tprint("%/c", root)));

    for names touch(root, it);

    defer {
        for names F.file_delete(tprint("%/%", root, it));

        F.delete_directory(tprint("%/a/m", root));
        F.delete_directory(tprint("%/a", root));
        F.delete_directory(tprint("%/.hidden", root));
        F.delete_directory(tprint("%/c", root));
        F.delete_directory(root);
    }

    // The top level only, relative to the folder and in byte order of the names.
    entries, error, truncated := D.list_directory(root);

    assert(error == .NONE && !truncated);
    assert(join(entries) == ".dot.txt,a.txt,b.txt");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ include_directories = true });
    assert(join(entries) == ".dot.txt,.hidden,a.txt,a,b.txt,c");
    D.free_listing(entries);

    // Recursive: each folder's entries are in name order and a folder comes right before what is in it.
    entries, error, truncated = D.list_directory(root, .{ recursive = true });
    assert(join(entries) == ".dot.txt,.hidden/x.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ recursive = true, include_directories = true });
    assert(join(entries) == ".dot.txt,.hidden,.hidden/x.txt,a.txt,a,a/m,a/m/k.txt,a/z.txt,b.txt,c");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ recursive = true, include_files = false, include_directories = true });
    assert(join(entries) == ".hidden,a,a/m,c");
    D.free_listing(entries);

    // Hidden files, and hidden folders with what is below them, can each be left out.
    entries, error, truncated = D.list_directory(root, .{ recursive = true, include_directories = true, skip_hidden_files = true, skip_hidden_directories = true });
    assert(join(entries) == "a.txt,a,a/m,a/m/k.txt,a/z.txt,b.txt,c");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ recursive = true, skip_hidden_directories = true });
    assert(join(entries) == ".dot.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ recursive = true, skip_hidden_files = true });
    assert(join(entries) == ".hidden/x.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    D.free_listing(entries);

    // A limit stops the walk; `truncated` says whether there was more, and a limit that fits does not claim it.
    entries, error, truncated = D.list_directory(root, .{ recursive = true, limit = 3 });
    assert(error == .NONE && truncated);
    assert(join(entries) == ".dot.txt,.hidden/x.txt,a.txt");
    D.free_listing(entries);

    entries, error, truncated = D.list_directory(root, .{ recursive = true, limit = 6 });
    assert(error == .NONE && !truncated && entries.count == 6);
    D.free_listing(entries);

    // The visitor stops when it says so, and sees the folder's own name and depth.
    Seen :: struct {
        count: int;
        last: string;
        deepest: int;
    }

    seen: Seen;

    stop_at_third :: (entry: *D.Directory_Entry, seen: *Seen) -> bool {
        seen.count += 1;
        seen.last = copy_string(entry.path);
        seen.deepest = max(seen.deepest, entry.depth);

        return seen.count < 3;
    }

    error = D.visit_directory(root, .{ recursive = true }, *seen, stop_at_third);
    assert(error == .NONE && seen.count == 3 && seen.last == "a.txt" && seen.deepest == 1);

    // Why it failed.
    entries, error, truncated = D.list_directory(tprint("%/missing", root));
    assert(error == .NOT_FOUND && entries.count == 0);

    entries, error, truncated = D.list_directory(tprint("%/b.txt", root));
    assert(error == .NOT_A_DIRECTORY && entries.count == 0);

    entries, error, truncated = D.list_directory("");
    assert(error == .NOT_FOUND && entries.count == 0);
    print("ok\n");
}

//= stdout
//| ok
