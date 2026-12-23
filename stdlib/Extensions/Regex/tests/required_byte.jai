// A search that looks ahead for a byte every match has does so once, not at every position: a
// long text that could start a match almost anywhere, with that byte far away, is still searched
// in time linear in its length. Quadratic time would run past the test's time limit.

// Ours: linear time when a required byte is far from where a match could start
#import "Basic";
Regex :: #import "Extensions/Regex";

main :: () {
    re, error := Regex.compile("[etaoin][a-z]*@");

    assert(error.kind == .NONE);
    defer Regex.free(*re);

    text := alloc_string(4_000_000);

    defer free(text);
    for *text it.* = #char "z";

    text[text.count - 1] = #char "@";

    assert(!Regex.is_match(*re, text));

    text[text.count - 2] = #char "a";
    match, found := Regex.find(*re, text);

    assert(found && match.start == text.count - 2 && match.end == text.count);
}

//= exit 0
