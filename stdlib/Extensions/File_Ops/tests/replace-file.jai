// `replace_file` moves a file over another and leaves the old one or the new one, never a mix.
#import "Basic";
F :: #import "File";
O :: #import "Extensions/File_Ops";
E :: #import "Extensions/Environment";

content_of :: (path: string) -> string {
    text, ok := F.read_entire_file(path);

    assert(ok);
    return text;
}

main :: () {
    base := E.temp_directory();
    old_path := tprint("%/jai-file-ops-replace-old.txt", base);
    new_path := tprint("%/jai-file-ops-replace-new.txt", base);

    defer F.file_delete(old_path);
    defer F.file_delete(new_path);

    // A target that does not exist yet is simply created.
    assert(F.write_entire_file(new_path, "first"));
    F.file_delete(old_path);
    assert(O.replace_file(new_path, old_path));
    assert(content_of(old_path) == "first");
    _, still_there := F.file_open(new_path);

    assert(!still_there);

    // A target that exists is replaced whole, and the source is gone.
    assert(F.write_entire_file(new_path, "second, and longer"));
    assert(O.replace_file(new_path, old_path));
    assert(content_of(old_path) == "second, and longer");
    _, still_there = F.file_open(new_path);
    assert(!still_there);

    // Replacing shorter content over longer leaves no tail.
    assert(F.write_entire_file(new_path, "s"));
    assert(O.replace_file(new_path, old_path));
    assert(content_of(old_path) == "s");

    // A missing source fails and the target is untouched.
    assert(!O.replace_file(new_path, old_path));
    assert(content_of(old_path) == "s");

    // A directory is not replaced by a file.
    directory := tprint("%/jai-file-ops-replace-dir", base);

    assert(F.make_directory_if_it_does_not_exist(directory));
    defer F.delete_directory(directory);
    assert(F.write_entire_file(new_path, "x"));
    assert(!O.replace_file(new_path, directory));
    assert(content_of(new_path) == "x");
    print("ok\n");
}

//= stdout
//| ok
