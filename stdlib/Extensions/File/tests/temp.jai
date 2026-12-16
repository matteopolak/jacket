// Temporary files and folders, and the temporary root.
#import "Basic";
F :: #import "Extensions/File";
#import "Extensions/Testing";

// TMPDIR wins, then TEMP, then the platform default; an empty value counts as unset.
order_of_the_variables :: (t: *Test) {
    expect_equal(F.resolve_temp_root("/var/a", "/var/b"), "/var/a");
    expect_equal(F.resolve_temp_root("", "/var/b"), "/var/b");

    fallback := F.resolve_temp_root("", "");

    expect(fallback.count > 0, "the platform default is empty");
    expect_equal(F.resolve_temp_root("/var/a", ""), "/var/a");
} @test

// A trailing separator is dropped so that `join(root, name)` never doubles it; a bare root stays.
trailing_separators :: (t: *Test) {
    expect_equal(F.resolve_temp_root("/var/a/", ""), "/var/a");
    expect_equal(F.resolve_temp_root("/var/a//", ""), "/var/a");
    expect_equal(F.resolve_temp_root("", "C:/Temp\\"), "C:/Temp");
    expect_equal(F.resolve_temp_root("/", ""), "/");
} @test

// The root is a folder the process can use.
names_a_writable_folder :: (t: *Test) {
    root := F.temp_root();

    expect(root.count > 0, "temp_root is empty");
    expect(root[root.count - 1] != #char "/", "ends with a separator");
    expect(F.is_directory(root), "temp_root is not a folder");
} @test

// Each call makes something new, named with the prefix and suffix, inside the folder asked for.
files_are_new_and_open :: (t: *Test) {
    first, failure := F.make_temp_file("jai-temp-test-", ".dat");

    expect(!F.failed(failure), F.describe(failure));
    defer F.remove_temp_file(*first);

    second, other := F.make_temp_file("jai-temp-test-", ".dat");

    expect(!F.failed(other), F.describe(other));
    defer F.remove_temp_file(*second);

    expect(first.path != second.path, "two temporary files share a name");
    expect_equal(F.extension(first.path), "dat");
    expect(F.is_open(first.stream), "the file is not open");
    expect(F.exists(first.path), "the file is not there");

    write := F.write_string(*first.stream, "scratch");

    expect(!F.failed(write), F.describe(write));
    F.seek(*first.stream, 0, .START);

    back: [7] u8;
    got, read := F.read(*first.stream, back);

    expect(!F.failed(read) && got == 7 && back[0] == #char "s", "reading back what was written");
} @test

removal_cleans_up :: (t: *Test) {
    file, failure := F.make_temp_file();

    expect(!F.failed(failure), F.describe(failure));

    path := copy_string(file.path);

    defer free(path);

    expect(!F.failed(F.remove_temp_file(*file)), "remove failed");
    expect(!F.exists(path), "the file is still there");
    expect(!F.failed(F.remove_temp_file(*file)), "removing twice fails");

    folder, made := F.make_temp_dir("jai-temp-test-dir-");

    expect(!F.failed(made), F.describe(made));

    inner := F.join(folder.path, "a/b");
    folder_path := copy_string(folder.path);

    defer free(folder_path);

    expect(!F.failed(F.make_dir(inner, parents = true)), "make_dir");
    expect(!F.failed(F.write_text(F.join(inner, "f"), "x")), "write_text");
    expect(!F.failed(F.remove_temp_dir(*folder)), "remove_temp_dir");
    expect(!F.exists(folder_path), "the folder is still there");
    expect(!F.failed(F.remove_temp_dir(*folder)), "removing twice fails");
} @test

in_a_chosen_folder :: (t: *Test) {
    outer, failure := F.make_temp_dir("jai-temp-test-outer-");

    expect(!F.failed(failure), F.describe(failure));
    defer F.remove_temp_dir(*outer);

    file, made := F.make_temp_file("x-", "", outer.path);

    expect(!F.failed(made), F.describe(made));
    defer F.remove_temp_file(*file);
    expect_equal(F.parent(file.path), outer.path);

    _, missing := F.make_temp_dir("x-", F.join(outer.path, "nope"));

    expect(missing.error == .NOT_FOUND, "a missing folder is not reported");
} @test
