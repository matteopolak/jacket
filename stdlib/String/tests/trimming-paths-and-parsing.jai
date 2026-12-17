#import "Basic";
#import "Extensions/Testing";

nocase_comparisons_order_by_folded_bytes_then_length :: () {
    expect_equal(Str.compare_nocase("", ""), 0);
    expect_equal(Str.compare_nocase("", "a"), -1);
    expect_equal(Str.compare_nocase("a", ""), 1);
    expect_equal(Str.compare_nocase("ABC", "abd"), -1);
    expect_equal(Str.compare_nocase("abc", "ab"), 1);
    expect(Str.equal_nocase("", ""));
    expect(!Str.equal_nocase("a", ""));
    expect(Str.begins_with_nocase("HeLLo", "hel"));
    expect(Str.begins_with_nocase("x", ""));
    expect(!Str.begins_with_nocase("he", "hel"));
    expect(!Str.begins_with_nocase("", "a"));
} @test

non_ascii_bytes_are_not_folded :: () {
    expect(!Str.equal_nocase("É", "é"));
    expect(Str.equal_nocase("É", "É"));
    lower := Str.to_lower_copy("ÀB");

    defer free(lower);
    expect_equal(lower, "Àb");
} @test

copies_and_in_place_case_changes_leave_the_source_alone :: () {
    source := "MiXed 123";
    upper := Str.to_upper_copy(source);
    lower := Str.to_lower_copy(source);

    defer free(upper);
    defer free(lower);
    expect_equal(upper, "MIXED 123");
    expect_equal(lower, "mixed 123");
    expect_equal(source, "MiXed 123");
    expect(upper.data != source.data);

    empty := Str.to_lower_copy("");

    defer free(empty);
    expect_equal(empty.count, 0);

    text := copy_string("abc");

    defer free(text);
    Str.to_upper_in_place(text);
    expect_equal(text, "ABC");
    Str.to_upper_in_place(text);
    expect_equal(text, "ABC");
} @test

