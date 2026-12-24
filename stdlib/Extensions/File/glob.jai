// Finding paths by pattern.
//
// A pattern is made of `/`-separated parts. In a part `*` stands for any run of characters (none included), `?` for one
// character, and every other character for itself. A part that is exactly `**` stands for any number of folders,
// none included. `*` and `?` never cross a `/`, and they match names that start with a dot like any other.

// Whether `path` matches `pattern`, both with `/` (a `\` in either counts as `/`). The whole path must match.
//
// ```jai
// assert(glob_match("*.jai", "main.jai"));
// assert(!glob_match("*.jai", "src/main.jai"));
// assert(glob_match("**/*.jai", "main.jai"));
// assert(glob_match("**/*.jai", "a/b/main.jai"));
// assert(glob_match("a?c", "abc") && !glob_match("a?c", "ac"));
// assert(glob_match("src/**", "src") && glob_match("src/**", "src/a/b"));
// ```
glob_match :: (pattern: string, path: string) -> bool {
    pattern_parts := split_parts(pattern);
    path_parts := split_parts(path);

    defer array_free(pattern_parts);
    defer array_free(path_parts);

    return match_parts(pattern_parts, path_parts);
}

// The files and folders below `folder` whose path (relative to `folder`) matches `pattern`, sorted as `list` sorts them,
// from `context.allocator`; free them with `free_entries`. Links to folders are listed, never entered. A pattern with no `/` and
// no `**` looks only at the folder's own children; any other pattern walks the whole tree below it.
//
// ```jai
// folder := make_temp_dir("jai-doc-glob-");
// defer remove_temp_dir(*folder);
// assert(!failed(make_dir(join(folder.path, "src/deep"), parents = true)));
// assert(!failed(write_text(join(folder.path, "a.jai"), "")));
// assert(!failed(write_text(join(folder.path, "src/b.jai"), "")));
// assert(!failed(write_text(join(folder.path, "src/deep/c.jai"), "")));
// assert(!failed(write_text(join(folder.path, "src/d.txt"), "")));
//
// all, failure := glob(folder.path, "**/*.jai");
// defer free_entries(all);
// assert(!failed(failure) && all.count == 3);
// assert(all[0].path == "a.jai" && all[2].path == "src/deep/c.jai");
//
// top, _ := glob(folder.path, "*.jai");
// defer free_entries(top);
// assert(top.count == 1);
// ```
glob :: (folder: string, pattern: string) -> [] Entry, Fs_Failure {
    deep := false;

    for pattern {
        if it == #char "/" || it == #char "\\" deep = true;
    }

    entries, failure, _ := list(folder, .{ recursive = deep, include_directories = true });

    kept: [..] Entry;

    for entry: entries {
        if glob_match(pattern, entry.path) {
            array_add(*kept, entry);
        } else {
            free(entry.path.data);
        }
    }

    array_free(entries);

    return kept, failure;
}

#scope_file

split_parts :: (text: string) -> [..] string {
    parts: [..] string;
    start := 0;

    for 0..text.count {
        if it == text.count || text[it] == #char "/" || text[it] == #char "\\" {
            if it > start array_add(*parts, slice(text, start, it - start));
            start = it + 1;
        }
    }

    return parts;
}

// Without recursion: `**` first stands for nothing, and on a mismatch the last one takes one more part. An earlier `**` never needs to
// take more, as the last one can take whatever it would have.
match_parts :: (pattern: [] string, path: [] string) -> bool {
    p := 0;
    t := 0;
    star := -1;
    mark := 0;

    while t < path.count {
        if p < pattern.count && pattern[p] == "**" {
            star = p;
            mark = t;
            p += 1;
        } else if p < pattern.count && match_part(pattern[p], path[t]) {
            p += 1;
            t += 1;
        } else if star >= 0 {
            p = star + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }

    while p < pattern.count && pattern[p] == "**" p += 1;

    return p == pattern.count;
}

// `*` and `?` inside one name, without recursion: remember the last `*` and back up to it on a mismatch.
match_part :: (pattern: string, name: string) -> bool {
    p := 0;
    t := 0;
    star := -1;
    mark := 0;

    while t < name.count {
        if p < pattern.count && pattern[p] == #char "*" {
            star = p;
            mark = t;
            p += 1;
        } else if p < pattern.count && (pattern[p] == #char "?" || pattern[p] == name[t]) {
            p += 1;
            t += 1;
        } else if star >= 0 {
            p = star + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }

    while p < pattern.count && pattern[p] == #char "*" p += 1;

    return p == pattern.count;
}
