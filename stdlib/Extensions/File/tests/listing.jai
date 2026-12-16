// `list` and `walk`: sorted relative paths, skipping and stopping, and the reason a listing failed.
#import "Basic";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

joined :: (entries: [] F.Entry) -> string {
    builder: String_Builder;

    for entries {
        if it_index > 0 append(*builder, ",");

        append(*builder, it.path);
    }

    return builder_to_string(*builder,, temp);
}

touch :: (root: string, relative: string) {
    path := F.join(root, relative);

    check(F.make_dir(F.parent(path), parents = true));
    check(F.write_text(path, "x"));
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-listing-");

    check(made);
    defer F.remove_temp_dir(*folder);

    root := folder.path;

    for string.["a/m/k.txt", "a/z.txt", "a.txt", "b.txt", ".dot.txt", ".hidden/x.txt"] touch(root, it);

    check(F.make_dir(F.join(root, "c")));

    // The top level only, relative to the folder and in byte order of the names.
    entries, failure, truncated := F.list(root);

    check(failure);
    assert(!truncated && joined(entries) == ".dot.txt,a.txt,b.txt");
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ include_directories = true });
    assert(joined(entries) == ".dot.txt,.hidden,a.txt,a,b.txt,c");
    F.free_entries(entries);

    // Recursive: each folder's entries are in name order and a folder comes right before what is in it.
    entries, failure, truncated = F.list(root, .{ recursive = true });
    assert(joined(entries) == ".dot.txt,.hidden/x.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ recursive = true, include_directories = true });
    assert(joined(entries) == ".dot.txt,.hidden,.hidden/x.txt,a.txt,a,a/m,a/m/k.txt,a/z.txt,b.txt,c");
    assert(entries[5].name == "m" && entries[5].depth == 1 && entries[5].kind == .DIRECTORY);
    assert(entries[1].kind == .DIRECTORY && entries[0].kind == .FILE);
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ recursive = true, include_files = false, include_directories = true });
    assert(joined(entries) == ".hidden,a,a/m,c");
    F.free_entries(entries);

    // Hidden files, and hidden folders with what is below them, can each be left out.
    entries, failure, truncated = F.list(root, .{ recursive = true, include_directories = true, skip_hidden_files = true, skip_hidden_directories = true });
    assert(joined(entries) == "a.txt,a,a/m,a/m/k.txt,a/z.txt,b.txt,c");
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ recursive = true, skip_hidden_directories = true });
    assert(joined(entries) == ".dot.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ recursive = true, skip_hidden_files = true });
    assert(joined(entries) == ".hidden/x.txt,a.txt,a/m/k.txt,a/z.txt,b.txt");
    F.free_entries(entries);

    // A limit stops the walk; `truncated` says whether there was more, and a limit that fits does not claim it.
    entries, failure, truncated = F.list(root, .{ recursive = true, limit = 3 });
    check(failure);
    assert(truncated && joined(entries) == ".dot.txt,.hidden/x.txt,a.txt");
    F.free_entries(entries);

    entries, failure, truncated = F.list(root, .{ recursive = true, limit = 6 });
    check(failure);
    assert(!truncated && entries.count == 6);
    F.free_entries(entries);

    // The callback stops when it says so, and sees the depth.
    Seen :: struct {
        count: int;
        last: string;
        deepest: int;
    }

    seen: Seen;

    stop_at_third :: (entry: *F.Entry, seen: *Seen) -> F.Walk_Step {
        seen.count += 1;
        seen.last = copy_string(entry.path);
        seen.deepest = max(seen.deepest, entry.depth);

        return ifx seen.count < 3 then F.Walk_Step.CONTINUE else .STOP;
    }

    check(F.walk(root, .{ recursive = true }, *seen, stop_at_third));
    assert(seen.count == 3 && seen.last == "a.txt" && seen.deepest == 1);

    // `.SKIP` does not enter a folder.
    skipped: [..] string;

    skip_a :: (entry: *F.Entry, skipped: *[..] string) -> F.Walk_Step {
        array_add(skipped, copy_string(entry.path));

        return ifx entry.name == "a" then F.Walk_Step.SKIP else .CONTINUE;
    }

    check(F.walk(root, .{ recursive = true, include_directories = true, skip_hidden_files = true, skip_hidden_directories = true }, *skipped, skip_a));

    builder: String_Builder;

    for skipped {
        if it_index > 0 append(*builder, ",");
        append(*builder, it);
    }

    assert(builder_to_string(*builder) == "a.txt,a,b.txt,c");

    // Why it failed.
    entries, failure, truncated = F.list(F.join(root, "missing"));
    assert(failure.error == .NOT_FOUND && entries.count == 0);

    entries, failure, truncated = F.list(F.join(root, "b.txt"));
    assert(failure.error == .NOT_A_DIRECTORY && entries.count == 0);

    entries, failure, truncated = F.list("");
    assert(failure.error == .INVALID && entries.count == 0);
    print("ok\n");
}

//= stdout
//| ok
