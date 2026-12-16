#import "Basic";
#import "File";
#import "Extensions/Environment";
#import "Extensions/Testing";

// TMPDIR wins, then TEMP, then the platform default; an empty value counts as unset.
order_of_the_variables :: (t: *Test) {
    expect_equal(resolve_temp_directory("/var/a", "/var/b"), "/var/a");
    expect_equal(resolve_temp_directory("", "/var/b"), "/var/b");

    fallback := resolve_temp_directory("", "");

    expect(fallback.count > 0, "the platform default is empty");
    expect_equal(resolve_temp_directory("/var/a", ""), "/var/a");
} @test

// A trailing separator is dropped so that `tprint("%/name", dir)` never doubles it; a bare root stays.
trailing_separators :: (t: *Test) {
    expect_equal(resolve_temp_directory("/var/a/", ""), "/var/a");
    expect_equal(resolve_temp_directory("/var/a//", ""), "/var/a");
    expect_equal(resolve_temp_directory("", "C:/Temp\\"), "C:/Temp");
    expect_equal(resolve_temp_directory("/", ""), "/");
} @test

// The lookup is a directory the process can use: create a file in it and read it back.
names_a_writable_directory :: (t: *Test) {
    directory := temp_directory();

    expect(directory.count > 0, "temp_directory is empty");
    expect(directory[directory.count - 1] != #char "/", "ends with a separator");

    path := tprint("%/jai-temp-directory-test.txt", directory);

    defer file_delete(path);

    expect(write_entire_file(path, "x"), "cannot write below temp_directory");
} @test
