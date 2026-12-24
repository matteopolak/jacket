// `..` is a folder: stripping an extension leaves it whole.
// Ours: found by review of the module.
#import "Basic";
#import "String";
#import "Extensions/Testing";

dot_dot_has_no_extension :: () {
    expect_equal(path_strip_extension("dir/.."), "dir/..");
    expect_equal(basename(".."), "..");

    directory, base, _, file := path_decomp("a/..");

    expect_equal(directory, "a/");
    expect_equal(base, "..");
    expect_equal(file, "..");
}
