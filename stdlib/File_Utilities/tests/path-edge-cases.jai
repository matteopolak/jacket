#import "Basic";
#import "Extensions/Testing";

parsing_empty_and_separator_only_text :: () {
    path := FU.parse_path("");

    defer array_free(path.words);
    expect_equal(path.words.count, 0);
    expect_equal(path.number_of_leading_slashes, 0);
    expect(!path.trailing_slash);

    root := FU.parse_path("/");

    defer array_free(root.words);
    expect_equal(root.words.count, 0);
    expect_equal(root.number_of_leading_slashes, 1);
    expect(root.trailing_slash);

    double := FU.parse_path("//a//b\\\\c");

    defer array_free(double.words);
    expect_equal(double.number_of_leading_slashes, 2);
    expect_equal(double.words.count, 3);
    expect_equal(double.words[2], "c");
    expect(!double.trailing_slash);
} @test

reducing_dot_dot_in_relative_and_rooted_paths :: () {
    relative := FU.parse_path("../../a/b/../..");

    defer array_free(relative.words);
    expect_equal(relative.words.count, 2);
    expect_equal(relative.words[0], "..");
    expect_equal(relative.words[1], "..");

    rooted := FU.parse_path("/../a/../../b");

    defer array_free(rooted.words);
    expect_equal(rooted.words.count, 1);
    expect_equal(rooted.words[0], "b");

    gone := FU.parse_path("a/b/../../");

    defer array_free(gone.words);
    expect_equal(gone.words.count, 0);
    expect(gone.trailing_slash);

    kept := FU.parse_path("a/./b/../c", reduce = false);

    defer array_free(kept.words);
    expect_equal(kept.words.count, 5);
    reduced := FU.reduce_path(kept);

    defer array_free(reduced.words);
    expect_equal(reduced.words.count, 2);
    expect_equal(kept.words.count, 5);
} @test

path_text_roundtrips_with_the_platform_separator :: () {
    path := FU.parse_path("/usr//local/bin/");

    defer array_free(path.words);

    text := FU.path_to_string(path);

    defer free(text);
    expect_equal(text, tprint("%1usr%1local%1bin%1", SEPARATOR));

    prefix := FU.path_to_string(path, 1);

    defer free(prefix);
    expect_equal(prefix, tprint("%1usr%1", SEPARATOR));

    none := FU.path_to_string(path, 0);

    defer free(none);
    expect_equal(none, SEPARATOR);

    more := FU.path_to_string(path, 99);

    defer free(more);
    expect_equal(more, text);

    empty := FU.parse_path("");

    defer array_free(empty.words);
    nothing := FU.path_to_string(empty);

    defer free(nothing);
    expect_equal(nothing.count, 0);

    only_slash := FU.parse_path("/");

    defer array_free(only_slash.words);
    root := FU.path_to_string(only_slash);

    defer free(root);
    expect_equal(root, SEPARATOR);
} @test

searching_for_words_in_a_path :: () {
    path := FU.parse_path("a/b/c/b/c");

    defer array_free(path.words);

    found, position := FU.path_contains(path, string.["b", "c"]);

    expect(found);
    expect_equal(position, 1);
    found, position = FU.path_contains(path, string.["c"]);
    expect(found);
    expect_equal(position, 2);
    found, position = FU.path_contains(path, string.["b", "c", "b", "c"]);
    expect(found);
    expect_equal(position, 1);
    found, position = FU.path_contains(path, string.["a", "b", "c", "b", "c", "d"]);
    expect(!found);
    found, position = FU.path_contains(path, string.["B"]);
    expect(!found);
    found, position = FU.path_contains(path, string.[]);
    expect(found);
    expect_equal(position, 0);
} @test

permanent_copies_outlive_their_text :: () {
    text := copy_string("/x/yy/zzz/");
    path := FU.parse_path(text);
    permanent := FU.copy_to_permanent(path);

    array_free(path.words);
    free(text);

    expect_equal(permanent.number_of_leading_slashes, 1);
    expect(permanent.trailing_slash);
    expect_equal(permanent.words.count, 3);
    expect_equal(permanent.words[0], "x");
    expect_equal(permanent.words[2], "zzz");
    FU.free_permanent(permanent);

    empty: FU.Path;
    copy := FU.copy_to_permanent(empty);

    expect_equal(copy.words.count, 0);
    FU.free_permanent(copy);
} @test

missing_folders_are_counted_from_the_start :: () {
    empty := FU.parse_path("");

    defer array_free(empty.words);
    exists, count := FU.how_much_of_path_exists_on_the_local_filesystem(empty);

    expect(exists);
    expect_equal(count, 0);

    missing := FU.parse_path("path-edge-case-missing-a/b/c");

    defer array_free(missing.words);
    exists, count = FU.how_much_of_path_exists_on_the_local_filesystem(missing);
    expect(!exists);
    expect_equal(count, 0);

    dot := FU.parse_path("./path-edge-case-missing-a", reduce = false);

    defer array_free(dot.words);
    exists, count = FU.how_much_of_path_exists_on_the_local_filesystem(dot);
    expect(!exists);
    expect_equal(count, 1);
} @test

#scope_file

FU :: #import "File_Utilities";

SEPARATOR :: #run ifx OS == .WINDOWS then "\\" else "/";
// Cites: [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:22:25], [@breush/lava-jai, modules/Magma/vulkan/engine.jai:253]
