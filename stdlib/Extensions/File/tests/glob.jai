// `glob_match` and `glob`.
#import "Basic";
F :: #import "Extensions/File";

names :: (entries: [] F.Entry) -> string {
    builder: String_Builder;

    for entries {
        if it_index > 0 append(*builder, ",");
        append(*builder, it.path);
    }

    return builder_to_string(*builder,, temp);
}

make :: (folder: string, relative: string, file := true) {
    path := F.join(folder, relative);

    if file {
        assert(!F.failed(F.make_dir(F.parent(path), parents = true)));
        assert(!F.failed(F.write_text(path, "")));
    } else {
        assert(!F.failed(F.make_dir(path, parents = true)));
    }
}

// Each part matches on its own; `*` and `?` stop at `/`.
parts_match_alone :: () {
    assert(F.glob_match("*", "a"));
    assert(!F.glob_match("*", "")); // the empty path names nothing
    assert(!F.glob_match("*", "a/b"));
    assert(F.glob_match("a*c", "abbbc") && F.glob_match("a*c", "ac"));
    assert(!F.glob_match("a*c", "acb"));
    assert(F.glob_match("*a*b*", "xxaxxbxx"));
    assert(!F.glob_match("*a*b*", "xxbxxaxx"));
    assert(F.glob_match("?", "x") && !F.glob_match("?", "") && !F.glob_match("?", "xy"));
    assert(F.glob_match(".*", ".hidden") && F.glob_match("*", ".hidden"));
    assert(F.glob_match("é?", "éa"));
}

double_star_is_any_depth :: () {
    assert(F.glob_match("**", ""));
    assert(F.glob_match("**", "a/b/c"));
    assert(F.glob_match("a/**/c", "a/c") && F.glob_match("a/**/c", "a/x/y/c"));
    assert(!F.glob_match("a/**/c", "b/c"));
    assert(F.glob_match("**/*.jai", "x.jai") && F.glob_match("**/*.jai", "a/b/x.jai"));
    assert(!F.glob_match("**/*.jai", "a/b/x.txt"));
    assert(F.glob_match("**/a/**/b/**", "x/a/b/a/y/b") && !F.glob_match("**/a/**/b", "a/b/c"));
}

// The work grows with the pattern times the path, not with every way to share the parts out.
many_double_stars_end :: () {
    pattern: String_Builder;
    path: String_Builder;

    for 1..40 append(*pattern, "**/a/");
    for 1..200 append(*path, "a/");

    append(*pattern, "b");
    append(*path, "c");

    assert(!F.glob_match(builder_to_string(*pattern,, temp), builder_to_string(*path,, temp)));
}

backslash_counts_as_slash :: () {
    assert(F.glob_match("a\\*.txt", "a/b.txt"));
    assert(F.glob_match("a/*.txt", "a\\b.txt"));
}

finds_by_pattern :: () {
    folder := F.make_temp_dir("jai-glob-test-");

    defer F.remove_temp_dir(*folder);

    make(folder.path, "a.jai");
    make(folder.path, "b.txt");
    make(folder.path, "src/c.jai");
    make(folder.path, "src/deep/d.jai");
    make(folder.path, "src/deep/e.txt");
    make(folder.path, "empty", file = false);

    found, failure := F.glob(folder.path, "*.jai");

    assert(!F.failed(failure));
    assert(names(found) == "a.jai", names(found));
    F.free_entries(found);

    found, failure = F.glob(folder.path, "**/*.jai");
    assert(!F.failed(failure));
    assert(names(found) == "a.jai,src/c.jai,src/deep/d.jai", names(found));
    F.free_entries(found);

    found, failure = F.glob(folder.path, "src/*");
    assert(!F.failed(failure));
    assert(names(found) == "src/c.jai,src/deep", names(found));
    assert(found[1].kind == .DIRECTORY);
    F.free_entries(found);

    found, failure = F.glob(folder.path, "*.nothing");
    assert(!F.failed(failure) && found.count == 0);
    F.free_entries(found);
}

missing_folder_fails :: () {
    found, failure := F.glob("/jacket-no-such-folder-glob", "*");
    assert(failure.error == .NOT_FOUND);
    F.free_entries(found);
}

main :: () {
    parts_match_alone();
    double_star_is_any_depth();
    many_double_stars_end();
    backslash_counts_as_slash();
    finds_by_pattern();
    missing_folder_fails();
    print("ok\n");
}

//= stdout
//| ok
