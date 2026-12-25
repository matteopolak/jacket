// Moving to the trash: files, folders, repeated names and missing paths.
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

trash_moves_a_file_and_a_folder_and_numbers_repeats :: () {
    folder := F.make_temp_dir("jai-trash-");

    defer F.remove_temp_dir(*folder);

    bin := F.join(folder.path, "bin");
    file := F.join(folder.path, "a.txt");
    dir := F.join(folder.path, "d");

    check(F.write_text(file, "one"));
    check(F.make_dir(dir));
    check(F.write_text(F.join(dir, "inner.txt"), "in"));

    check(F.trash(file, bin));
    check(F.trash(dir, bin));
    assert(!F.exists(file) && !F.exists(dir));

    #if OS == .LINUX files := F.join(bin, "files");
    else files := bin;

    assert(F.is_file(F.join(files, "a.txt")));
    assert(F.is_file(F.join(files, "d/inner.txt")));

    // The same name again does not replace the first.
    check(F.write_text(file, "two"));
    check(F.trash(file, bin));
    assert(F.is_file(F.join(files, "a.txt 2")));
    assert(content_of(F.join(files, "a.txt")) == "one");

    #if OS == .LINUX {
        assert(content_of(F.join(bin, "info/a.txt.trashinfo")).count > 0);
    }
}

trash_reports_a_missing_path_and_an_empty_one :: () {
    folder := F.make_temp_dir("jai-trash-missing-");
    defer F.remove_temp_dir(*folder);

    assert(F.trash(F.join(folder.path, "nope"), F.join(folder.path, "bin")).error == .NOT_FOUND);
    assert(F.trash("", "x").error == .INVALID);
}

trash_that_fails_leaves_no_record :: () {
    folder := F.make_temp_dir("jai-trash-fails-");

    defer F.remove_temp_dir(*folder);

    dir := F.join(folder.path, "d");
    bin := F.join(dir, "bin");

    // A folder cannot be moved into itself.
    check(F.make_dir(dir));
    assert(F.failed(F.trash(dir, bin)) && F.exists(dir));

    #if OS == .LINUX {
        assert(!F.exists(F.join(bin, "info/d.trashinfo")), "a record of a file that is not in the trash");
    }
}

main :: () {
    trash_that_fails_leaves_no_record();
    trash_moves_a_file_and_a_folder_and_numbers_repeats();
    trash_reports_a_missing_path_and_an_empty_one();
    print("ok\n");
}

//= stdout
//| ok
