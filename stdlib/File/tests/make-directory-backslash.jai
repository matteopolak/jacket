// test: only(.LINUX,.MACOS)
// Ours: where `\` is a letter of a name, making parents does not split the name at it.
#import "Basic";
F :: #import "File";
U :: #import "File_Utilities";

main :: () {
    assert(F.make_directory_if_it_does_not_exist("backslash-test/a\\b/c\\", true));
    assert(U.file_exists("backslash-test/a\\b/c\\"));
    assert(!U.file_exists("backslash-test/a"));

    assert(F.delete_directory("backslash-test/a\\b/c\\"));
    assert(F.delete_directory("backslash-test/a\\b"));
    assert(F.delete_directory("backslash-test"));

    print("ok\n");
}

//= stdout
//| ok
