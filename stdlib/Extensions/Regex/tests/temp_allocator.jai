// A regex compiled into temporary storage keeps the states its searches build: what the first search
// works out about where to look is still there when later temporary allocations have been made.

// Ours: a regex compiled with `,, temp` stays usable
#import "Basic";
Regex :: #import "Extensions/Regex";

main :: () {
    re, error := Regex.compile("foo[0-9]+bar",, temp);

    assert(error.kind == .NONE);
    assert(!Regex.is_match(*re, "nothing here"));

    for 0..7 {
        junk := NewArray(64, u8,, temp);
        for *junk it.* = 0x7F;
    }

    match, found := Regex.find(*re, "xx foo123bar");

    assert(found && match.text == "foo123bar");
}

//= exit 0
