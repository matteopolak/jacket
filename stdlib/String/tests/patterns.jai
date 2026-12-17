#import "Extensions/Testing";

module_self_tests_pass :: () {
    string_tests();
} @test

wildcards_match_whole_strings :: () {
    expect(wildcard_match("abcdef", "a*[c-e]?f"));
    expect(wildcard_match("", "***"));
    expect(wildcard_match("a*b", "a[*]b"));
    expect(!wildcard_match("ab", "a?b"));
    expect(!wildcard_match("a", "[b-d]"));
    expect(wildcard_match("zzabac", "*ab?c"));
} @test

scan2_rejects_values_that_do_not_fit_or_have_no_target :: () {
    small: u8 = 11;

    expect(!scan2("256", "%d", *small) && small == 11);
    expect(scan2("17", "%i", *small) && small == 17);
    null_integer: *s64;

    expect(!scan2("1", "%d", null_integer));
    empty: Any;

    expect(!scan2("1", "%d", empty));
} @test

scan2_reads_the_type_of_an_argument_for_a_bare_percent :: () {
    major, minor: s32;
    ratio: float;
    flag: bool;

    expect(scan2("GL_VERSION_3_3", "GL_VERSION_%_%", *major, *minor) && major == 3 && minor == 3);
    expect(!scan2("4.5 (Core Profile) Mesa", "%.%", *major, *minor) && major == 4 && minor == 5);
    expect(scan2("1.5 true", "% %", *ratio, *flag) && ratio == 1.5 && flag);
} @test

scan_returns_the_values_it_read :: () {
    ok, values := scan("%d %s", "-8 \"yes\"");

    expect(ok && values.count == 2);
    expect_equal((cast(*s64) values[0].value_pointer).*, -8);
    expect_equal((cast(*string) values[1].value_pointer).*, "yes");
    failed, partial := scan("%b !%d", "true ?5");

    expect(!failed && partial.count == 1);
    percent, unused := scan("%%", "%");

    expect(percent && unused.count == 0);
} @test

#scope_file

#import "String";
// Cites: [@hadopire/adventofcode_2025, d08.jai:138], [@alexover1/grap, grap.jai:60]
