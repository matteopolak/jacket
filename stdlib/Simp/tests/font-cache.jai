// test: skip_on(.ANDROID, .WASM, reason = "needs a native window, and Window_Type has no wasm target")
#import "Basic";
#import "Extensions/Environment";
S :: #import "Simp";
F :: #import "File";

// Two font files that share a name and sit in different folders are two fonts.
main :: () {
    base := environment_variable("TMPDIR");
    if base == "" base = environment_variable("TEMP");
    if base == "" base = "/tmp";

    stamp, _ := to_milliseconds(current_time_monotonic());
    root := sprint("%/simp-font-cache-%", base, stamp);
    first_folder := sprint("%/first", root);
    second_folder := sprint("%/second", root);
    first_file := sprint("%/same.ttf", first_folder);
    second_file := sprint("%/same.ttf", second_folder);

    defer {
        F.file_delete(first_file);
        F.file_delete(second_file);
        F.delete_directory(first_folder);
        F.delete_directory(second_folder);
        F.delete_directory(root);
        free(root);
        free(first_folder);
        free(second_folder);
        free(first_file);
        free(second_file);
    }

    assert(F.make_directory_if_it_does_not_exist(root));
    assert(F.make_directory_if_it_does_not_exist(first_folder));
    assert(F.make_directory_if_it_does_not_exist(second_folder));

    plain := sprint("%fixtures/feature-font.ttf", #filepath);

    defer free(plain);
    filtered := sprint("%fixtures/filtered-feature-font.ttf", #filepath);

    defer free(filtered);
    plain_bytes, ok := F.read_entire_file(plain);

    assert(ok, "original feature font must be generated before this test");
    defer free(plain_bytes);
    filtered_bytes: string;
    filtered_bytes, ok = F.read_entire_file(filtered);

    assert(ok);
    defer free(filtered_bytes);
    assert(F.write_entire_file(first_file, plain_bytes));
    assert(F.write_entire_file(second_file, filtered_bytes));

    first := S.get_font_at_size(first_folder, "same.ttf", 24);
    second := S.get_font_at_size(second_folder, "same.ttf", 24);

    assert(first != null && second != null);
    assert(first != second && first.private1 != second.private1);
    assert(S.get_font_at_size(first_folder, "same.ttf", 24) == first);
    assert(S.get_font_at_size(second_folder, "same.ttf", 24) == second);
    assert(S.get_font_at_size(first_folder, "same.ttf", 32) != first);
    print("ok\n");
}

//= exit 0
