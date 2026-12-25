// Repetitions stacked on one atom nest as groups do, and compiling recurses into them: too many is
// an error, not a crash.

// Ours: thousands of stacked repetitions are refused as too large
#import "Basic";
Regex :: #import "Extensions/Regex";

main :: () {
    stars := alloc_string(20_000,, temp);
    stars[0] = #char "a";
    for 1..stars.count - 1 stars[it] = #char "*";

    _, error := Regex.compile(stars);

    assert(error.kind == .TOO_LARGE, "%", error.kind);

    // Nested groups and their repetitions count together.
    builder: String_Builder;
    for 1..200 append(*builder, "(");

    append(*builder, "a");
    for 1..200 append(*builder, ")**");

    _, error = Regex.compile(builder_to_string(*builder,, temp));
    assert(error.kind == .TOO_LARGE, "%", error.kind);

    re, ok_error := Regex.compile("(?:(?:a{2}){2}){2,}b");

    assert(ok_error.kind == .NONE);
    assert(Regex.is_match(*re, "aaaaaaaaaaaaaaaab"));
    Regex.free(*re);
}

//= exit 0