is_any_looks_for_a_byte_in_a_set :: () {
    expect(Str.is_any(#char "a", "xyza"));
    expect(!Str.is_any(#char "a", ""));
    expect(Str.is_any(0, "a\0b"));
    expect(!Str.is_any(200, "abc"));
} @test

trim_removes_only_the_given_bytes_at_the_edges :: () {
    expect_equal(Str.trim(""), "");
    expect_equal(Str.trim("   \t\r\n"), "");
    expect_equal(Str.trim("  a b  "), "a b");
    expect_equal(Str.trim_left("  a b  "), "a b  ");
    expect_equal(Str.trim_right("  a b  "), "  a b");
    expect_equal(Str.trim("xxaxx", "x"), "a");
    expect_equal(Str.trim("xxxx", "x"), "");
    expect_equal(Str.trim(" a ", ""), " a ");

    text := "  pad  ";
    trimmed := Str.trim(text);

    expect(trimmed.data == text.data + 2);
} @test

eating_spaces_and_stopping_at_bytes :: () {
    expect_equal(Str.eat_trailing_spaces(""), "");
    expect_equal(Str.eat_trailing_spaces("  a b \n"), "  a b");
    expect_equal(Str.eat_until_space(""), "");
    expect_equal(Str.eat_until_space(" lead"), "");
    expect_equal(Str.eat_until_space("a\tb"), "a");
    expect_equal(Str.stop_at_any("a=b:c", ":="), "a");
    expect_equal(Str.stop_at_any("abc", "xyz"), "abc");
    expect_equal(Str.stop_at_any("", "xyz"), "");
    expect_equal(Str.stop_at_any("=a", "="), "");
} @test

contains_any_reports_the_text_after_the_first_hit :: () {
    found, rest := Str.contains_any_character("abc", "");

    expect(!found);
    expect_equal(rest.count, 0);
    found, rest = Str.contains_any_character("", "abc");
    expect(!found);
    found, rest = Str.contains_any_character("abc", "c");
    expect(found);
    expect_equal(rest, "");

    found, rest = Str.contains_any_string("", "a");
    expect(!found);
    found, rest = Str.contains_any_string("abc");
    expect(!found);
    found, rest = Str.contains_any_string("abc", "", "zz");
    expect(!found);
    found, rest = Str.contains_any_string("xabcd", "bc", "abc");
    expect(found);
    expect_equal(rest, "d");
    found, rest = Str.contains_any_string("ab", "abc");
    expect(!found);
} @test

splitting_at_the_first_or_last_of_several_bytes :: () {
    found, left, right := Str.split_from_left_by_any("abc", ",;");

    expect(!found);
    expect_equal(left, "abc");
    expect_equal(right, "");
    found, left, right = Str.split_from_left_by_any(",a", ",;");
    expect(found);
    expect_equal(left, "");
    expect_equal(right, "a");
    found, left, right = Str.split_from_left_by_any("a,", ",;");
    expect(found);
    expect_equal(left, "a");
    expect_equal(right, "");
    found, left, right = Str.split_from_right_by_any("a,b;c;", ",;");
    expect(found);
    expect_equal(left, "a,b;c");
    expect_equal(right, "");
    found, left, right = Str.split_from_right_by_any("", ",;");
    expect(!found);
    expect_equal(left, "");
} @test

replacing_bytes_in_place :: () {
    text := copy_string("a/b\\c/");

    defer free(text);
    Str.replace_chars(text, "/\\", #char "-");
    expect_equal(text, "a-b-c-");
    Str.replace_chars(text, "", #char "x");
    expect_equal(text, "a-b-c-");

    empty := copy_string("");

    defer free(empty);
    Str.replace_chars(empty, "a", #char "b");
    expect_equal(empty.count, 0);

    path := copy_string("a/b\\c");

    defer free(path);
    Str.path_overwrite_separators(path);
    separator := Str.PATH_SEPARATOR;

    expect(path[1] == separator && path[3] == separator);
} @test

path_pieces_of_unusual_names :: () {
    expect_equal(Str.path_filename(""), "");
    expect_equal(Str.path_filename("/"), "");
    expect_equal(Str.path_filename("a\\b/c.txt"), "c.txt");
    expect_equal(Str.path_strip_filename("/"), "/");
    expect_equal(Str.path_strip_filename("a\\b"), "a\\");

    ext, found := Str.path_extension("");

    expect(!found);
    ext, found = Str.path_extension("name.");
    expect(found);
    expect_equal(ext, "");
    ext, found = Str.path_extension("dir.d/name");
    expect(!found);
    ext, found = Str.path_extension(".a.b");
    expect(found);
    expect_equal(ext, "b");
    ext, found = Str.path_extension("..");
    expect(found);
    expect_equal(ext, "");

    expect_equal(Str.path_strip_extension("a.b.c"), "a.b");
    expect_equal(Str.path_strip_extension(".hidden"), ".hidden");
    expect_equal(Str.path_strip_extension(""), "");
    expect_equal(Str.basename("dir/a.b.c"), "a.b");
    expect_equal(Str.basename("dir/"), "");
    expect_equal(Str.basename("noext"), "noext");
} @test

decomposing_a_path_gives_every_part :: () {
    dir, base, ext, file := Str.path_decomp("a/b/c.tar.gz");

    expect_equal(dir, "a/b/");
    expect_equal(base, "c.tar");
    expect_equal(ext, "gz");
    expect_equal(file, "c.tar.gz");

    dir, base, ext, file = Str.path_decomp("name");
    expect_equal(dir, "");
    expect_equal(base, "name");
    expect_equal(ext, "");
    expect_equal(file, "name");

    dir, base, ext, file = Str.path_decomp(".hidden");
    expect_equal(base, ".hidden");
    expect_equal(ext, "");

    dir, base, ext, file = Str.path_decomp("d.d/");
    expect_equal(dir, "d.d/");
    expect_equal(file, "");
    expect_equal(base, "");

    dir, base, ext, file = Str.path_decomp("");
    expect_equal(file.count, 0);
} @test

token_matching_consumes_the_token_either_way :: () {
    line := "  other rest";
    value, ok := Str.match_token_nocase(*line, "OTHER");

    expect(ok);
    expect_equal(line, " rest");

    line = "word";
    value, ok = Str.match_token(*line, "wor");
    expect(!ok);
    expect_equal(value, "word");
    expect_equal(line, "");

    line = "   ";
    value, ok = Str.match_token_nocase(*line, "");
    expect(!ok);
    expect_equal(line, "   ");
} @test

parse_bool_accepts_either_case_and_rejects_the_rest :: () {
    line := "  FALSE ,";
    value, ok := Str.parse_bool(*line);

    expect(ok && !value);
    expect_equal(line, " ,");

    line = "yes";
    value, ok = Str.parse_bool(*line);
    expect(!ok && !value);
    expect_equal(line, "");

    line = "";
    value, ok = Str.parse_bool(*line);
    expect(!ok);

    line = "truee";
    value, ok = Str.parse_bool(*line);
    expect(!ok);
} @test

parse_float_needs_the_whole_token :: () {
    line := "-1.5e2 x";
    value, ok := Str.parse_float(*line);

    expect(ok);
    expect(value == -150.0);
    expect_equal(line, " x");

    line = "1.5abc";
    value, ok = Str.parse_float(*line);
    expect(!ok);

    line = "";
    value, ok = Str.parse_float(*line);
    expect(!ok && value == 0);

    line = "7";
    value, ok = Str.parse_float(*line);
    expect(ok && value == 7.0);

    line = ".5";
    value, ok = Str.parse_float(*line);
    expect(ok && value == 0.5);
} @test

#scope_file

Str :: #import "String";
// Cites: [@dinkelspiel/lavender, src/common/ini.jai:7], [@4iwen/voxerra, engine/ui/asset_browser.jai:542]
