// `replace` moves a file over another and leaves the old one or the new one, never a mix; `write_all` builds on it.
#import "Basic";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

content_of :: (path: string) -> string {
    text, failure := F.read_text(path);

    check(failure);

    return text;
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-replace-");

    check(made);
    defer F.remove_temp_dir(*folder);

    old_path := F.join(folder.path, "old.txt");
    new_path := F.join(folder.path, "new.txt");

    // A target that does not exist yet is simply created.
    check(F.write_text(new_path, "first"));
    check(F.replace(new_path, old_path));
    assert(content_of(old_path) == "first");
    assert(!F.exists(new_path));

    // A target that exists is replaced whole, and the source is gone.
    check(F.write_text(new_path, "second, and longer"));
    check(F.replace(new_path, old_path));
    assert(content_of(old_path) == "second, and longer");
    assert(!F.exists(new_path));

    // Replacing shorter content over longer leaves no tail.
    check(F.write_text(new_path, "s"));
    check(F.replace(new_path, old_path));
    assert(content_of(old_path) == "s");

    // A missing source fails and the target is untouched.
    assert(F.replace(new_path, old_path).error == .NOT_FOUND);
    assert(content_of(old_path) == "s");

    // A folder is not replaced by a file.
    directory := F.join(folder.path, "dir");

    check(F.make_dir(directory));
    check(F.write_text(new_path, "x"));
    assert(F.failed(F.replace(new_path, directory)));
    assert(content_of(new_path) == "x");
    assert(F.is_directory(directory));

    // `write_all` replaces in one step and leaves nothing beside the file.
    target := F.join(folder.path, "target.txt");

    check(F.write_text(target, "version one"));
    check(F.write_text(target, "two"));
    assert(content_of(target) == "two");

    entries, list_failure, _ := F.list(folder.path);

    check(list_failure);
    defer F.free_entries(entries);

    for entries assert(F.extension(it.path) != "part" && !contains_part(it.path), "left behind: %", it.path);

    // It refuses a folder and does not touch it.
    assert(F.write_text(directory, "x").error == .IS_A_DIRECTORY);
    assert(F.is_directory(directory));

    // In place keeps the file; the other modes create, append and refuse an existing file.
    check(F.write_text(target, "in place", .IN_PLACE));
    assert(content_of(target) == "in place");
    check(F.write_text(target, "!", .APPEND));
    assert(content_of(target) == "in place!");
    assert(F.write_text(target, "x", .CREATE_NEW).error == .EXISTS);
    assert(content_of(target) == "in place!");

    // A missing folder is reported with its path.
    failure := F.write_text(F.join(folder.path, "missing/x.txt"), "x");

    assert(failure.error == .NOT_FOUND && failure.path.count > 0);
    assert(F.write_text("", "x").error == .INVALID);

    // Bytes, text and builders agree.
    check(F.write_all(target, u8.[1, 2, 3]));
    bytes, read_failure := F.read_all(target);

    check(read_failure);
    assert(bytes.count == 3 && bytes[0] == 1 && bytes[2] == 3);
    free(bytes.data);

    builder: String_Builder;

    append(*builder, "from a builder");
    check(F.write_builder(target, *builder));
    assert(content_of(target) == "from a builder");
    print("ok\n");
}

contains_part :: (path: string) -> bool {
    at := 0;

    while at + 5 <= path.count {
        if slice(path, at, 5) == ".part" return true;

        at += 1;
    }

    return false;
}

slice :: (text: string, start: int, count: int) -> string {
    result: string = ---;
    result.data = text.data + start;
    result.count = count;

    return result;
}

//= stdout
//| ok
